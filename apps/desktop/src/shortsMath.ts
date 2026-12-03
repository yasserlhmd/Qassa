// Small helpers for the Shorts panel.
import { TICKS_PER_SECOND, type Time } from "./types";

/** A suggested short, as the director sends it. Times are timeline flicks. */
export interface Moment { start: Time; end: Time; title: string; hook: string; why: string; score: number }

/** "1:05" from flicks. */
export function clock(t: Time): string {
  const s = Math.max(0, Math.round(t / TICKS_PER_SECOND));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** Where a moment is and how long: "0:41–1:15 · 34 s". */
export function momentSpan(m: Pick<Moment, "start" | "end">, secondsWord = "s"): string {
  const secs = Math.round((m.end - m.start) / TICKS_PER_SECOND);
  return `${clock(m.start)}–${clock(m.end)} · ${secs} ${secondsWord}`;
}

/** Size for people: "2.5 GB", "574 MB". */
export function niceSize(bytes: number): string {
  return bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`;
}
