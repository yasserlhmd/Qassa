import { describe, expect, it } from "vitest";
import { investigators, PROBES, report, type Finding } from "../investigate";
import { translate, type Key } from "../i18n";
import { TICKS_PER_SECOND, type Clip, type Snapshot, type Timeline, type Track } from "../types";

const S = TICKS_PER_SECOND;
const clip = (id: string, start: number, seconds: number, extra: Partial<Clip> = {}): Clip => ({ id, asset: "a", start: start * S, sourceIn: 0, duration: seconds * S, volume: 1, ...extra });
const track = (id: string, name: string, kind: "video" | "audio", clips: Clip[], extra: Partial<Track> = {}): Track => ({ id, kind, name, muted: false, hidden: false, locked: false, clips, ...extra });

function snap(over: Partial<Timeline> = {}, missing: string[] = []): Snapshot {
  const timeline: Timeline = {
    formatVersion: 1,
    settings: { width: 1080, height: 1920, fps: { num: 30, den: 1 }, sampleRate: 48000 },
    assets: {
      a: { id: "a", kind: "video", path: "/a.mp4", duration: 600 * S, width: 1080, height: 1920, hasAudio: true },
      m: { id: "m", kind: "audio", path: "/m.mp3", duration: 600 * S, width: 0, height: 0, hasAudio: true },
    },
    tracks: [track("v", "Video", "video", [clip("c1", 0, 10, { cleanVoice: true })])],
    transcripts: { a: { language: "en", words: [] } },
    captions: { enabled: true, look: "pop", place: "bottom", size: 1, maxWords: 5 },
    ...over,
  };
  return { timeline, revision: 1, undoDepth: 0, canUndo: false, canRedo: false, undoLabel: null, redoLabel: null, projectPath: null, dirty: false, missingMedia: missing };
}

const run = (s: Snapshot, cleanup = null) => PROBES.flatMap((p) => p.run(s, { cleanup }));
const probes = (s: Snapshot) => run(s).map((f) => f.probe);

describe("debug investigators", () => {
  it("find nothing in a healthy video", () => {
    expect(run(snap())).toEqual([]);
  });

  it("hear loud music, muted tracks and a raw voice", () => {
    const s = snap({
      tracks: [
        track("v", "Video", "video", [clip("c1", 0, 10)]),
        track("mu", "Music", "audio", [clip("m1", 0, 10, { asset: "m" })]),
        track("x", "Extra", "audio", [clip("x1", 0, 10, { asset: "m", volume: 0.1 })], { muted: true }),
      ],
    });
    expect(probes(s)).toEqual(expect.arrayContaining(["musicLoud", "muted", "quiet", "rawVoice"]));
    const loud = run(s).find((f) => f.probe === "musicLoud");
    expect(loud?.fix).toEqual([{ tool: "duck" }]);
  });

  it("still blame music that dips under the voice but sits high, and rank it first for a sound complaint", () => {
    const s = snap({
      tracks: [
        track("v", "Video", "video", [clip("c1", 0, 10)]),
        track("mu", "Music", "audio", [clip("m1", 0, 10, { asset: "m", volume: 0.35 })], { duck: true }),
      ],
    });
    const found = run(s);
    expect(found.find((f) => f.probe === "musicLoud")).toMatchObject({ severity: 1, fix: [{ tool: "duck" }] });
    expect(report(found, ["sound"]).cause?.probe).toBe("musicLoud");
    const low = snap({ tracks: [track("v", "Video", "video", [clip("c1", 0, 10, { cleanVoice: true })]), track("mu", "Music", "audio", [clip("m1", 0, 10, { asset: "m", volume: 0.2 })], { duck: true })] });
    expect(probes(low)).not.toContain("musicLoud");
  });

  it("see captions that are off or missing", () => {
    expect(run(snap({ captions: { enabled: false, look: "pop", place: "bottom", size: 1, maxWords: 5 } }))[0]).toMatchObject({ probe: "noCaptions", severity: 3 });
    expect(run(snap({ transcripts: {} }))[0]).toMatchObject({ key: "findNoWords", fix: [{ tool: "captions", value: "auto" }] });
  });

  it("see black gaps, a wide clip in a tall video and tiny clips", () => {
    const s = snap({
      assets: { ...snap().timeline.assets, w: { id: "w", kind: "video", path: "/w.mp4", duration: 60 * S, width: 1920, height: 1080, hasAudio: true } },
      tracks: [track("v", "Video", "video", [clip("c1", 0, 4, { cleanVoice: true }), clip("c2", 6, 0.2, { cleanVoice: true }), clip("c3", 7, 3, { asset: "w", cleanVoice: true })])],
    });
    const found = run(s);
    expect(found.find((f) => f.probe === "gaps")?.vars).toEqual({ n: 2, s: 2.8 });
    expect(found.find((f) => f.probe === "shape")).toMatchObject({ key: "findWideInTall", fix: [{ tool: "vertical" }] });
    expect(found.some((f) => f.probe === "tiny")).toBe(true);
  });

  it("notice missing files, leftover pauses and a video too long for Reels", () => {
    expect(run(snap({}, ["/gone.mp4"]))[0]).toMatchObject({ probe: "missing", severity: 3, fix: [] });
    const cleanup = { pauses: { count: 4, saved: 3 * S }, fillers: { count: 0, saved: 0 }, takes: { count: 1, saved: S }, pausesAt: [], fillersAt: [] };
    const left = PROBES.find((p) => p.id === "leftovers")!.run(snap(), { cleanup: cleanup as never });
    expect(left.map((f) => f.key)).toEqual(["findPauses", "findTakes"]);
    const long = snap({ tracks: [track("v", "Video", "video", [clip("c1", 0, 200, { cleanVoice: true })])] });
    expect(run(long).find((f) => f.probe === "length")?.fix).toEqual([{ tool: "shorts" }]);
  });

  it("always look at files, plus the parts asked about", () => {
    expect(investigators(["sound"]).map((i) => i.topic)).toEqual(["files", "sound"]);
    expect(investigators([]).length).toBe(7);
  });

  it("rank the cause in the part the person talked about first", () => {
    const a: Finding = { probe: "rawVoice", topic: "sound", severity: 1, key: "findRawVoice", fix: [{ tool: "cleanVoice" }] };
    const b: Finding = { probe: "noCaptions", topic: "captions", severity: 3, key: "findCaptionsOff", fix: [{ tool: "captions", value: "auto" }] };
    const c: Finding = { probe: "musicLoud", topic: "sound", severity: 2, key: "findMusicLoud", fix: [{ tool: "duck" }] };
    const r = report([a, b, c], ["sound"]);
    expect(r.cause?.probe).toBe("musicLoud");
    expect(r.fix).toEqual([{ tool: "duck" }]);
    expect(report([a, b, c], []).cause?.probe).toBe("noCaptions");
    expect(report([], ["sound"]).cause).toBeNull();
  });

  it("say every finding in both languages", () => {
    const keys = new Set(PROBES.flatMap((p) => p.id).concat());
    expect(keys.size).toBeGreaterThan(10);
    for (const key of ["findMusicLoud", "findGaps", "findWideInTall", "findTooLong", "findPauses", "findMissingHow"] as Key[]) {
      expect(translate("en", key)).not.toBe(key);
      expect(translate("ar", key)).not.toBe(translate("en", key));
    }
  });
});
