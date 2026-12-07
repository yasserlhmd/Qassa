import { describe, expect, it } from "vitest";
import {
  BLENDS,
  NEW_MASK,
  TICKS,
  blendMix,
  centreMask,
  keyGain,
  layerPlain,
  lutName,
  panGains,
  scopes,
  sizeMask,
  soundPlain,
  withGainHere,
  withLayer,
  withLut,
  withSound,
  withoutGainKeys,
} from "../proMath";

const clip = { start: 10 * TICKS, sourceIn: 2 * TICKS, speed: 1 };

describe("sound mix", () => {
  it("keeps values in range and stores a mix that changes nothing as none", () => {
    expect(withSound(null, { pan: 0 })).toBeNull();
    const s = withSound(null, { fadeIn: 20 * TICKS, pan: -3, bass: 40 })!;
    expect(s.fadeIn).toBe(10 * TICKS);
    expect(s.pan).toBe(-1);
    expect(s.bass).toBe(12);
    expect(soundPlain(withSound(s, { fadeIn: 0, pan: 0, bass: 0 }))).toBe(true);
  });

  it("sets the volume at the playhead as a key in source time and draws straight lines between keys", () => {
    let s = withGainHere(null, clip, 11 * TICKS, 1);
    s = withGainHere(s, clip, 13 * TICKS, 0);
    expect(s!.keys!.map((k) => k.at)).toEqual([3 * TICKS, 5 * TICKS]);
    expect(keyGain(s!.keys, 4 * TICKS)).toBeCloseTo(0.5);
    expect(keyGain(s!.keys, 0)).toBe(1);
    expect(keyGain(s!.keys, 9 * TICKS)).toBe(0);
    // Setting it again near the same moment replaces the key.
    s = withGainHere(s, clip, 13 * TICKS + 1000, 0.25);
    expect(s!.keys!.length).toBe(2);
    expect(withoutGainKeys(s)).toBeNull();
  });

  it("a balance quietens only the far side", () => {
    expect(panGains(0)).toEqual([1, 1]);
    expect(panGains(1)).toEqual([0, 1]);
    expect(panGains(-0.5)).toEqual([1, 0.5]);
  });
});

describe("blend and mask", () => {
  it("matches the engine's blend formulas", () => {
    expect(BLENDS).toHaveLength(8);
    expect(blendMix("multiply", 0.5, 1)).toBe(0.5);
    expect(blendMix("screen", 0.5, 0.5)).toBeCloseTo(0.75);
    expect(blendMix("overlay", 0.25, 0.5)).toBe(0.25);
    expect(blendMix("add", 0.75, 0.5)).toBe(1);
    expect(blendMix("difference", 0.3, 0.6)).toBeCloseTo(0.3);
    expect(blendMix("normal", 0.3, 0.6)).toBe(0.6);
  });

  it("a plain layer is none, and masks stay inside what the engine takes", () => {
    expect(withLayer(null, { blend: "normal" })).toBeNull();
    expect(layerPlain(withLayer(null, { mask: NEW_MASK }))).toBe(false);
    const m = centreMask(NEW_MASK, 0.5, 0.25);
    expect(m.x + m.w / 2).toBeCloseTo(0.5);
    expect(m.y + m.h / 2).toBeCloseTo(0.25);
    const big = sizeMask(NEW_MASK, 9, 0.001);
    expect(big.w).toBe(2);
    expect(big.h).toBe(0.02);
    expect(withLayer({ blend: "screen", mask: NEW_MASK }, { mask: null })).toEqual({ blend: "screen" });
  });
});

describe("pro colour", () => {
  it("a .cube grade is added at a strength and taken away", () => {
    const l = withLut({ preset: "warm", light: 0.1, contrast: 0, colour: 0, warmth: 0.4, fade: 0 }, "/home/me/Grades/Teal Orange.cube", 0.6)!;
    expect(l.preset).toBeUndefined();
    expect(l.lut).toContain("Teal Orange");
    expect(l.lutMix).toBe(0.6);
    expect(withLut(l, "/x.cube", 1)!.lutMix).toBeUndefined();
    const gone = withLut(l, null)!;
    expect(gone.lut).toBeUndefined();
    expect(lutName("C:\\Grades\\Film.cube")).toBe("Film");
  });
});

describe("scopes", () => {
  it("count a frame's tones and spot clipped whites", () => {
    // Left half black, right half white, 4x2.
    const px = [0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255];
    const data = [...px, ...px];
    const s = scopes(data, 4, 2, 2);
    expect(s.histogram[3][0]).toBe(1);
    expect(s.histogram[3][63]).toBe(1);
    expect(s.crushed).toBe(0.5);
    expect(s.clipped).toBe(0.5);
    // The left column is dark (bottom row), the right one bright (top row).
    expect(s.waveform[0][31]).toBe(1);
    expect(s.waveform[1][0]).toBe(1);
  });
});
