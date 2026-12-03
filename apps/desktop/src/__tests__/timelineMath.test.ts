import { describe, expect, it } from "vitest";
import { dragStart, peakBetween, rulerStep, snap, splitTargets, thumbIndex, trimEndTo, trimStartTo, visibleSpan, MIN_CLIP } from "../timelineMath";
import type { Clip, Timeline } from "../types";
import { TICKS_PER_SECOND, formatTime, frameTicks, ticks, timelineEnd } from "../types";

const s = (x: number) => ticks(x);
const clip = (id: string, start: number, dur: number, sourceIn = 0, asset = "a"): Clip => ({
  id, asset, start: s(start), sourceIn: s(sourceIn), duration: s(dur), volume: 1,
});

/** Video a1 is 20 s long; v1 holds c1 [0,5) from source 2 s and c2 [8,12). */
function tl(): Timeline {
  return {
    formatVersion: 1,
    settings: { width: 1080, height: 1920, fps: { num: 30, den: 1 }, sampleRate: 48000 },
    captions: { enabled: true, look: "pop", place: "bottom", size: 1, maxWords: 4 },
    assets: {
      a: { id: "a", kind: "video", path: "/a.mp4", duration: s(20), width: 1080, height: 1920, hasAudio: true },
      img: { id: "img", kind: "image", path: "/p.png", duration: 0, width: 100, height: 100, hasAudio: false },
    },
    tracks: [
      { id: "v1", kind: "video", name: "Video 1", muted: false, hidden: false, locked: false,
        clips: [clip("c1", 0, 5, 2), clip("c2", 8, 4)] },
      { id: "v2", kind: "video", name: "Video 2", muted: false, hidden: false, locked: true,
        clips: [clip("L", 0, 10)] },
    ],
  };
}

describe("snap", () => {
  it("pulls a time to a nearby clip edge or the playhead", () => {
    // 80 px/s, 8 px = 0.1 s
    expect(snap(s(5.05), tl(), s(30), "x", 80)).toBe(s(5));
    expect(snap(s(30.08), tl(), s(30), "x", 80)).toBe(s(30));
  });
  it("leaves far times alone and ignores the dragged clip itself", () => {
    expect(snap(s(6.5), tl(), 0, "x", 80)).toBe(s(6.5));
    expect(snap(s(5.05), tl(), s(30), "c1", 80)).toBe(s(5.05));
  });
  it("snaps from further away when zoomed out", () => {
    expect(snap(s(5.5), tl(), 0, "x", 10)).toBe(s(5)); // 8 px = 0.8 s
  });
});

describe("dragging", () => {
  it("snaps the end of a moved clip to the next clip", () => {
    // c1 is 5 s long; dragging it 2.95 s puts its end at 7.95, near c2's start at 8.
    expect(dragStart(tl().tracks[0].clips[0], s(2.95), tl(), s(30), 80)).toBe(s(3));
  });
  it("never moves before zero", () => {
    expect(dragStart(tl().tracks[0].clips[1], s(-20), tl(), s(30), 80)).toBe(0);
  });
  it("trims the start no earlier than the media allows", () => {
    // c2 starts at 8 with sourceIn 0: it cannot grow left at all.
    expect(trimStartTo(tl().tracks[0].clips[1], s(-3), tl(), s(30), 80)).toBe(s(8));
    // and not past its own end
    expect(trimStartTo(tl().tracks[0].clips[1], s(10), tl(), s(30), 80)).toBe(s(12) - MIN_CLIP);
  });
  it("trims the end no later than the media allows", () => {
    // c1 uses source 2..7 of a 20 s file, so its end can reach 0 + 18 s.
    expect(trimEndTo(tl().tracks[0].clips[0], s(100), tl(), s(30), 80)).toBe(s(18));
    expect(trimEndTo(tl().tracks[0].clips[0], s(-100), tl(), s(30), 80)).toBe(MIN_CLIP);
  });
  it("lets an image be stretched without limit", () => {
    const t = tl();
    const pic = clip("p", 20, 5, 0, "img");
    expect(trimEndTo(pic, s(100), t, s(500), 80)).toBe(s(125));
  });
});

describe("splitTargets", () => {
  it("cuts every unlocked clip under the playhead when nothing there is selected", () => {
    expect(splitTargets(tl(), s(2), []).map((c) => c.id)).toEqual(["c1"]);
  });
  it("prefers the selection", () => {
    const t = tl();
    t.tracks[1].locked = false;
    expect(splitTargets(t, s(2), []).map((c) => c.id)).toEqual(["c1", "L"]);
    expect(splitTargets(t, s(2), ["L"]).map((c) => c.id)).toEqual(["L"]);
  });
  it("does not split exactly on an edge", () => {
    expect(splitTargets(tl(), s(8), [])).toEqual([]);
  });
});

describe("helpers", () => {
  it("formats time as minutes:seconds:frames", () => {
    expect(formatTime(s(61.5), tl().settings)).toBe("01:01:15");
    expect(formatTime(-5)).toBe("00:00:00");
  });
  it("knows a frame's length and the timeline end", () => {
    expect(frameTicks(tl().settings)).toBe(TICKS_PER_SECOND / 30);
    expect(timelineEnd(tl())).toBe(s(12));
  });
  it("spaces ruler labels by zoom", () => {
    expect(rulerStep(80)).toBe(1);
    expect(rulerStep(5)).toBe(30);
    expect(rulerStep(800)).toBe(0.5);
  });
});

describe("clip pictures and sound", () => {
  const S = TICKS_PER_SECOND;
  it("picks the nearest thumbnail", () => {
    expect(thumbIndex(0, S, 5)).toBe(0);
    expect(thumbIndex(2.4 * S, S, 5)).toBe(2);
    expect(thumbIndex(2.6 * S, S, 5)).toBe(3);
    expect(thumbIndex(99 * S, S, 5)).toBe(4);
    expect(thumbIndex(3 * S, 0, 1)).toBe(0);
  });
  it("finds the loudest moment in a range", () => {
    const wave = new Uint8Array([0, 51, 255, 102, 0]);
    expect(peakBetween(wave, 1, 0, 2 * S)).toBeCloseTo(0.2);
    expect(peakBetween(wave, 1, 1 * S, 3 * S)).toBe(1);
    expect(peakBetween(wave, 1, 3 * S, 3.1 * S)).toBeCloseTo(0.4);
    expect(peakBetween(wave, 1, 10 * S, 11 * S)).toBe(0);
  });
  it("draws only the part of a clip on screen", () => {
    expect(visibleSpan(100, 500, 0, 300)).toEqual([0, 200]);
    expect(visibleSpan(100, 500, 400, 1000)).toEqual([300, 500]);
    expect(visibleSpan(100, 50, 400, 1000)).toBeNull();
  });
});
