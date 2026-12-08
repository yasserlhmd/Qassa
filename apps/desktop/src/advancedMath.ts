import { TICKS_PER_SECOND, type Clip, type GradeNode, type Motion, type MotionKey, type Particles, type ParticleKind, type Pick, type PickPreset, type PluginInfo, type PluginUse, type Ramp, type RampPreset, type SpeedKey, type Time } from "./types";

/** The advanced tools' small sums, the same as the engine's: speed curves,
 * 3D moves, colour steps, particles and plugin settings. */

const S = TICKS_PER_SECOND;

// ---- Speed curves (crates/qassa-timeline/src/ramp.rs) ----

export const MIN_RAMP = 0.1;
export const MAX_RAMP = 8;
export const RAMP_PRESETS: RampPreset[] = ["slowMiddle", "slowEnd", "speedUp", "bullet"];

const RAMP_POINTS: Record<RampPreset, [number, number][]> = {
  slowMiddle: [[0, 1], [0.35, 1], [0.45, 0.3], [0.6, 0.3], [0.7, 1], [1, 1]],
  slowEnd: [[0, 2], [0.6, 2], [0.8, 0.35], [1, 0.35]],
  speedUp: [[0, 0.5], [0.4, 0.5], [0.7, 3], [1, 3]],
  bullet: [[0, 3], [0.35, 3], [0.45, 0.2], [0.55, 0.2], [0.65, 3], [1, 3]],
};

/** A ready-made curve over source times a to b. */
export function rampPreset(p: RampPreset, a: Time, b: Time): Ramp {
  return { keys: RAMP_POINTS[p].map(([f, speed]) => ({ at: Math.round(a + (b - a) * f), speed })) };
}

export function speedAt(r: Ramp, s: Time): number {
  const k = r.keys;
  if (s <= k[0].at) return k[0].speed;
  for (let i = 1; i < k.length; i++) {
    if (s < k[i].at) {
      const p = (s - k[i - 1].at) / (k[i].at - k[i - 1].at);
      return k[i - 1].speed + (k[i].speed - k[i - 1].speed) * p;
    }
  }
  return k[k.length - 1].speed;
}

const piece = (len: number, v0: number, v1: number) => (Math.abs(v1 - v0) < 1e-9 ? len / v0 : (len * Math.log(v1 / v0)) / (v1 - v0));

/** Timeline ticks that source times a..b take to play. */
export function playLength(r: Ramp, a: Time, b: Time): number {
  if (b <= a) return 0;
  const edges = [a, ...r.keys.map((k) => k.at).filter((x) => x > a && x < b), b];
  let sum = 0;
  for (let i = 1; i < edges.length; i++) sum += piece(edges[i] - edges[i - 1], speedAt(r, edges[i - 1]), speedAt(r, edges[i]));
  return sum;
}

/** The source time reached d timeline ticks after source time a. */
export function sourceAfter(r: Ramp, a: Time, d: number): Time {
  if (d <= 0) return a;
  let left = d;
  let at = a;
  for (const e of r.keys.map((k) => k.at).filter((x) => x > a)) {
    const v0 = speedAt(r, at);
    const v1 = speedAt(r, e);
    const take = piece(e - at, v0, v1);
    if (take >= left) {
      const g = (v1 - v0) / (e - at);
      const x = Math.abs(g) < 1e-12 ? left * v0 : (v0 * (Math.exp(g * left) - 1)) / g;
      return Math.round(at + Math.min(x, e - at));
    }
    left -= take;
    at = e;
  }
  return Math.round(at + left * speedAt(r, at));
}

/** Source time shown at timeline time t (speed curve, plain speed, or 1). */
export function clipSource(c: Clip, t: Time): Time {
  if (c.ramp && c.ramp.keys.length >= 2) return sourceAfter(c.ramp, c.sourceIn, t - c.start);
  return Math.round(c.sourceIn + (t - c.start) * (c.speed ?? 1));
}

/** Where source time src lands on the timeline. */
export function clipTimeline(c: Clip, src: Time): Time {
  if (c.ramp && c.ramp.keys.length >= 2) return Math.round(c.start + playLength(c.ramp, c.sourceIn, src));
  return Math.round(c.start + (src - c.sourceIn) / (c.speed ?? 1));
}

