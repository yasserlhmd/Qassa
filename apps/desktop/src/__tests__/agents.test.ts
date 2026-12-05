import { beforeEach, describe, expect, it, vi } from "vitest";
import { active, agentStatus, blocked, compile, conflicts, inspect, merge, ready, waitsFor, widestStep, type Status } from "../agents";
import type { ChatStep, StepResult } from "../chatRun";
import { TICKS_PER_SECOND, type Clip, type Snapshot, type Timeline } from "../types";

const h = vi.hoisted(() => ({ order: [] as string[], live: 0, most: 0 }));
vi.mock("../chatRun", () => ({
  runStep: vi.fn(async (step: { tool: string }) => {
    h.live++;
    h.most = Math.max(h.most, h.live);
    h.order.push(`start:${step.tool}`);
    await new Promise((r) => setTimeout(r, 5));
    h.live--;
    h.order.push(`end:${step.tool}`);
    if (step.tool === "pauses") return { ok: false, error: "boom" };
    return { ok: true, undoable: true };
  }),
}));

const S = TICKS_PER_SECOND;
const clip = (id: string, start: number, seconds: number, extra: Partial<Clip> = {}): Clip => ({ id, asset: "a", start: start * S, sourceIn: 0, duration: seconds * S, volume: 1, ...extra });

function snap(over: Partial<Timeline> = {}, rev = 1): Snapshot {
  const timeline: Timeline = {
    formatVersion: 1,
    settings: { width: 1080, height: 1920, fps: { num: 30, den: 1 }, sampleRate: 48000 },
    assets: { a: { id: "a", kind: "video", path: "/a.mp4", duration: 60 * S, width: 1080, height: 1920, hasAudio: true } },
    tracks: [{ id: "v", kind: "video", name: "Video", muted: false, hidden: false, locked: false, clips: [clip("c1", 0, 10), clip("c2", 10, 5)] }],
    captions: { enabled: false, look: "pop", place: "bottom", size: 1, maxWords: 5 },
    ...over,
  };
  return { timeline, revision: rev, undoDepth: 0, canUndo: false, canRedo: false, undoLabel: null, redoLabel: null, projectPath: null, dirty: false, missingMedia: [] };
}

const steps = (...tools: string[]): ChatStep[] => tools.map((tool) => ({ tool }));
const tools = (bp: ReturnType<typeof compile>) => bp.tasks.map((t) => t.step.tool);

describe("breaking a request into the smallest steps", () => {
  it("adds 'write down the words' once, before the first step that needs them", () => {
    const bp = compile(steps("pauses", "fillers", "captions", "music"), snap());
    expect(tools(bp)).toEqual(["listen", "pauses", "fillers", "captions", "music"]);
    expect(bp.tasks[0].auto).toBe(true);
    expect(bp.tasks[0].heavy).toBe(true);
  });

  it("does not listen again when the words are already there", () => {
    const words = snap({ transcripts: { a: { language: "en", words: [] } } });
    expect(tools(compile(steps("pauses", "captions"), words))).toEqual(["pauses", "captions"]);
  });

  it("listens in the language the captions asked for", () => {
    const bp = compile([{ tool: "captions", value: "ar" }], snap());
    expect(bp.tasks[0].step).toEqual({ tool: "listen", value: "ar" });
  });

  it("drops repeats", () => {
    expect(tools(compile(steps("music", "music", "vertical"), snap()))).toEqual(["music", "vertical"]);
  });

  it("gives each step to the helper for its part of the video", () => {
    const bp = compile(steps("pauses", "vertical", "captions", "music", "export"), snap());
    expect(bp.tasks.map((t) => t.agent)).toEqual(["words", "cut", "picture", "words", "sound", "share"]);
  });
});

