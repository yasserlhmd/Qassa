// The teleprompter's sums: how long a script takes to read, and how fast the
// words must move so the reader keeps pace. Pure, so it can be tested.

export const WPM_MIN = 60;
export const WPM_MAX = 260;
export const WPM_DEFAULT = 130;
export const SIZE_MIN = 28;
export const SIZE_MAX = 96;
export const SIZE_DEFAULT = 48;
/** Seconds counted down before the words start moving. */
export const COUNTDOWN = 3;

/** Words in a script, in any language: runs of non-space characters. */
export function countWords(text: string): number {
  const words = text.trim().split(/\s+/u);
  return words[0] === "" ? 0 : words.length;
}

/** Seconds it takes to read `words` at `wpm` words a minute. */
export function readSeconds(words: number, wpm: number): number {
  if (words <= 0 || wpm <= 0) return 0;
  return (words / wpm) * 60;
}

/** "1:05" from seconds, rounded up so a short script never says 0:00. */
export function readClock(seconds: number): string {
  const s = Math.ceil(Math.max(0, seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** Words that fit on one line, from the text's height and line height. */
export function wordsPerLine(words: number, textHeight: number, lineHeight: number): number {
  const lines = Math.max(1, Math.round(textHeight / Math.max(1, lineHeight)));
  return words / lines;
}

/** Pixels a second the text moves up so `wpm` words a minute pass the reading line. */
export function pixelsPerSecond(wpm: number, perLine: number, lineHeight: number): number {
  if (wpm <= 0 || perLine <= 0 || lineHeight <= 0) return 0;
  return (wpm / 60 / perLine) * lineHeight;
}

/** The next scroll offset after `dt` seconds, never past `max`. */
export function nextOffset(offset: number, dt: number, speed: number, max: number): number {
  return Math.min(Math.max(0, max), Math.max(0, offset + Math.max(0, dt) * speed));
}

export function clamp(v: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, Number.isFinite(v) ? v : lo));
}
