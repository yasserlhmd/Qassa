// The pro tools' arithmetic, kept apart from the screens so it is tested on
// its own: the sound mix (fades, balance, bass and treble, volume over time),
// blend and mask, pro colour, and the scopes drawn from a frame.
import type { Blend, Clip, GainKey, Layer, Look, Mask, MaskShape, Sound, Time } from "./types";

export const TICKS = 705_600_000;
const near = TICKS / 20;

// ---- Sound mix ----

export const MAX_FADE_S = 10;
export const MAX_EQ_DB = 12;

export const soundPlain = (s: Sound | null | undefined): boolean =>
  !s ||
  ((s.fadeIn ?? 0) === 0 &&
    (s.fadeOut ?? 0) === 0 &&
    Math.abs(s.pan ?? 0) < 1e-4 &&
    Math.abs(s.bass ?? 0) < 1e-3 &&
    Math.abs(s.treble ?? 0) < 1e-3 &&
    // Keys stay even at full volume: the next one is measured from them.
    (s.keys ?? []).length === 0);

/** The mix with some fields changed; one that changes nothing is none. */
export function withSound(s: Sound | null | undefined, patch: Partial<Sound>): Sound | null {
  const next: Sound = { ...(s ?? {}), ...patch };
  next.fadeIn = Math.round(Math.max(0, Math.min(MAX_FADE_S * TICKS, next.fadeIn ?? 0)));
  next.fadeOut = Math.round(Math.max(0, Math.min(MAX_FADE_S * TICKS, next.fadeOut ?? 0)));
  next.pan = clamp(next.pan ?? 0, -1, 1);
  next.bass = clamp(next.bass ?? 0, -MAX_EQ_DB, MAX_EQ_DB);
  next.treble = clamp(next.treble ?? 0, -MAX_EQ_DB, MAX_EQ_DB);
  if (!next.keys?.length) delete next.keys;
  return soundPlain(next) ? null : next;
}

/** Source time shown at timeline time `t` of the clip. */
export const sourceAt = (c: Pick<Clip, "start" | "sourceIn" | "speed">, t: Time): Time => c.sourceIn + Math.round((t - c.start) * (c.speed ?? 1));

/** Volume keys' gain at source time `t`: straight lines between keys, held at the ends. */
export function keyGain(keys: GainKey[] | undefined, t: Time): number {
  if (!keys?.length) return 1;
  if (t <= keys[0].at) return keys[0].gain;
  for (let i = 1; i < keys.length; i++) {
    if (t < keys[i].at) {
      const a = keys[i - 1];
      const b = keys[i];
      return a.gain + ((b.gain - a.gain) * (t - a.at)) / (b.at - a.at);
    }
  }
  return keys[keys.length - 1].gain;
}

/** The mix with the volume at timeline time `t` of the clip set to `gain` (a key there). */
export function withGainHere(s: Sound | null | undefined, clip: Pick<Clip, "start" | "sourceIn" | "speed">, t: Time, gain: number): Sound | null {
  const at = sourceAt(clip, t);
  const keys = (s?.keys ?? []).filter((k) => Math.abs(k.at - at) > near);
  keys.push({ at, gain: clamp(gain, 0, 4) });
  keys.sort((a, b) => a.at - b.at);
  return withSound(s, { keys });
}

export const withoutGainKeys = (s: Sound | null | undefined) => withSound(s, { keys: [] });

/** Left and right gains of a balance: only the far side gets quieter. */
export const panGains = (pan: number): [number, number] => [Math.min(1, 1 - pan), Math.min(1, 1 + pan)];

// ---- Blend and mask ----

export const BLENDS: Blend[] = ["normal", "multiply", "screen", "overlay", "add", "darken", "lighten", "difference"];
export const SHAPES: MaskShape[] = ["rectangle", "ellipse"];
/** A new mask: an oval in the middle, softly edged (a spotlight or a vignette cut-out). */
export const NEW_MASK: Mask = { shape: "ellipse", x: 0.2, y: 0.2, w: 0.6, h: 0.6, feather: 0.15, invert: false };

export const layerPlain = (l: Layer | null | undefined) => !l || (l.blend === "normal" && !l.mask);

export function withLayer(l: Layer | null | undefined, patch: Partial<Layer>): Layer | null {
  const next: Layer = { blend: "normal", ...(l ?? {}), ...patch };
  if (next.mask) next.mask = fitMask(next.mask);
  else delete next.mask;
  return layerPlain(next) ? null : next;
}

