import { describe, expect, it } from "vitest";
import {
  clipSource,
  clipTimeline,
  findPlugin,
  move3d,
  newParticles,
  newStep,
  paramStep,
  particlesAt,
  playLength,
  pluginValues,
  rampPreset,
  sourceAfter,
  speedAt,
  stepIsPlain,
  stepTarget,
  withPluginValue,
  withRampKey,
  withRampSpeed,
} from "../advancedMath";
import { TICKS_PER_SECOND as S, type Clip, type PluginInfo } from "../types";

const clip = (over: Partial<Clip> = {}): Clip => ({ id: "c", asset: "a", start: 2 * S, sourceIn: 0, duration: 10 * S, volume: 1, ...over });

describe("speed curves", () => {
  it("slow motion in the middle takes longer, and the inverse matches", () => {
    const r = rampPreset("slowMiddle", 0, 10 * S);
    const len = playLength(r, 0, 10 * S);
    expect(len).toBeGreaterThan(14 * S);
    for (const f of [0.1, 0.4, 0.6, 0.95]) {
      const src = sourceAfter(r, 0, len * f);
      expect(Math.abs(playLength(r, 0, src) - len * f)).toBeLessThan(100);
    }
    expect(speedAt(r, 5 * S)).toBeCloseTo(0.3);
  });

  it("a clip on a curve maps both ways", () => {
    const c = clip({ ramp: rampPreset("speedUp", 0, 10 * S) });
    const src = clipSource(c, 5 * S);
    expect(Math.abs(clipTimeline(c, src) - 5 * S)).toBeLessThan(100);
    // Plain speed still works.
    expect(clipSource(clip({ speed: 2 }), 3 * S)).toBe(2 * S);
  });

  it("points can be added and their speed changed, kept in range", () => {
    const r = withRampKey(rampPreset("slowEnd", 0, 10 * S), 3 * S);
    expect(r.keys.length).toBe(5);
    expect(r.keys.map((k) => k.at)).toEqual([...r.keys.map((k) => k.at)].sort((a, b) => a - b));
    expect(withRampSpeed(r, 0, 99).keys[0].speed).toBe(8);
    expect(withRampSpeed(r, 0, 0).keys[0].speed).toBe(0.1);
  });
});

describe("3D moves", () => {
  it("each move has keys in order and leaves the flat screen", () => {
    for (const m of ["flip", "swing", "tiltBack", "float"] as const) {
      const mo = move3d(m, 0, 4 * S);
      expect(mo.keys.every((k, i) => i === 0 || k.at > mo.keys[i - 1].at)).toBe(true);
      expect(mo.keys.some((k) => k.tiltX || k.tiltY)).toBe(true);
    }
  });
});

describe("colour steps", () => {
  it("new steps start with a gentle change on their colour", () => {
    expect(stepTarget(newStep("sky"))).toBe("sky");
    expect(stepTarget(newStep("whole"))).toBe("whole");
    expect(stepIsPlain(newStep("sky"))).toBe(false);
    expect(stepIsPlain(newStep("whole"))).toBe(true);
    expect(stepIsPlain({ ...newStep("sky"), off: true })).toBe(true);
  });
});

describe("particles", () => {
  it("last up to three seconds from the playhead and are found there", () => {
    const p = newParticles("p1", "snow", 1 * S, 20 * S);
    expect(p.duration).toBe(3 * S);
    expect(particlesAt([p], 2 * S)?.id).toBe("p1");
    expect(particlesAt([p], 5 * S)).toBeUndefined();
  });
});

describe("plugins", () => {
  const echo: PluginInfo = {
    id: "qassa.echo", name: "Echo", kind: "audio", version: "1", author: "", licence: "", description: "", builtin: true,
    params: [{ id: "delay", name: "Delay", min: 40, max: 1000, default: 320 }, { id: "mix", name: "Mix", min: 0, max: 1, default: 0.4 }],
  };
  it("settings fill in defaults and stay in range", () => {
    expect(pluginValues(echo, { id: "qassa.echo" })).toEqual([320, 0.4]);
    expect(withPluginValue(echo, { id: "qassa.echo" }, 1, 5).values).toEqual([320, 1]);
    expect(paramStep(0, 1)).toBeCloseTo(0.01);
    expect(paramStep(40, 1000)).toBe(10);
  });
  it("are found by what someone types", () => {
    expect(findPlugin([echo], "echo")?.id).toBe("qassa.echo");
    expect(findPlugin([echo], "add an echo")?.id).toBe("qassa.echo");
    expect(findPlugin([echo], "reverb")).toBeUndefined();
  });
});
