import { describe, expect, it } from "vitest";
import { PLAIN, mirror, shapeOf, shaped, turn } from "../pictureMath";

describe("crop and turn", () => {
  it("turns in quarter turns both ways", () => {
    expect(turn(PLAIN, 1).rotate).toBe(90);
    expect(turn(PLAIN, -1).rotate).toBe(270);
    expect(turn(turn(PLAIN, 1), -1).rotate).toBe(0);
  });

  it("mirrors left to right as the person sees it, also when turned", () => {
    expect(mirror(PLAIN).flipX).toBe(true);
    const sideways = turn(PLAIN, 1);
    expect(mirror(sideways)).toMatchObject({ flipX: false, flipY: true });
  });

  it("a 9:16 crop of a wide video keeps the middle", () => {
    const p = shaped(PLAIN, "9:16", 1920, 1080);
    const keep = 1 - p.crop[0] - p.crop[2];
    expect(keep * 1920 / 1080).toBeCloseTo(9 / 16, 3);
    expect(p.crop[1]).toBe(0);
    expect(shapeOf(p, 1920, 1080)).toBe("9:16");
  });

  it("a square crop of a turned phone video cuts the source's sides", () => {
    // 1080x1920 turned becomes 1920x1080 on screen; square keeps 1080 of 1920,
    // which is the source's height.
    const p = shaped(turn(PLAIN, 1), "1:1", 1080, 1920);
    expect(p.crop[0]).toBe(0);
    expect(1 - p.crop[1] - p.crop[3]).toBeCloseTo(1080 / 1920, 3);
    expect(shaped(p, "free", 1080, 1920).crop).toEqual([0, 0, 0, 0]);
  });
});
