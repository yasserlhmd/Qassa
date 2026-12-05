// When Qassa looks for a newer version: once a day at most, never once the
// person has said no.

export const UPDATE_KEY = "qassa.updates";
const DAY = 24 * 60 * 60 * 1000;

export type UpdatePrefs = { off?: boolean; lastCheck?: number; skip?: string };

export function readUpdatePrefs(raw: string | null): UpdatePrefs {
  try {
    const v = raw ? JSON.parse(raw) : {};
    return v && typeof v === "object" ? (v as UpdatePrefs) : {};
  } catch {
    return {};
  }
}

/** Whether to ask GitHub now. */
export function dueForCheck(p: UpdatePrefs, now: number): boolean {
  if (p.off) return false;
  return !p.lastCheck || now - p.lastCheck >= DAY || p.lastCheck > now;
}

/** Whether to show a found version (not one the person chose to skip). */
export function worthShowing(p: UpdatePrefs, version: string): boolean {
  return !p.off && p.skip !== version;
}
