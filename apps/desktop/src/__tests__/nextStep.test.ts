import { describe, expect, it } from "vitest";
import { nextStep, type StepKind } from "../nextStep";
import { TICKS_PER_SECOND, type Snapshot } from "../types";

const s = (x: number) => x * TICKS_PER_SECOND;

function snap(opts: { width?: number; height?: number; seconds?: number; words?: boolean; framed?: boolean; wide?: boolean } = {}): Snapshot {
  const wide = opts.wide ?? true;
  return {
    timeline: {
      formatVersion: 1,
      settings: { width: opts.width ?? 1080, height: opts.height ?? 1920, fps: { num: 30, den: 1 }, sampleRate: 48000 },
      assets: {
        v: { id: "v", kind: "video", path: "/v.mp4", duration: s(600), width: wide ? 1920 : 1080, height: wide ? 1080 : 1920, hasAudio: true },
      },
      tracks: [
        {
          id: "t", kind: "video", name: "", muted: false, hidden: false, locked: false,
          clips: [{ id: "c", asset: "v", start: 0, sourceIn: 0, duration: s(opts.seconds ?? 30), volume: 1, framing: opts.framed ? { keys: [] } : null }],
        },
      ],
      transcripts: opts.words ? { v: { language: "en", words: [{ text: "hi", start: 0, end: s(1) }] } } : {},
      captions: { enabled: true, look: "pop", place: "bottom", size: 1, maxWords: 4 },
    },
    revision: 1, undoDepth: 0, canUndo: false, canRedo: false, undoLabel: null, redoLabel: null, projectPath: null, dirty: false, missingMedia: [],
  } as Snapshot;
}

const none = { pauses: { count: 0, saved: 0 }, fillers: { count: 0, saved: 0 } };
const step = (input: Partial<Parameters<typeof nextStep>[0]> & { snap: Snapshot }) =>
  nextStep({ cleanup: null, dismissed: new Set<StepKind>(), exported: false, ...input });

describe("next step", () => {
  it("says nothing for an empty video", () => {
    const empty = snap();
    empty.timeline.tracks[0].clips = [];
    expect(step({ snap: empty })).toBeNull();
  });
  it("asks Qassa to listen first when people talk", () => {
    expect(step({ snap: snap() })?.kind).toBe("listen");
  });
  it("offers clean-ups with what they would do, pauses before fillers", () => {
    const cleanup = { pauses: { count: 12, saved: s(8) }, fillers: { count: 3, saved: s(1) } };
    expect(step({ snap: snap({ words: true }), cleanup })).toEqual({ kind: "pauses", count: 12, saved: s(8) });
    expect(step({ snap: snap({ words: true }), cleanup, dismissed: new Set(["pauses"]) })?.kind).toBe("fillers");
  });
  it("makes wide video fill a tall frame, then suggests export", () => {
    expect(step({ snap: snap({ words: true }), cleanup: none })?.kind).toBe("vertical");
    expect(step({ snap: snap({ words: true, framed: true }), cleanup: none })?.kind).toBe("export");
    expect(step({ snap: snap({ words: true, wide: false }), cleanup: none })?.kind).toBe("export");
    expect(step({ snap: snap({ words: true, framed: true }), cleanup: none, exported: true })).toBeNull();
  });
  it("suggests shorts for long wide talks", () => {
    const long = snap({ width: 1920, height: 1080, seconds: 300, words: true });
    expect(step({ snap: long, cleanup: none })?.kind).toBe("shorts");
    expect(step({ snap: snap({ width: 1920, height: 1080, seconds: 40, words: true }), cleanup: none })?.kind).toBe("export");
  });
});
