// Moving icons: the built-in line icons (Tabler Icons, MIT), found by words
// in English or Arabic, and how they move (pop in, draw on, bounce, float),
// on any scene or as stickers in the editor. Pure helpers only.
import { ICON_SET, type IconDef } from "./iconSet";
import { plain } from "./stickerMath";
import type { Animate } from "./types";

export const ICON_PREFIX = "icon-";
/** The sticker name of an icon ("icon-heart"), and back. */
export const iconSticker = (name: string) => `${ICON_PREFIX}${name}`;
export const iconOf = (emoji: string) => (emoji.startsWith(ICON_PREFIX) ? emoji.slice(ICON_PREFIX.length) : null);

const BY_NAME = new Map(ICON_SET.map((i) => [i.name, i]));
export const iconDef = (name: string): IconDef | undefined => BY_NAME.get(name);

/** An icon's name to show: its words in Arabic, its own name in English. */
export function iconLabel(name: string, lang: string): string {
  const arabic = lang === "ar" ? iconDef(name)?.words.find((w) => /[\u0600-\u06ff]/.test(w)) : undefined;
  return arabic ?? name.replace(/-/g, " ");
}

/** The soft outline under a sticker icon, of the opposite lightness (as the engine draws it). */
export const outlineFor = (colour: string) => (lightness(colour) > 0.55 ? "#10131a" : "#ffffff");

/** Icons shown before anything is typed: the ones most videos reach for. */
export const FIRST_ICONS = [
  "check", "x", "heart", "star", "arrow-right", "bulb", "rocket", "trending-up", "chart-bar", "users", "clock", "map-pin",
  "shopping-cart", "gift", "currency-dollar", "percentage", "trophy", "target", "alert-triangle", "phone", "mail", "camera", "music", "sparkles",
];

/** A word as searched: lower case, no marks; Arabic "ال" taken off too. */
function forms(word: string): string[] {
  const p = plain(word);
  return p.startsWith("ال") && p.length > 3 ? [p, p.slice(2)] : [p];
}

const INDEX: { name: string; words: string[] }[] = ICON_SET.map((i) => ({
  name: i.name,
  words: [...new Set(i.words.flatMap((w) => w.split(/\s+/)).flatMap(forms).filter(Boolean))],
}));

/** Icons for what was typed, best first: every word typed must match one of
 * the icon's words (whole word best, then its start, then anywhere). */
export function searchIcons(query: string, most = 24): string[] {
  const asked = query.split(/\s+/).map((w) => forms(w)).filter((f) => f[0]);
  if (asked.length === 0) return FIRST_ICONS.filter((n) => BY_NAME.has(n)).slice(0, most);
  const scored: [number, number, string][] = [];
  INDEX.forEach((icon, order) => {
    let score = 0;
    for (const word of asked) {
      let best = 0;
      for (const f of word) {
        for (const w of icon.words) {
          if (w === f) best = Math.max(best, 3);
          else if (w.startsWith(f)) best = Math.max(best, 2);
          else if (f.length >= 3 && w.includes(f)) best = Math.max(best, 1);
        }
      }
      if (best === 0) return;
      score += best;
    }
    // The icon's own name matching counts most.
    if (asked.length === 1 && asked[0].includes(icon.name)) score += 2;
    scored.push([score, order, icon.name]);
  });
  return scored.sort((a, b) => b[0] - a[0] || a[1] - b[1]).slice(0, most).map(([, , n]) => n);
}

/** How an icon moves: it always pops in; then it may draw itself on, bounce or float. */
export type IconMotion = "pop" | "draw" | "bounce" | "float";
export const ICON_MOTIONS: IconMotion[] = ["pop", "draw", "bounce", "float"];
export const motionAnimate = (m: IconMotion): Animate | undefined => (m === "pop" ? undefined : m);

/** An icon's colour on a background: the brand's when it reads there, else white or near black. */
export function iconColour(brand: string[], back: string): string {
  const own = brand.find((c) => /^#[0-9a-fA-F]{6}$/.test(c));
  const light = lightness(back) > 0.6;
  if (own && Math.abs(lightness(own) - lightness(back)) > 0.35) return own.toLowerCase();
  return light ? "#1d2433" : "#ffffff";
}
function lightness(hex: string): number {
  if (!/^#[0-9a-fA-F]{6}$/.test(hex)) return 0;
  const n = parseInt(hex.slice(1), 16);
  return (0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255;
}

/** An icon on scenes, as scene_place reads it. */
export interface SceneSticker { icon: string; colour: string; x: number; y: number; size: number; start: number; seconds: number; animate?: Animate }

/** An icon over a whole plan `seconds` long: in the top corner where reading
 * ends (right, or left in Arabic), clear of the words in the middle. */
export function sceneIcon(icon: string, motion: IconMotion, colour: string, seconds: number, rtl: boolean): SceneSticker {
  return { icon, colour, x: rtl ? 0.16 : 0.84, y: 0.1, size: 0.16, start: 0, seconds: Math.max(0.5, Math.round(seconds * 1000) / 1000), animate: motionAnimate(motion) };
}
