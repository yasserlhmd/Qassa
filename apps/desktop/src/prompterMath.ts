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

/** The file ending for a recording made as `mime` ("video/mp4…" or else webm). */
export function recordingExt(mime: string): "mp4" | "webm" {
  return mime.toLowerCase().includes("mp4") ? "mp4" : "webm";
}

/** The video shape for a camera picture `width` x `height` (landscape if unknown). */
export function shapeOf(width?: number, height?: number): "vertical" | "landscape" | "square" {
  if (!width || !height) return "landscape";
  return width > height ? "landscape" : width < height ? "vertical" : "square";
}

/** Escape closes the teleprompter, but not while typing in a box (`tag` is
 * the focused element's tag name) and not while recording. */
export function escapeCloses(tag: string | undefined, recording: boolean): boolean {
  if (recording) return false;
  const t = (tag ?? "").toUpperCase();
  return t !== "TEXTAREA" && t !== "INPUT" && t !== "SELECT";
}

/** Runs jobs one after another, in the order given. After one fails, the
 * rest are skipped; `end` says whether all of them worked (and gives the
 * first error). Recording pieces go through this so they reach the file in
 * order. */
export function serialQueue() {
  let chain: Promise<void> = Promise.resolve();
  let error: unknown = null;
  let failed = false;
  return {
    push(job: () => Promise<unknown>) {
      chain = chain.then(async () => {
        if (failed) return;
        try {
          await job();
        } catch (e) {
          failed = true;
          error = e;
        }
      });
    },
    async end(): Promise<{ ok: true } | { ok: false; error: unknown }> {
      await chain;
      return failed ? { ok: false, error } : { ok: true };
    },
  };
}
