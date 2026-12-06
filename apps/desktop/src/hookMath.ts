// Try two hooks: versions of the video that differ only in the opening.
// Mirrors crates/qassa-timeline/src/hooks.rs where it must agree with it.
import type { Title } from "./types";
import { TICKS_PER_SECOND } from "./types";

export interface HookTry { text: string; opening: string | null; /** The letter shown on screen, sent so the file is named the same. */ letter?: string }
export const MAX_TRIES = 4;

/** "A", "B", "C"… */
export const hookLetter = (i: number) => String.fromCharCode(65 + Math.min(25, i));

/** The video's hook words: the first hook title in the first two seconds,
 * else the first title of any look in the first second. */
export function currentHook(titles: Title[] | undefined): string {
  const list = titles ?? [];
  const early = (limit: number, hookOnly: boolean) =>
    list.filter((t) => t.start < limit * TICKS_PER_SECOND && (!hookOnly || t.look === "hook")).sort((a, b) => a.start - b.start)[0];
  return (early(2, true) ?? early(1, false))?.text ?? "";
}

/** The hooks to send: the first always (it is the video as it is, or with
 * its words), the others only when they change something. Fewer than two
 * means there is nothing to try. Each keeps the letter it had on screen,
 * so an empty try in the middle does not shift the file names. */
export function triesToMake(tries: HookTry[]): HookTry[] {
  const kept = tries
    .slice(0, MAX_TRIES)
    .map((h, i) => ({ text: h.text.trim(), opening: h.opening, letter: hookLetter(i) }))
    .filter((h, i) => i === 0 || h.text !== "" || Boolean(h.opening));
  return kept.length >= 2 ? kept : [];
}

const KEY = "qassa.hookTries";

/** Hook words saved for a project (by Make an ad), first one first. */
export function savedTries(project: string | null): string[] {
  if (!project) return [];
  try {
    const all = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, unknown>;
    const v = all[project];
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string").slice(0, MAX_TRIES) : [];
  } catch {
    return [];
  }
}

export function saveTries(project: string | null, texts: string[]) {
  if (!project) return;
  try {
    const all = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, string[]>;
    all[project] = texts.map((x) => x.trim()).filter(Boolean).slice(0, MAX_TRIES);
    localStorage.setItem(KEY, JSON.stringify(all));
  } catch {
    /* storage unavailable */
  }
}

/** The hooks to start "Try 2 hooks" with: the video's own, then saved
 * others (from Make an ad), else one empty to fill in. */
export function startTries(own: string, saved: string[]): HookTry[] {
  const others = saved.filter((s) => s.trim() && s.trim() !== own.trim());
  const first = { text: own, opening: null };
  return others.length ? [first, ...others.slice(0, MAX_TRIES - 1).map((text) => ({ text, opening: null }))] : [first, { text: "", opening: null }];
}
