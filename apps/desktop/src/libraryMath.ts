// The Library panel's rules: which kinds show, where a new item goes, and
// the quick words for time cards.
import type { Lang } from "./i18n";
import type { LibraryItem, LibraryKind, Overlay, Time } from "./types";
import { TICKS_PER_SECOND } from "./types";

/** The kinds the panel shows, in tab order. Transitions and fonts are not shown yet. */
export const LIBRARY_KINDS = ["text-holder", "card", "cta", "shape", "sticker", "intro", "outro", "sound"] as const satisfies readonly LibraryKind[];
export type ShownKind = (typeof LIBRARY_KINDS)[number];

export const isShown = (k: LibraryKind): k is ShownKind => (LIBRARY_KINDS as readonly LibraryKind[]).includes(k);
/** Items drawn as one SVG picture. */
export const isSvg = (item: LibraryItem) => item.file.toLowerCase().endsWith(".svg");
/** Items that fill the whole frame. */
export const isFull = (k: LibraryKind) => k === "card" || k === "intro" || k === "outro";

export const POSITIONS = [
  { pos: "top", y: 0.18 },
  { pos: "middle", y: 0.5 },
  { pos: "bottom", y: 0.8 },
] as const;
export type Pos = (typeof POSITIONS)[number]["pos"];

/** The position chip nearest to a height. */
export function posOf(y: number): Pos {
  let best: (typeof POSITIONS)[number] = POSITIONS[0];
  for (const p of POSITIONS) if (Math.abs(p.y - y) < Math.abs(best.y - y)) best = p;
  return best.pos;
}

export const DEFAULT_SECONDS = 3;
export const MIN_SECONDS = 0.5;
export const MAX_SECONDS = 15;
export const MIN_SIZE = 0.1;
export const MAX_SIZE = 1;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Where a new item sits and how wide it is, as parts of the frame. */
export function placement(item: LibraryItem): { x: number; y: number; size: number; full: boolean } {
  switch (item.kind) {
    case "card":
    case "intro":
    case "outro":
      return { x: 0.5, y: 0.5, size: 1, full: true };
    case "shape":
      return { x: 0.5, y: 0.5, size: 0.4, full: false };
    case "sticker":
      return { x: 0.5, y: 0.5, size: 0.25, full: false };
    case "cta":
      return { x: 0.5, y: 0.78, size: 0.5, full: false };
    case "text-holder":
      return { x: 0.5, y: item.id.includes("lower-third") ? 0.8 : 0.5, size: 0.85, full: false };
    default:
      return { x: 0.5, y: 0.5, size: 0.4, full: false };
  }
}

/** When a new item starts and how long it stays: its own length (or 3 s)
 * from the playhead, made to end with the video when it can. */
export function timing(item: LibraryItem, at: Time, end: Time): { start: Time; duration: Time } {
  const want = Math.round((item.durationSec ?? DEFAULT_SECONDS) * TICKS_PER_SECOND);
  if (end <= 0) return { start: Math.max(0, at), duration: want };
  const least = Math.min(want, TICKS_PER_SECOND);
  const start = Math.max(0, Math.min(at, end - least));
  const duration = Math.max(Math.min(least, end), Math.min(want, end - start));
  return { start, duration };
}

/** Each field's starting words, in the interface language. */
export function defaultTexts(item: LibraryItem, lang: Lang): Record<string, string> {
  const out: Record<string, string> = {};
  for (const f of item.fields ?? []) out[f.id] = f.default[lang] || f.default.en;
  return out;
}

export function newOverlay(id: string, item: LibraryItem, lang: Lang, at: Time, end: Time): Overlay {
  const fields = item.fields ?? [];
  const o: Overlay = {
    id,
    item: item.id,
    file: item.file,
    ...placement(item),
    ...timing(item, at, end),
    fixedColours: item.theme === "fixed",
  };
  if (fields.length) {
    o.texts = defaultTexts(item, lang);
    o.fields = fields.map((f) => ({ id: f.id, maxLines: f.maxLines ?? 1, w: f.box?.w ?? 0, size: f.size ?? 0 }));
  }
  return o;
}