describe("what waits for what", () => {
  it("knows which steps clash", () => {
    expect(conflicts("pauses", "captions")).toBe(true); // captions read the words the cut changed
    expect(conflicts("pauses", "look")).toBe(true); // the clips the look colours change
    expect(conflicts("look", "music")).toBe(false);
    expect(conflicts("captionStyle", "progressBar")).toBe(false);
    expect(conflicts("music", "export")).toBe(true); // export reads everything
  });

  it("lets helpers work side by side when nothing overlaps", () => {
    const bp = compile(steps("look", "music", "captionStyle"), snap());
    expect(bp.tasks.map((t) => t.deps)).toEqual([[], [], []]);
    expect(widestStep(bp.tasks)).toBe(3);
  });

  it("keeps one helper's own steps in order and waits on real clashes only", () => {
    const bp = compile(steps("pauses", "look", "music", "fadeOut"), snap());
    // listen → pauses; look and music wait for the cut; fadeOut is Picture's next step.
    const by = Object.fromEntries(bp.tasks.map((t) => [t.step.tool, t.deps.map((d) => bp.tasks[d].step.tool)]));
    expect(by.pauses).toEqual(["listen"]);
    expect(by.look).toEqual(["pauses"]);
    expect(by.music).toEqual(["pauses"]);
    expect(by.fadeOut).toEqual(["look"]);
    expect(waitsFor(bp.tasks, "picture")).toEqual(["cut"]);
    expect(waitsFor(bp.tasks, "cut")).toEqual(["words"]);
  });

  it("starts ready tasks, one heavy job at a time, and stops what a failure blocks", () => {
    const bp = compile(steps("vertical", "translate", "music"), snap({ transcripts: { a: { language: "en", words: [] } } }));
    const status: Record<number, Status> = { 0: "wait", 1: "wait", 2: "wait" };
    expect(ready(bp.tasks, status, false).map((t) => t.step.tool)).toEqual(["vertical", "translate", "music"]);
    expect(ready(bp.tasks, status, true).map((t) => t.step.tool)).toEqual(["music"]);
    const cut = compile(steps("pauses", "look"), snap({ transcripts: { a: { language: "en", words: [] } } }));
    expect(blocked(cut.tasks, { 0: "fail", 1: "wait" }).map((t) => t.step.tool)).toEqual(["look"]);
    expect(ready(cut.tasks, { 0: "skip", 1: "wait" }, false).map((t) => t.step.tool)).toEqual(["look"]);
  });

  it("runs what is left when the person takes steps out", () => {
    const bp = compile(steps("pauses", "look", "music"), snap());
    bp.tasks[1].off = true; // the cut
    const live = active(bp);
    expect(live.map((t) => t.step.tool)).toEqual(["listen", "look", "music"]);
    // look waited on the cut; now it waits on what the cut waited on.
    expect(live.find((t) => t.step.tool === "look")?.deps).toEqual([0]);
  });

  it("adds a follow-up to an unrun plan, in run order, keeping what was taken out", () => {
    const bp = compile(steps("music", "export"), snap());
    bp.tasks[0].off = true;
    const more = merge(bp, steps("pauses"), snap(), ["dub it"], "rules");
    expect(tools(more)).toEqual(["listen", "pauses", "music", "export"]);
    expect(more.tasks.find((t) => t.step.tool === "music")?.off).toBe(true);
    expect(more.unknown).toEqual(["dub it"]);
  });

  it("sums up a helper", () => {
    expect(agentStatus(["done", "run", "wait"])).toBe("run");
    expect(agentStatus(["done", "skip"])).toBe("done");
    expect(agentStatus(["skip", "skip"])).toBe("skip");
    expect(agentStatus(["done", "fail"])).toBe("fail");
    expect(agentStatus(["wait"])).toBe("wait");
  });
});

