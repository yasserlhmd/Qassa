// Small helpers for the Shorts panel.
import { TICKS_PER_SECOND, type Time } from "./types";

/** A suggested short, as the director sends it. Times are timeline flicks. */
export type Sure = "high" | "medium" | "low";
export type Signal =
  | "opensWithQuestion" | "opensWithNumber" | "strongOpening" | "endsCleanly" | "lively" | "goodLength"
  | "endsMidThought" | "longPause" | "slowStart" | "flatOpening" | "tooShort" | "tooLong";
export const GOOD_SIGNALS: ReadonlySet<Signal> = new Set([
  "opensWithQuestion", "opensWithNumber", "strongOpening", "endsCleanly", "lively", "goodLength",
]);
export interface Moment {
  start: Time;
  end: Time;
  title: string;
  hook: string;
  why: string;
  score: number;
  /** Who picked it: the language model or the simple rules. */
  by: "ai" | "rules";
  /** How sure Qassa is, from checks anyone can see. */
  sure: Sure;
  signals: Signal[];
}

/** Warnings first: what might be wrong matters more than praise. */
export function sortSignals(signals: Signal[]): { good: Signal[]; bad: Signal[] } {
  return { good: signals.filter((s) => GOOD_SIGNALS.has(s)), bad: signals.filter((s) => !GOOD_SIGNALS.has(s)) };
}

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