export function overlaysAt(overlays: Overlay[], t: Time): Overlay[] {
  return overlays.filter((o) => t >= o.start && t < o.start + o.duration);
}

/** "CC0-1.0" → "CC0 1.0". */
export const licenceName = (spdx: string) => spdx.replace(/-/g, " ");
/** Licences that ask for nothing, not even a credit. */
export const noCredit = (spdx: string) => spdx === "CC0-1.0";
/** Made by the Qassa project itself. */
export const madeForQassa = (item: LibraryItem) => item.author === "Qassa contributors" || (item.source ?? "").startsWith("Made for Qassa");

// ---- Quick words for time and day cards ----

interface Unit { en: [string, string]; ar: { one: string; two: string; few: string; many: string } }
interface Pattern { en: string; ar: string; units?: Unit[] }

function asPattern(p: unknown): Pattern | null {
  if (!p || typeof p !== "object") return null;
  const o = p as Record<string, unknown>;
  if (typeof o.en !== "string" || typeof o.ar !== "string") return null;
  const units = Array.isArray(o.units)
    ? (o.units as unknown[]).filter((u): u is Unit => {
        const x = u as Unit | null;
        return !!x && Array.isArray(x.en) && x.en.length === 2 && !!x.ar && typeof x.ar.one === "string";
      })
    : undefined;
  return { en: o.en, ar: o.ar, units };
}

const AR_DIGITS = "٠١٢٣٤٥٦٧٨٩";
export const arabicDigits = (n: number) => String(n).replace(/\d/g, (d) => AR_DIGITS[Number(d)]);

const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** "{n} {unit} later" filled in: Arabic uses the singular and dual with no
 * number for 1 and 2, the plural for 3 to 10, the singular from 11, and
 * says a round thousand in words. */
export function fillPattern(pattern: unknown, lang: Lang, n: number, unitEn?: string): string | null {
  const p = asPattern(pattern);
  if (!p) return null;
  const unit = unitEn ? p.units?.find((u) => u.en[0] === unitEn) : undefined;
  if (unitEn && !unit) return null;
  if (lang === "en") {
    const word = unit ? unit.en[n === 1 ? 0 : 1] : "";
    return capital(p.en.replace("{n}", n === 1 && unit ? "one" : String(n)).replace("{unit}", word).replace(/\s+/g, " ").trim());
  }
  if (!unit) return p.ar.replace("{n}", arabicDigits(n));
  const prefix = p.ar.slice(0, p.ar.indexOf("{n}")).trim();
  const after = p.ar.slice(p.ar.indexOf("{unit}") + "{unit}".length).trim();
  let body: string;
  if (n === 1) body = unit.ar.one;
  else if (n === 2) body = unit.ar.two;
  else if (n === 1000) body = `ألف ${unit.ar.many}`;
  else if (n <= 10) body = `${arabicDigits(n)} ${unit.ar.few}`;
  else body = `${arabicDigits(n)} ${unit.ar.many}`;
  return [prefix, body, after].filter(Boolean).join(" ");
}

const TIME_PICKS: [number, string][] = [
  [1000, "year"],
  [5, "minute"],
  [2, "hour"],
  [1, "day"],
  [3, "day"],
  [1, "week"],
  [10, "year"],
];
const DAY_PICKS = [1, 2, 7, 30, 100];

/** A few ready-made values for a card with a pattern, in the interface language. */
export function quickWords(pattern: unknown, lang: Lang): string[] {
  const p = asPattern(pattern);
  if (!p) return [];
  const out = p.units?.length
    ? TIME_PICKS.map(([n, u]) => fillPattern(p, lang, n, u))
    : p.en.includes("{n}")
      ? DAY_PICKS.map((n) => fillPattern(p, lang, n))
      : [];
  return [...new Set(out.filter((s): s is string => !!s))];
}

/** Rounds to 3 places so small drags do not make long numbers. */
export const round3 = (v: number) => Math.round(v * 1000) / 1000;
export const clampSize = (v: number) => round3(clamp(v, MIN_SIZE, MAX_SIZE));
export const clampSeconds = (v: number) => clamp(v, MIN_SECONDS, MAX_SECONDS);