describe("checking each step", () => {
  const ok: StepResult = { ok: true, undoable: true };

  it("checks that cutting made the video shorter", () => {
    const before = snap();
    const after = snap({ tracks: [{ ...before.timeline.tracks[0], clips: [clip("c1", 0, 8), clip("c2", 8, 5)] }] });
    expect(inspect({ tool: "pauses" }, before, after, { ...ok, note: "found:2" })).toEqual({ ok: true, key: "checkShorter", vars: { s: 2 } });
    expect(inspect({ tool: "pauses" }, before, before, { ...ok, note: "found:2" })?.ok).toBe(false);
    expect(inspect({ tool: "pauses" }, before, before, { ok: true, undoable: false, note: "nothingFound" })).toBeNull();
  });

  it("checks captions, the frame, music and the look", () => {
    const before = snap({ settings: { width: 1920, height: 1080, fps: { num: 30, den: 1 }, sampleRate: 48000 } });
    expect(inspect({ tool: "vertical" }, before, snap(), ok)?.ok).toBe(true);
    expect(inspect({ tool: "vertical" }, before, before, ok)?.ok).toBe(false);
    const captions = snap({ transcripts: { a: { language: "en", words: [] } }, captions: { enabled: true, look: "pop", place: "bottom", size: 1, maxWords: 5 } });
    expect(inspect({ tool: "captions" }, snap(), captions, ok)?.ok).toBe(true);
    expect(inspect({ tool: "captions" }, snap(), snap(), ok)?.ok).toBe(false);
    const music = snap({ tracks: [...snap().timeline.tracks, { id: "m", kind: "audio", name: "Music", muted: false, hidden: false, locked: false, clips: [clip("m1", 0, 15)] }] });
    expect(inspect({ tool: "music" }, snap(), music, ok)?.ok).toBe(true);
    expect(inspect({ tool: "duck" }, snap(), music, ok)?.ok).toBe(false);
    const look = { light: 0, contrast: 0, colour: 0, warmth: 0.3, fade: 0 };
    const warm = snap({ tracks: [{ ...snap().timeline.tracks[0], clips: [clip("c1", 0, 10, { look }), clip("c2", 10, 5, { look })] }] });
    expect(inspect({ tool: "look", value: "warm" }, snap(), warm, ok)?.ok).toBe(true);
    expect(inspect({ tool: "look", value: "original" }, snap(), snap(), ok)).toBeNull();
    expect(inspect({ tool: "export" }, snap(), snap(), ok)).toBeNull();
    expect(inspect({ tool: "music" }, snap(), snap(), { ok: false, error: "x" })).toBeNull();
  });
});

describe("running a plan with helpers", () => {
  beforeEach(() => {
    h.order.length = 0;
    h.most = 0;
  });

  it("works side by side, waits on clashes and skips what a failure blocks", async () => {
    const { runBlueprint } = await import("../agentRun");
    const s = snap({ transcripts: { a: { language: "en", words: [] } } });
    const bp = compile(steps("pauses", "look", "progressBar", "captionStyle"), s);
    const seen: Record<number, Status> = {};
    const r = await runBlueprint(
      bp,
      { snap: () => s, update: () => {}, playhead: () => 0, openPanel: () => {}, openPostKit: () => {}, openCover: () => {}, exportVideo: async () => {}, freeze: async () => {}, marker: async () => {}, onMasks: () => {} },
      { shouldStop: () => false, onUpdate: (u) => (seen[u.id] = u.status) },
    );
    expect(h.most).toBeGreaterThan(1);
    const status = Object.fromEntries(bp.tasks.map((t) => [t.step.tool, seen[t.id]]));
    expect(status.pauses).toBe("fail");
    expect(status.look).toBe("skip"); // needed the cut
    expect(h.order).not.toContain("start:look");
    // Checks run on a snapshot that didn't change here, so these fail honestly.
    expect(status.progressBar).toBe("fail");
    expect(r.undoable).toBe(2);
  });

  it("stops after the steps already running", async () => {
    const { runBlueprint } = await import("../agentRun");
    const s = snap();
    const bp = compile(steps("freeze", "marker", "export"), s);
    let stop = false;
    const seen: Record<number, Status> = {};
    const r = await runBlueprint(
      bp,
      { snap: () => s, update: () => {}, playhead: () => 0, openPanel: () => {}, openPostKit: () => {}, openCover: () => {}, exportVideo: async () => {}, freeze: async () => {}, marker: async () => {}, onMasks: () => {} },
      {
        shouldStop: () => stop,
        onUpdate: (u) => {
          seen[u.id] = u.status;
          if (u.status === "run") stop = true;
        },
      },
    );
    expect(r.stopped).toBe(true);
    expect(Object.values(seen).filter((x) => x === "skip")).toHaveLength(2);
  });
});
