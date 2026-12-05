// Pure helpers for "Your devices" (built-in sync), kept apart for tests.
import type { SyncDevice } from "./api";

/** A pairing code as typed: spaces and dashes ignored, Arabic and Persian
 * digits read as 0-9. Null unless exactly nine digits remain. Same rule as
 * the engine (crates/qassa-sync/src/pair.rs). */
export function readCode(typed: string): string | null {
  let out = "";
  for (const c of typed) {
    const n = c.codePointAt(0)!;
    if (c >= "0" && c <= "9") out += c;
    else if (n >= 0x660 && n <= 0x669) out += String(n - 0x660);
    else if (n >= 0x6f0 && n <= 0x6f9) out += String(n - 0x6f0);
    else if (c === " " || c === "-" || c === " " || c === ".") continue;
    else return null;
  }
  return out.length === 9 ? out : null;
}

/** "123456789" → "123 456 789". */
export function showCode(code: string): string {
  return code.replace(/\D/g, "").replace(/(\d{3})(?=\d)/g, "$1 ");
}

export type DeviceState = "me" | "synced" | "offline" | "never";

/** How a device in the list is doing, in words the person understands. */
export function deviceState(d: SyncDevice): DeviceState {
  if (d.me) return "me";
  if (d.online && d.lastSync) return "synced";
  return d.lastSync ? "offline" : "never";
}

/** 0 to 100, or null when nothing is downloading. */
export function percent(got: number, toGet: number): number | null {
  if (toGet <= 0) return null;
  return Math.min(100, Math.round((got / toGet) * 100));
}

/** Settings the UI keeps in localStorage that follow the person to every device. */
export const SHARED_PREFS = ["qassa.lang", "qassa.export", "qassa.prompter", "qassa.libraryWithSound", "qassa.tips.done"];

/** What to do with shared settings, given what this device last agreed on
 * (`seen`): a value changed here is shared; otherwise a value changed on
 * another device is taken. A device that never agreed on a setting before
 * (it just joined) takes the group's value instead of pushing its own
 * default. Returns the new `seen`. */
export function planPrefs(
  local: Record<string, string | null>,
  shared: Record<string, unknown>,
  seen: Record<string, string>,
): { share: Record<string, string>; take: Record<string, string>; seen: Record<string, string> } {
  const share: Record<string, string> = {};
  const take: Record<string, string> = {};
  const next = { ...seen };
  for (const k of SHARED_PREFS) {
    const here = local[k] ?? null;
    const there = typeof shared[k] === "string" ? (shared[k] as string) : null;
    const fresh = !(k in seen);
    if (here !== null && here !== (seen[k] ?? null) && !(fresh && there !== null)) {
      if (here !== there) share[k] = here;
      next[k] = here;
    } else if (there !== null && there !== here) {
      take[k] = there;
      next[k] = there;
    }
  }
  return { share, take, seen: next };
}