/** The curve drawn as points (0..1 along the clip, speed), for the little graph. */
export function rampShape(r: Ramp, steps = 40): [number, number][] {
  const a = r.keys[0].at;
  const b = r.keys[r.keys.length - 1].at;
  return Array.from({ length: steps + 1 }, (_, i) => [i / steps, speedAt(r, a + ((b - a) * i) / steps)]);
}

/** The curve with the speed at one key changed (kept in range). */
export function withRampSpeed(r: Ramp, i: number, speed: number): Ramp {
  return { keys: r.keys.map((k, j) => (j === i ? { ...k, speed: Math.min(MAX_RAMP, Math.max(MIN_RAMP, speed)) } : k)) };
}

/** A key at source time src (the speed it already has there), kept in order. */
export function withRampKey(r: Ramp, src: Time): Ramp {
  if (r.keys.some((k) => Math.abs(k.at - src) < S / 30)) return r;
  const k: SpeedKey = { at: Math.round(src), speed: Math.round(speedAt(r, src) * 100) / 100 };
  return { keys: [...r.keys, k].sort((x, y) => x.at - y.at) };
}

// ---- 3D moves ----

export type Move3d = "flip" | "swing" | "tiltBack" | "float";
export const MOVES_3D: Move3d[] = ["flip", "swing", "tiltBack", "float"];

const key = (at: Time, k: Partial<MotionKey> = {}): MotionKey => ({ at: Math.max(0, Math.round(at)), scale: 1, x: 0, y: 0, opacity: 1, ...k });

/** A ready-made 3D move over the clip's part of the file (a to b). */
export function move3d(m: Move3d, a: Time, b: Time): Motion {
  const len = b - a;
  const at = (f: number) => a + len * f;
  const d = Math.min(0.8 * S, len / 3);
  switch (m) {
    case "flip":
      // Turns in like a card from edge-on.
      return { keys: [key(a, { tiltY: -90 + 0.5 }), key(a + d, { tiltY: 0 }), key(b)] };
    case "swing":
      return { keys: [key(a, { tiltY: 35, depth: 0.4 }), key(a + d, { tiltY: 0, depth: 0 }), key(b)] };
    case "tiltBack":
      return { keys: [key(a, { tiltX: 40, scale: 1.15 }), key(b, { tiltX: 40, scale: 1.15, y: -0.05 })] };
    case "float":
      return { keys: [key(a, { tiltY: -12, tiltX: 6, depth: 0.15, ease: "smooth" }), key(at(0.5), { tiltY: 12, tiltX: -6, depth: 0.15 }), key(b, { tiltY: -12, tiltX: 6, depth: 0.15 })] };
  }
}

// ---- Colour steps (crates/qassa-timeline/src/grade.rs) ----

export const PICKS: Record<PickPreset, Pick> = {
  skin: { hue: 25, width: 40, satMin: 0.12, lumaMin: 0.15, lumaMax: 0.95, soft: 0.5 },
  sky: { hue: 210, width: 55, satMin: 0.12, lumaMin: 0.3, lumaMax: 1, soft: 0.5 },
  greens: { hue: 110, width: 70, satMin: 0.12, lumaMin: 0.05, lumaMax: 1, soft: 0.5 },
  reds: { hue: 0, width: 30, satMin: 0.3, lumaMin: 0.05, lumaMax: 1, soft: 0.5 },
  shadows: { hue: 0, width: 360, satMin: 0, lumaMin: 0, lumaMax: 0.3, soft: 0.5 },
  highlights: { hue: 0, width: 360, satMin: 0, lumaMin: 0.7, lumaMax: 1, soft: 0.5 },
};
export const STEP_TARGETS: ("whole" | PickPreset)[] = ["whole", "skin", "sky", "greens", "reds", "shadows", "highlights"];
export type StepField = "exposure" | "contrast" | "saturation" | "warmth" | "tint" | "hue";
export const STEP_FIELDS: StepField[] = ["exposure", "saturation", "warmth", "hue", "contrast", "tint"];
export const STEP_RANGE: Record<StepField, [number, number, number]> = {
  exposure: [-2, 2, 0.05],
  contrast: [-1, 1, 0.05],
  saturation: [-1, 1, 0.05],
  warmth: [-1, 1, 0.05],
  tint: [-1, 1, 0.05],
  hue: [-180, 180, 1],
};
export const MAX_NODES = 12;

