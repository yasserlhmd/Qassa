import { stepIsPlain } from "./advancedMath";
import type { Look } from "./types";

/** Ready-made looks. Each is a gentle mix of the four sliders; "auto" is
 * measured on the clip itself. Kept mild on purpose: faces must stay natural. */
export const PRESETS: { id: string; look: Look | null }[] = [
  { id: "original", look: null },
  { id: "auto", look: null },
  { id: "warm", look: { preset: "warm", light: 0.05, contrast: 0.08, colour: 0.08, warmth: 0.45, fade: 0 } },
  { id: "cool", look: { preset: "cool", light: 0.03, contrast: 0.06, colour: 0, warmth: -0.45, fade: 0 } },
  { id: "vivid", look: { preset: "vivid", light: 0.05, contrast: 0.22, colour: 0.35, warmth: 0.05, fade: 0 } },
  { id: "soft", look: { preset: "soft", light: 0.12, contrast: -0.18, colour: -0.1, warmth: 0.12, fade: 0.35 } },
  { id: "film", look: { preset: "film", light: -0.04, contrast: 0.18, colour: -0.18, warmth: 0.18, fade: 0.45 } },
  { id: "mono", look: { preset: "mono", light: 0.02, contrast: 0.2, colour: -1, warmth: 0, fade: 0.1 } },
];

export const SLIDERS = ["light", "contrast", "colour", "warmth"] as const;
/** Every colour slider: the four shown, and pro colour's three. */
export type Slider = (typeof SLIDERS)[number] | "tint" | "shadows" | "highlights";
const COLOUR_KEYS = ["light", "contrast", "colour", "warmth", "tint", "shadows", "highlights"] as const;

export const PLAIN: Look = { light: 0, contrast: 0, colour: 0, warmth: 0, fade: 0 };

/** Which tile is lit for the clips' current look. */
export function presetOf(look: Look | null | undefined): string {
  if (!look) return "original";
  return look.preset ?? "custom";
}

/** The look after moving one slider (a value from -100 to 100): it stops
 * being a ready-made one, and all zeros is no look at all. */
export function withSlider(look: Look | null | undefined, key: Slider, value: number): Look | null {
  const next: Look = { ...PLAIN, ...(look ?? {}), [key]: Math.max(-1, Math.min(1, value / 100)) };
  delete next.preset;
  return isPlain(next) ? null : next;
}

/** True when the colours are left as they are (grain, edges and bars aside). */
export const colourIsPlain = (look: Look | null | undefined) =>
  !look || (COLOUR_KEYS.every((k) => Math.abs(look[k] ?? 0) < 0.005) && Math.abs(look.fade ?? 0) < 0.005 && (!look.lut || (look.lutMix ?? 1) < 0.005) && (look.nodes ?? []).every(stepIsPlain));

/** True when the look changes nothing at all. */
export const isPlain = (look: Look | null | undefined) => colourIsPlain(look) && !hasFinish(look);

// ---- Finishing touches: film grain, dark edges, cinema bars ----

export interface Finish { grain: number; vignette: number; letterbox: boolean }
/** What each touch starts at when switched on: noticeable, never heavy. */
export const FINISH_DEFAULT = { grain: 0.3, vignette: 0.4 } as const;

export const finishOf = (look: Look | null | undefined): Finish => ({
  grain: look?.grain ?? 0,
  vignette: look?.vignette ?? 0,
  letterbox: look?.letterbox ?? false,
});

export const hasFinish = (look: Look | null | undefined) => {
  const f = finishOf(look);
  return f.grain > 0.005 || f.vignette > 0.005 || f.letterbox;
};

/** The look with some touches changed. The colours (and the ready-made
 * look's name) stay; nothing left at all is no look. */
/** Cinema bars suit wide videos only: on a tall or square one they would
 * black out most of the picture, so the engine draws none there. */
export function barsFit(width: number, height: number): boolean {
  return width > height;
}

export function withFinish(look: Look | null | undefined, patch: Partial<Finish>): Look | null {
  const next: Look = { ...PLAIN, ...(look ?? {}), ...patch };
  for (const k of ["grain", "vignette"] as const) {
    const v = Math.max(0, Math.min(1, next[k] ?? 0));
    if (v < 0.005) delete next[k];
    else next[k] = Math.round(v * 100) / 100;
  }
  if (!next.letterbox) delete next.letterbox;
  return isPlain(next) ? null : next;
}

/** A newly picked look keeps the touches the clips had. */
export function keepFinish(next: Look | null, from: Look | null | undefined): Look | null {
  // Colour steps stay too: they come after the main look.
  if (from?.nodes?.length) next = { ...(next ?? { light: 0, contrast: 0, colour: 0, warmth: 0, fade: 0 }), nodes: from.nodes };
  if (!hasFinish(from)) return next;
  const f = finishOf(from);
  return withFinish(next, { grain: f.grain, vignette: f.vignette, letterbox: f.letterbox });
}

/** Slider position (-100 to 100) for a look. */
export const sliderValue = (look: Look | null | undefined, key: Slider) => Math.round((look?.[key] ?? 0) * 100);
