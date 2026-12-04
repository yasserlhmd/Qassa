import { existsSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { STICKERS, moved, newSticker, resized, stickersAt, suggest, wordsNear } from "../stickerMath";
import type { Timeline } from "../types";
import { TICKS_PER_SECOND } from "../types";

const S = TICKS_PER_SECOND;

describe("stickers", () => {
  it("every built-in sticker has its picture", () => {
    for (const s of STICKERS) expect(existsSync(`public/emoji/${s.code}.svg`), s.code).toBe(true);
  });

  it("a new one stays inside the video and steps down when others are on screen", () => {
    const a = newSticker("a", "1f525", 9 * S, 10 * S, []);
    expect(a.start + a.duration).toBe(10 * S);
    const b = newSticker("b", "1f525", 9.2 * S, 10 * S, [a]);
    expect(b.y).toBeGreaterThan(a.y);
    expect(stickersAt([a, b], 9.5 * S).map((x) => x.id)).toEqual(["a", "b"]);
  });

  it("moves and resizes within the picture", () => {
    const a = newSticker("a", "1f525", 0, 10 * S, []);
    expect(moved(a, 2, -2)).toMatchObject({ x: 1, y: 0 });
    expect(resized(a, 5).size).toBe(0.9);
    expect(resized(a, 0).size).toBe(0.05);
  });

  it("suggests stickers from what is said, in Arabic and English", () => {
    expect(suggest(["This", "is", "AMAZING!", "money"])).toEqual(["1f525", "1f4b0"]);
    expect(suggest(["والله", "الفلوس", "مُهِمّ"])).toEqual(["1f4b0", "2757"]);
    expect(suggest(["أفضل"])).toEqual(["2b50"]);
  });

  it("finds the words near the playhead through cuts and speed", () => {
    const tl = {
      tracks: [{ id: "v", kind: "video", clips: [{ id: "c", asset: "a", start: 10 * S, sourceIn: 20 * S, duration: 5 * S, volume: 1, speed: 2 }] }],
      transcripts: { a: { language: "en", words: [
        { text: "before", start: 19 * S, end: 19.5 * S },
        { text: "fire", start: 22 * S, end: 22.5 * S },
        { text: "far", start: 29.5 * S, end: 29.9 * S },
      ] } },
    } as unknown as Timeline;
    // "fire" is said at 20 + 2 s of source = 11 s on the timeline.
    expect(wordsNear(tl, 11 * S, 1)).toEqual(["fire"]);
    expect(wordsNear(tl, 14.5 * S, 0.5)).toEqual(["far"]);
  });
});