const plainNode = (): GradeNode => ({ exposure: 0, contrast: 0, saturation: 0, warmth: 0, tint: 0, hue: 0 });

/** A new step for a target, with a gentle start that shows what it does. */
export function newStep(target: "whole" | PickPreset): GradeNode {
  const n = plainNode();
  const pick = target === "whole" ? null : { ...PICKS[target] };
  switch (target) {
    case "sky":
      return { ...n, pick, saturation: 0.35, hue: -6 };
    case "skin":
      return { ...n, pick, warmth: 0.2, saturation: -0.05 };
    case "greens":
      return { ...n, pick, saturation: 0.3 };
    case "reds":
      return { ...n, pick, saturation: 0.2 };
    case "shadows":
      return { ...n, pick, exposure: 0.35 };
    case "highlights":
      return { ...n, pick, exposure: -0.35 };
    default:
      return { ...n, pick };
  }
}

/** Which target a step was made for (by its pick), for its label. */
export function stepTarget(n: GradeNode): "whole" | PickPreset | "custom" {
  if (!n.pick) return "whole";
  const hit = (Object.keys(PICKS) as PickPreset[]).find((k) => (["hue", "width", "satMin", "lumaMin", "lumaMax"] as const).every((f) => Math.abs(PICKS[k][f] - n.pick![f]) < 1e-6));
  return hit ?? "custom";
}

export function stepIsPlain(n: GradeNode): boolean {
  return !!n.off || STEP_FIELDS.every((f) => Math.abs(n[f]) < 1e-4);
}

export function clampStep(n: GradeNode, f: StepField, v: number): GradeNode {
  const [lo, hi] = STEP_RANGE[f];
  return { ...n, [f]: Math.min(hi, Math.max(lo, v)) };
}

// ---- Particles ----

export const PARTICLE_SECONDS = 3;

export function newParticles(id: string, kind: ParticleKind, at: Time, end: Time): Particles {
  const duration = Math.max(Math.round(0.5 * S), Math.min(PARTICLE_SECONDS * S, end - at > 0 ? end - at : PARTICLE_SECONDS * S));
  return { id, kind, start: Math.max(0, at), duration, amount: 0.5, size: 1, wind: 0, seed: Math.floor(Math.random() * 1e6) };
}

/** The particles showing at t (the last added first). */
export function particlesAt(list: Particles[] | undefined, t: Time): Particles | undefined {
  return [...(list ?? [])].reverse().find((p) => p.start <= t && t < p.start + p.duration);
}

// ---- Plugins ----

export function pluginValues(info: PluginInfo, use: PluginUse): number[] {
  return info.params.map((p, i) => {
    const v = use.values?.[i];
    return Math.min(p.max, Math.max(p.min, typeof v === "number" && Number.isFinite(v) ? v : p.default));
  });
}

export function withPluginValue(info: PluginInfo, use: PluginUse, i: number, v: number): PluginUse {
  const values = pluginValues(info, use);
  values[i] = Math.min(info.params[i].max, Math.max(info.params[i].min, v));
  return { ...use, values };
}

/** The step a slider moves in: about a hundredth of the range, rounded nicely. */
export function paramStep(min: number, max: number): number {
  const raw = (max - min) / 100;
  const p = Math.pow(10, Math.floor(Math.log10(raw)));
  return [1, 2, 5, 10].map((m) => m * p).find((x) => x >= raw) ?? raw;
}

export const MAX_PLUGINS = 8;

/** The plugins that can go on a clip: sound ones need sound, picture ones a picture. */
export function pluginsFor(all: PluginInfo[], hasPicture: boolean, hasSound: boolean): PluginInfo[] {
  return all.filter((p) => (p.kind === "video" ? hasPicture : hasSound));
}

/** Finds a plugin by what someone typed ("echo", "old tv", "qassa.posterize"). */
export function findPlugin(all: PluginInfo[], words: string): PluginInfo | undefined {
  const w = words.trim().toLowerCase();
  if (!w) return undefined;
  return all.find((p) => p.id.toLowerCase() === w) ?? all.find((p) => p.name.toLowerCase() === w) ?? all.find((p) => w.includes(p.name.toLowerCase()) || p.name.toLowerCase().includes(w));
}
