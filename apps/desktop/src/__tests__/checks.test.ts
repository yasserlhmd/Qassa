import { describe, expect, it } from "vitest";
import { clipFixCommand, clipsOf, uncheckedVideos } from "../checkMath";
import type { Timeline } from "../types";
import { TICKS_PER_SECOND } from "../types";

const S = TICKS_PER_SECOND;

function timeline(): Timeline {
  return {
    formatVersion: 1,
    settings: { width: 1080, height: 1920, fps: { num: 30, den: 1 }, sampleRate: 48000 },
    assets: {
      v1: { id: "v1", kind: "video", path: "/m/a.mp4", duration: 4 * S, width: 1080, height: 1920, hasAudio: true },
      v2: { id: "v2", kind: "video", path: "/m/b.mp4", duration: 2 * S, width: 1920, height: 1080, hasAudio: true },
      m1: { id: "m1", kind: "audio", path: "/music/qassa-lib-rain.ogg", duration: 9 * S, width: 0, height: 0, hasAudio: true },
      p1: { id: "p1", kind: "image", path: "/m/c.png", duration: 0, width: 10, height: 10, hasAudio: false },
    },
    tracks: [
      {
        id: "t1", kind: "video", name: "", muted: false, hidden: false, locked: false, clips: [
          { id: "c1", asset: "v1", start: 0, sourceIn: 0, duration: 2 * S, volume: 1 },
          { id: "c2", asset: "v1", start: 2 * S, sourceIn: 2 * S, duration: 2 * S, volume: 1, picture: { rotate: 90, flipX: false, flipY: false, crop: [0, 0, 0, 0] } },
          { id: "c3", asset: "v2", start: 4 * S, sourceIn: 0, duration: 2 * S, volume: 1 },
          { id: "c4", asset: "p1", start: 6 * S, sourceIn: 0, duration: 2 * S, volume: 1 },
        ],
      },
    ],
    overlays: [{ id: "o1", item: "shape-arrow", file: "shapes/arrow.svg", x: 0.5, y: 0.5, size: 0.3, start: 0, duration: S }],
  } as unknown as Timeline;
}

describe("clip check helpers", () => {
  it("finds video files that were not checked yet", () => {
    const tl = timeline();
    expect(uncheckedVideos(tl, new Set())).toEqual(["v1", "v2"]);
    expect(uncheckedVideos(tl, new Set(["v1"]))).toEqual(["v2"]);
    expect(clipsOf(tl, "v1")).toEqual(["c1", "c2"]);
  });

  it("turns a fix into the edit it runs", () => {
    const tl = timeline();
    expect(clipFixCommand({ kind: "steady" }, ["c1"], tl)).toEqual({ command: "setSteady", clips: ["c1"], steady: true });
    expect(clipFixCommand({ kind: "louder", volume: 1.6 }, ["c1"], tl)).toEqual({ command: "setVolume", clips: ["c1"], volume: 1.6 });
    // Turning adds to a turn the clip already has.
    expect(clipFixCommand({ kind: "turn", rotate: 270 }, ["c2"], tl)).toMatchObject({ command: "setPicture", picture: { rotate: 0 } });
    expect(clipFixCommand({ kind: "turn", rotate: 90 }, ["c1"], tl)).toMatchObject({ picture: { rotate: 90, crop: [0, 0, 0, 0] } });
    // Brighten and Vertical ask the engine first: the caller runs them.
    expect(clipFixCommand({ kind: "brighten" }, ["c1"], tl)).toBeNull();
    expect(clipFixCommand({ kind: "steady" }, [], tl)).toBeNull();
  });
});
