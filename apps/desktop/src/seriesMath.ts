// Series: the episode words and numbers, and a new series' starting values.
import type { Lang } from "./i18n";
import { arabicDigits } from "./libraryMath";
import type { CaptionStyle, Look } from "./types";
import type { VideoFormat } from "./api";

/** An opening or ending: a video or picture file, or a library card. */
export type SeriesPart = { kind: "file"; path: string } | { kind: "card"; item: string };

export interface Series {
  id: string;
  name: string;
  format: VideoFormat;
  intro: SeriesPart | null;
  outro: SeriesPart | null;
  look: Look | null;
  captions: CaptionStyle | null;
  /** The episodes' language: "Episode 3" or "الحلقة ٣". */
  lang: Lang;
  /** The number the next episode gets. */
  next: number;
}

export const MAX_EPISODE = 9999;

/** "Episode 3", or "الحلقة ٣" in Arabic. Kept the same as the app's Rust side. */
export const episodeTitle = (n: number, lang: Lang) => (lang === "ar" ? `الحلقة ${arabicDigits(n)}` : `Episode ${n}`);

/** A typed episode number made whole and kept between 1 and 9999. */
export function episodeNumber(v: unknown): number {
  const n = Math.round(Number(v));
  return Number.isFinite(n) ? Math.min(MAX_EPISODE, Math.max(1, n)) : 1;
}

/** The title after the number changes: the ready-made words follow the
 * number; words the person typed stay. */
export function titleAfter(title: string, before: number, after: number, lang: Lang): string {
  const own = title.trim() !== "" && title.trim() !== episodeTitle(before, lang);
  return own ? title : episodeTitle(after, lang);
}

/** A new series, in the interface language. */
export const blankSeries = (lang: Lang): Series => ({
  id: "",
  name: "",
  format: "vertical",
  intro: null,
  outro: null,
  look: null,
  captions: null,
  lang,
  next: 1,
});

/** A file's name without its folder, for showing which clip was chosen. */
export const partFile = (p: SeriesPart | null) => (p?.kind === "file" ? (p.path.split(/[\\/]/).pop() ?? p.path) : null);

/** A library card's name without its kind ("Intro: logo reveal" is "Logo reveal"). */
export function cardLabel(name: string): string {
  const rest = name.replace(/^[^:：]*[:：]\s*/, "");
  return rest.charAt(0).toUpperCase() + rest.slice(1);
}
