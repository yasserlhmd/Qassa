import { describe, expect, it } from "vitest";
import { changeHere, keySpots, motionAt, preset, toSource, withoutKey } from "../motionMath";
import { TICKS_PER_SECOND as S, type Clip } from "../types";

const clip = (over: Partial<Clip> = {}): Clip => ({ id: "c", asset: "a", start: 2 * S, sourceIn: 10 * S, duration: 4 * S, volume: 1, ...over });

describe("motion", () => {
  it("slow zoom covers the whole clip in source time", () => {
    const m = preset("zoomIn", clip(), 0);
    expect(m.keys.map((k) => k.at)).toEqual([10 * S, 14 * S]);
    expect(motionAt(m, 12 * S).scale).toBeCloseTo(Math.sqrt(1.18), 4);
  });

  it("source time follows speed", () => {
    const c = clip({ speed: 2 });
    expect(toSource(c, 3 * S)).toBe(12 * S);
    expect(preset("zoomOut", c, 0).keys[1].at).toBe(18 * S);
  });

  it("punch in lands at the playhead and holds", () => {
    const m = preset("punchIn", clip(), 4 * S);
    const at = toSource(clip(), 4 * S);
    expect(m.keys.some((k) => k.at === at && k.scale === 1.3)).toBe(true);
    expect(motionAt(m, at - 0.2 * S).scale).toBe(1);
    expect(motionAt(m, 13.9 * S).scale).toBe(1.3);
  });

  it("a fade keeps the zoom already there", () => {
    const zoom = preset("zoomIn", clip(), 0);
    const m = preset("fadeOut", clip(), 0, zoom);
    expect(motionAt(m, 14 * S).opacity).toBe(0);
    expect(motionAt(m, 14 * S).scale).toBeCloseTo(1.18, 3);
    expect(motionAt(m, 11 * S).opacity).toBe(1);
  });

  it("changing it at the playhead adds a moment that moves in from rest", () => {
    const m = changeHere(null, clip(), 4 * S, { scale: 2 });
    expect(m.keys).toHaveLength(2);
    expect(m.keys[0]).toMatchObject({ at: 10 * S, scale: 1 });
    expect(m.keys[1]).toMatchObject({ at: 12 * S, scale: 2 });
    const again = changeHere(m, clip(), 4 * S, { x: 0.2 });
    expect(again.keys).toHaveLength(2);
    expect(again.keys[1]).toMatchObject({ scale: 2, x: 0.2 });
    expect(withoutKey(again, 12 * S)?.keys).toHaveLength(1);
    expect(keySpots({ ...clip(), motion: again })).toEqual([0, 0.5]);
  });
});
