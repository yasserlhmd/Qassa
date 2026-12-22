// Titles, the brand kit and templates: the small rules behind their panels.
import type { Key } from "./i18n";
import type { CaptionStyle, Time, Title, TitleLook, TitleMotion } from "./types";
import { TICKS_PER_SECOND } from "./types";

export const TITLE_MOTIONS: { motion: TitleMotion; label: Key }[] = [
  { motion: "fade", label: "titleMotionFade" },
  { motion: "pop", label: "titleMotionPop" },
  { motion: "slide", label: "titleMotionSlide" },
  { motion: "type", label: "titleMotionType" },
];

export const TITLE_LOOKS: { look: TitleLook; label: Key }[] = [
  { look: "hook", label: "titleLookHook" },
  { look: "banner", label: "titleLookBanner" },
  { look: "note", label: "titleLookNote" },
  { look: "card", label: "titleLookCard" },
];

/** How long a title stays, in seconds. Three is about how long a short
 * line takes to read twice. */
export const TITLE_SECONDS = [2, 3, 5];

/** A new title at `at`, kept inside a video `end` long and at least half a
 * second, so it never starts past the end or vanishes before it is read. */
export function newTitle(id: string, text: string, at: Time, look: TitleLook, seconds: number, end: Time, motion: TitleMotion = "fade"): Title {
  const want = Math.round(seconds * TICKS_PER_SECOND);
  const min = TICKS_PER_SECOND / 2;
  const start = Math.max(0, Math.min(at, end - min));
  const duration = Math.max(min, Math.min(want, end - start));
  return { id, text: text.trim(), start, duration, look, ...(motion === "fade" ? {} : { motion }) };
}

/** The title on screen at `t`, if any (the latest one wins). */
export function titleAt(titles: Title[], t: Time): Title | undefined {
  return [...titles].reverse().find((x) => t >= x.start && t < x.start + x.duration);
}

/** Colours that read well behind white or black words on a phone. */
export const SWATCHES = ["#ff7a45", "#ff3b7f", "#7c5cff", "#1fa2ff", "#12b886", "#ffd43b"];

export const isHex = (s: string) => /^#[0-9a-fA-F]{6}$/.test(s);

/** "@name" from what was typed: trims, and adds the @ to a bare one-word name. */
export function cleanHandle(s: string): string {
  const t = s.trim().slice(0, 40);
  if (!t || t.startsWith("@") || /\s/.test(t)) return t;
  return `@${t}`;
}

export type Format = "vertical" | "landscape" | "square";

/** A starting look for a new video: its shape and caption style. The brand
 * kit is added to every new video anyway. */
export interface Template { id: string; format: Format; title: Key; hint: Key; captions: CaptionStyle }

const base: CaptionStyle = { enabled: true, look: "pop", place: "bottom", size: 1, maxWords: 4 };

export const TEMPLATES: Template[] = [
  { id: "talk", format: "vertical", title: "tplTalk", hint: "tplTalkHint", captions: { ...base, maxWords: 3, animation: "words", keywords: true, emoji: true } },
  { id: "tutorial", format: "landscape", title: "tplTutorial", hint: "tplTutorialHint", captions: { ...base, look: "boxed", size: 0.8, maxWords: 7 } },
  { id: "vlog", format: "vertical", title: "tplVlog", hint: "tplVlogHint", captions: { ...base, look: "yellow", maxWords: 5, animation: "pop" } },
  { id: "quote", format: "square", title: "tplQuote", hint: "tplQuoteHint", captions: { ...base, place: "middle", size: 1.3, maxWords: 4 } },
  { id: "podcast", format: "vertical", title: "tplPodcast", hint: "tplPodcastHint", captions: { ...base, look: "boxed", maxWords: 5, animation: "words" } },
  { id: "promo", format: "vertical", title: "tplPromo", hint: "tplPromoHint", captions: { ...base, look: "yellow", size: 1.15, maxWords: 3, animation: "pop", keywords: true } },
  { id: "event", format: "landscape", title: "tplEvent", hint: "tplEventHint", captions: { ...base, enabled: false } },
];
