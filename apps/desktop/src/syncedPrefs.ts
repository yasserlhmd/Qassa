// Keeps a few UI settings the same on every paired device. They live in
// localStorage; this mirrors them into sync and back, without the
// components that own them having to know.
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { SHARED_PREFS, planPrefs } from "./syncMath";

const SEEN = "qassa.sync.seen";

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/** Shares local changes and takes other devices' ones; `onLang` hears a new language. */
async function round(onLang: (l: string) => void) {
  const shared = await api.syncPrefs();
  const local = Object.fromEntries(SHARED_PREFS.map((k) => [k, read(k)]));
  let seen: Record<string, string> = {};
  try {
    seen = JSON.parse(read(SEEN) ?? "{}");
  } catch {
    /* start fresh */
  }
  const plan = planPrefs(local, shared, seen);
  for (const [k, v] of Object.entries(plan.share)) await api.syncSetPref(k, v);
  try {
    for (const [k, v] of Object.entries(plan.take)) localStorage.setItem(k, v);
    localStorage.setItem(SEEN, JSON.stringify(plan.seen));
  } catch {
    /* storage unavailable */
  }
  if (plan.take["qassa.lang"]) onLang(plan.take["qassa.lang"]);
}

/** Starts mirroring; returns a stop function. */
export function startPrefSync(onLang: (l: string) => void): () => void {
  let busy = false;
  const go = () => {
    if (busy) return;
    busy = true;
    round(onLang)
      .catch(() => {})
      .finally(() => (busy = false));
  };
  const timer = window.setInterval(go, 15000);
  const off = listen("sync-changed", go);
  go();
  return () => {
    window.clearInterval(timer);
    off.then((f) => f());
  };
}
