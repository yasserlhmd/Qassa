import type { TextWord } from "./api";
import { TICKS_PER_SECOND, type Time } from "./types";

/** Silences longer than this show as a pause mark in the text (as in the engine). */
export const PAUSE_MARK = 0.6 * TICKS_PER_SECOND;
/** A new paragraph starts after a silence this long, so the text reads in thoughts. */
export const PARAGRAPH_GAP = 1.5 * TICKS_PER_SECOND;

export type TextItem =
  | { kind: "word"; i: number }
  | { kind: "pause"; seconds: number }
  | { kind: "break" };

/** The words as a document: words, pause marks between them, paragraph breaks. */
export function textItems(words: TextWord[]): TextItem[] {
  const out: TextItem[] = [];
  words.forEach((w, i) => {
    const prev = words[i - 1];
    if (prev) {
      const gap = w.start - prev.end;
      if (gap > PARAGRAPH_GAP) out.push({ kind: "break" });
      else if (gap > PAUSE_MARK) out.push({ kind: "pause", seconds: Math.round((gap / TICKS_PER_SECOND) * 10) / 10 });
    }
    out.push({ kind: "word", i });
  });
  return out;
}

export interface Selection {
  anchor: number;
  focus: number;
}

/** First and last selected word, in order. */
export function selected(sel: Selection | null): [number, number] | null {
  if (!sel) return null;
  return [Math.min(sel.anchor, sel.focus), Math.max(sel.anchor, sel.focus)];
}

/** Index of the word being said at `t`, or the last one before it. */
export function wordAt(words: TextWord[], t: Time): number {
  let lo = 0;
  let hi = words.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (words[mid].start <= t) {
      found = mid;
      lo = mid + 1;
    } else hi = mid - 1;
  }
  return found;
}

/** "4.2" style seconds for buttons. */
export const shortSeconds = (t: Time) => (Math.round((t / TICKS_PER_SECOND) * 10) / 10).toString();
