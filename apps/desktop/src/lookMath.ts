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
export type Slider = (typeof SLIDERS)[number];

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
  const plain = SLIDERS.every((k) => Math.abs(next[k]) < 0.005) && Math.abs(next.fade) < 0.005;
  return plain ? null : next;
}

/** Slider position (-100 to 100) for a look. */
export const sliderValue = (look: Look | null | undefined, key: Slider) => Math.round((look?.[key] ?? 0) * 100);
