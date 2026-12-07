import { describe, expect, it } from "vitest";
import { addGesture, coverClip, freeId, giveVoice, newSceneSpan, newestVoiceClip, spread, stageAt, voiceClipAt } from "../stageMath";
import { TICKS_PER_SECOND, timelineEnd, type Snapshot, type Stage, type Timeline } from "../types";

const S = TICKS_PER_SECOND;
const base: Timeline = {
  formatVersion: 1,
  settings: { width: 1080, height: 1920, fps: { num: 30, den: 1 }, sampleRate: 48000 },
  assets: {},
  tracks: [],
  captions: {} as Timeline["captions"],
};
const stage = (id: string, start: number, seconds: number): Stage => ({
  id, start: start * S, duration: seconds * S, place: "studio", x: 0.5, y: 0.5, size: 1,
  figures: [{ id: "f1", look: { skin: "#e0ac8a", hairColour: "#3b2a20", top: "#3d7be0", bottom: "#2b2f3a" } }], props: [],
});
const clip = (id: string, start: number, seconds: number) => ({ id, asset: "a", start: start * S, sourceIn: 0, duration: seconds * S, volume: 1 });

describe("3D scenes", () => {
  it("starts an empty video with a scene of its own and counts scenes in its length", () => {
    expect(newSceneSpan(base, 0)).toEqual({ at: 0, seconds: 8 });
    const tl = { ...base, stages: [stage("s1", 0, 8)] };
    expect(timelineEnd(tl)).toBe(8 * S);
    expect(newSceneSpan(tl, 0)).toEqual({ at: 8 * S, seconds: 8 });
    expect(stageAt(tl, 3 * S)?.id).toBe("s1");
    expect(stageAt(tl, 9 * S)).toBeUndefined();
  });

  it("finds the voice at the playhead and gives it to a quiet character", () => {
    const tl: Timeline = {
      ...base,
      tracks: [
        { id: "v", kind: "video", clips: [clip("pic", 0, 20)] } as Timeline["tracks"][0],
        { id: "m", kind: "audio", duck: true, clips: [clip("music", 0, 20)] } as Timeline["tracks"][0],
        { id: "vo", kind: "audio", clips: [clip("vo1", 2, 4)] } as Timeline["tracks"][0],
      ],
    };
    expect(voiceClipAt(tl, 3 * S)).toBe("vo1");
    expect(voiceClipAt(tl, 10 * S)).toBeUndefined();
    expect(newSceneSpan(tl, 3 * S)).toEqual({ at: 2 * S, seconds: 4 });
    const s = giveVoice(stage("s", 2, 1), "vo1");
    expect(s.figures[0].voice).toBe("vo1");
    expect(giveVoice(s, "vo1")).toBe(s);
    expect(coverClip(stage("s", 2, 1), tl, "vo1").duration).toBe(4 * S);
  });

  it("notices the clip just read aloud", () => {
    const before = { timeline: { ...base, tracks: [{ id: "vo", kind: "audio", clips: [clip("a1", 0, 2)] }] } } as unknown as Snapshot;
    const after = { timeline: { ...base, tracks: [{ id: "vo", kind: "audio", clips: [clip("a1", 0, 2), clip("a2", 2, 2)] }] } } as unknown as Snapshot;
    expect(newestVoiceClip(before, after)).toBe("a2");
  });

  it("adds gestures in order, spreads people and picks free ids", () => {
    let s = addGesture(stage("s", 0, 5), "f1", "wave", 2 * S);
    s = addGesture(s, "f1", "nod", 1 * S);
    expect(s.figures[0].moves?.map((m) => m.gesture)).toEqual(["nod", "wave"]);
    const two = spread({ ...s, figures: [...s.figures, { ...s.figures[0], id: "f2" }] });
    expect(two.figures[0].at).toBeLessThan(0);
    expect(two.figures[1].at).toBeGreaterThan(0);
    expect(freeId("stage", ["stage1", "stage2"])).toBe("stage3");
  });
});
