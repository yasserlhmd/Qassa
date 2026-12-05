import type { FontInfo } from "./api";
import type { Timeline } from "./types";
import { looksArabic } from "./speakMath";

/** The project's words are Arabic: its captions were heard in Arabic, or
 * (without captions) most of its titles are in Arabic. Like the engine's own check. */
export function projectIsArabic(tl: Timeline): boolean {
  const first = Object.values(tl.transcripts ?? {})[0];
  if (first) return first.language === "ar";
  return looksArabic((tl.titles ?? []).map((t) => t.text).join(""));
}

/** The fonts to offer: Arabic ones first; an Arabic project only gets fonts with Arabic letters. */
export function fontsToShow(fonts: FontInfo[], arabicProject: boolean): FontInfo[] {
  const shown = arabicProject ? fonts.filter((f) => f.arabic) : fonts;
  return [...shown.filter((f) => f.arabic), ...shown.filter((f) => !f.arabic)];
}

/** Is `f` the font the words are in now? No font set means the built-in one. */
export function isPicked(f: FontInfo, font: string | undefined): boolean {
  if (!font) return f.builtIn;
  return f.family.toLowerCase() === font.trim().toLowerCase();
}

/** The caption style's `font` for a picked font: unset for the built-in one. */
export function fontValue(f: FontInfo): string | undefined {
  return f.builtIn ? undefined : f.family;
}

/** The name the app shows a downloaded font's name in (its own family, under a name of ours). */
export function faceName(id: string): string {
  return `Qassa Font ${id}`;
}
