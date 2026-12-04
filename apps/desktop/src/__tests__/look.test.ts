import { describe, expect, it } from "vitest";
import { PRESETS, presetOf, sliderValue, withSlider } from "../lookMath";

describe("looks", () => {
  it("ready-made looks are mild and valid", () => {
    for (const p of PRESETS) {
      if (!p.look) continue;
      expect(p.look.preset).toBe(p.id);
      for (const k of ["light", "contrast", "colour", "warmth", "fade"] as const) expect(Math.abs(p.look[k])).toBeLessThanOrEqual(1);
      if (p.id !== "mono") expect(Math.abs(p.look.colour)).toBeLessThan(0.5);
    }
    expect(PRESETS.map((p) => p.id).slice(0, 2)).toEqual(["original", "auto"]);
  });

  it("moving a slider makes a custom look, and all zeros is no look", () => {
    const warm = PRESETS.find((p) => p.id === "warm")!.look!;
    const brighter = withSlider(warm, "light", 40)!;
    expect(brighter.preset).toBeUndefined();
    expect(brighter.light).toBeCloseTo(0.4);
    expect(brighter.warmth).toBe(warm.warmth);
    expect(presetOf(brighter)).toBe("custom");
    expect(withSlider(null, "contrast", 0)).toBeNull();
    expect(withSlider({ light: 0.2, contrast: 0, colour: 0, warmth: 0, fade: 0 }, "light", 0)).toBeNull();
    expect(withSlider(null, "warmth", 250)!.warmth).toBe(1);
    expect(sliderValue(brighter, "light")).toBe(40);
    expect(presetOf(null)).toBe("original");
  });
});
