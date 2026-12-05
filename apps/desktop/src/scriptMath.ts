// Script-true captions: which lines to film again, and the script kept per
// file for scripts that were pasted (teleprompter takes keep theirs beside
// the recording). Pure apart from the small storage helpers.
import type { ScriptLine } from "./api";

/** Lines skipped or read unclearly, in script order. */
export function problemLines(lines: ScriptLine[]): ScriptLine[] {
  return lines.filter((l) => l.status !== "good");
}

/** The teleprompter's words for the chosen lines (one line each), and the
 * stretches of the old take they replace, in the same order. */
export function refilm(lines: ScriptLine[], picked: number[]): { script: string; splice: { text: string; from: number; to: number }[] } {
  const chosen = lines.filter((l) => picked.includes(l.index)).sort((a, b) => a.index - b.index);
  return {
    script: chosen.map((l) => l.text).join("\n"),
    splice: chosen.map((l) => ({ text: l.text, from: l.from, to: Math.max(l.from, l.to) })),
  };
}

const KEY = "qassa.scripts";

/** A script pasted for a file before, if any. */
export function pastedScript(path: string): string {
  try {
    const all = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, string>;
    return typeof all[path] === "string" ? all[path] : "";
  } catch {
    return "";
  }
}

/** Remembers a pasted script for a file (the last 20 files). */
export function keepScript(path: string, script: string) {
  try {
    const all = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, string>;
    delete all[path];
    all[path] = script;
    const keys = Object.keys(all);
    for (const k of keys.slice(0, Math.max(0, keys.length - 20))) delete all[k];
    localStorage.setItem(KEY, JSON.stringify(all));
  } catch {
    /* storage unavailable */
  }
}