/** A mask kept to what the engine accepts. */
export function fitMask(m: Mask): Mask {
  return {
    shape: m.shape,
    w: clamp(m.w, 0.02, 2),
    h: clamp(m.h, 0.02, 2),
    x: clamp(m.x, -1, 2),
    y: clamp(m.y, -1, 2),
    feather: clamp(m.feather, 0, 0.5),
    invert: !!m.invert,
  };
}

/** The mask moved so its middle is at (`cx`, `cy`), size kept. */
export const centreMask = (m: Mask, cx: number, cy: number): Mask => fitMask({ ...m, x: cx - m.w / 2, y: cy - m.h / 2 });
/** The mask resized to `w` x `h` about its middle. */
export const sizeMask = (m: Mask, w: number, h: number): Mask => fitMask({ ...m, x: m.x + (m.w - w) / 2, y: m.y + (m.h - h) / 2, w, h });

/** One channel (0 to 1) of `top` blended over `below`, as the engine does it. */
export function blendMix(mode: Blend, below: number, top: number): number {
  let v: number;
  switch (mode) {
    case "multiply": v = below * top; break;
    case "screen": v = 1 - (1 - below) * (1 - top); break;
    case "overlay": v = below < 0.5 ? 2 * below * top : 1 - 2 * (1 - below) * (1 - top); break;
    case "add": v = below + top; break;
    case "darken": v = Math.min(below, top); break;
    case "lighten": v = Math.max(below, top); break;
    case "difference": v = Math.abs(below - top); break;
    default: v = top;
  }
  return clamp(v, 0, 1);
}

// ---- Pro colour ----

export const PRO_SLIDERS = ["tint", "shadows", "highlights"] as const;
export type ProSlider = (typeof PRO_SLIDERS)[number];

/** The look with a .cube grade (or none), at `mix` strength. */
export function withLut(look: Look | null | undefined, lut: string | null, mix = 1): Look | null {
  const next: Look = { light: 0, contrast: 0, colour: 0, warmth: 0, fade: 0, ...(look ?? {}) };
  delete next.preset;
  if (lut) {
    next.lut = lut;
    next.lutMix = Math.round(clamp(mix, 0, 1) * 100) / 100;
    if (next.lutMix >= 1) delete next.lutMix;
  } else {
    delete next.lut;
    delete next.lutMix;
  }
  return next;
}

export const lutName = (path: string | null | undefined) => (path ? (path.split(/[\\/]/).pop() ?? path).replace(/\.cube$/i, "") : "");

// ---- Scopes ----

export interface Scopes {
  /** 64 bins per channel (red, green, blue, luma), each 0 to 1 of the tallest bin. */
  histogram: [number[], number[], number[], number[]];
  /** Waveform: for each of `cols` columns, 32 luma rows (top = bright), 0 to 1. */
  waveform: number[][];
  /** Share of pixels clipped to black or white (0 to 1). */
  crushed: number;
  clipped: number;
}

const BINS = 64;
const ROWS = 32;

/** Histogram and luma waveform of an RGBA picture. */
export function scopes(data: Uint8ClampedArray | number[], width: number, height: number, cols = 48): Scopes {
  const hist = [0, 1, 2, 3].map(() => new Array<number>(BINS).fill(0)) as Scopes["histogram"];
  const wave = Array.from({ length: cols }, () => new Array<number>(ROWS).fill(0));
  let crushed = 0;
  let clipped = 0;
  const n = width * height;
  for (let i = 0; i < n; i++) {
    const r = data[i * 4], g = data[i * 4 + 1], b = data[i * 4 + 2];
    const y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    hist[0][(r * BINS) >> 8]++;
    hist[1][(g * BINS) >> 8]++;
    hist[2][(b * BINS) >> 8]++;
    hist[3][Math.min(BINS - 1, Math.floor((y * BINS) / 256))]++;
    const col = Math.min(cols - 1, Math.floor(((i % width) * cols) / width));
    wave[col][ROWS - 1 - Math.min(ROWS - 1, Math.floor((y * ROWS) / 256))]++;
    if (y <= 2) crushed++;
    if (y >= 253) clipped++;
  }
  for (const h of hist) {
    const top = Math.max(1, ...h);
    for (let i = 0; i < h.length; i++) h[i] /= top;
  }
  for (const col of wave) {
    const top = Math.max(1, ...col);
    for (let i = 0; i < col.length; i++) col[i] = col[i] / top;
  }
  return { histogram: hist, waveform: wave, crushed: n ? crushed / n : 0, clipped: n ? clipped / n : 0 };
}

function clamp(v: number, lo: number, hi: number) {
  return Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : lo;
}
