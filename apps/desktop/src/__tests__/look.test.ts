import { describe, expect, it } from "vitest";
import { FINISH_DEFAULT, PLAIN, PRESETS, barsFit, colourIsPlain, finishOf, hasFinish, isPlain, keepFinish, presetOf, sliderValue, withFinish, withSlider } from "../lookMath";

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

import { allJoinClips, joins, shownLength, speedLabel } from "../transitionMath";
import { TICKS_PER_SECOND as S } from "../types";
import type { Clip, Track } from "../types";

describe("transitions and speed", () => {
  const clip = (id: string, start: number, duration: number): Clip => ({ id, asset: "a", start: start * S, sourceIn: 0, duration: duration * S, volume: 1 });
  const track: Track = { id: "v", kind: "video", name: "", muted: false, hidden: false, locked: false, clips: [clip("b", 2, 1), clip("a", 0, 2), clip("c", 4, 1)] } as Track;
  it("finds where clips touch, not across gaps", () => {
    const j = joins(track);
    expect(j.map((x) => [x.out.id, x.into.id])).toEqual([["a", "b"]]);
    expect(allJoinClips([track, { ...track, kind: "audio" } as Track])).toEqual(["b"]);
    expect(shownLength(j[0], { kind: "fade", duration: 5 * S })).toBe(1 * S);
  });
  it("labels speeds plainly", () => {
    expect(speedLabel(2)).toBe("2×");
    expect(speedLabel(0.75)).toBe("0.75×");
  });
});

describe("finishing touches", () => {
  const warm = PRESETS.find((p) => p.id === "warm")!.look!;

  it("grain and dark edges keep the colours and the ready-made name", () => {
    const grainy = withFinish(warm, { grain: FINISH_DEFAULT.grain })!;
    expect(grainy.preset).toBe("warm");
    expect(grainy.warmth).toBe(warm.warmth);
    expect(grainy.grain).toBe(0.3);
    expect(presetOf(grainy)).toBe("warm");
    expect(withFinish(grainy, { grain: 7 })!.grain).toBe(1);
    expect(withFinish(grainy, { grain: 0 })!.grain).toBeUndefined();
  });

  it("touches alone are a look; taking them away is no look", () => {
    const bars = withFinish(null, { letterbox: true })!;
    expect(bars).not.toBeNull();
    expect(colourIsPlain(bars)).toBe(true);
    expect(hasFinish(bars)).toBe(true);
    expect(isPlain(bars)).toBe(false);
    expect(withFinish(bars, { letterbox: false })).toBeNull();
    expect(finishOf(null)).toEqual({ grain: 0, vignette: 0, letterbox: false });
    // A slider back to zero keeps the touches.
    expect(withSlider(bars, "light", 0)?.letterbox).toBe(true);
  });

  it("offers cinema bars on wide videos only", () => {
    expect(barsFit(1920, 1080)).toBe(true);
    expect(barsFit(1080, 1920)).toBe(false);
    expect(barsFit(1080, 1080)).toBe(false);
  });

  it("picking another look keeps the touches", () => {
    const from = withFinish(warm, { vignette: 0.4, letterbox: true });
    const cool = PRESETS.find((p) => p.id === "cool")!.look!;
    const next = keepFinish(cool, from)!;
    expect(next.preset).toBe("cool");
    expect(next.vignette).toBe(0.4);
    expect(next.letterbox).toBe(true);
    expect(keepFinish(null, from)).toEqual({ ...PLAIN, vignette: 0.4, letterbox: true });
    expect(keepFinish(cool, warm)).toBe(cool);
  });
});
