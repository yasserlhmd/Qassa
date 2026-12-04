// The app was called Sard before. Its saved choices (language, export
// choices, tips seen) were kept under "sard." names; carry them over once so
// nobody has to choose again after the rename. Imported first in main.tsx,
// before anything reads them.
export function carryOverOldPrefs(store: Storage): void {
  try {
    for (let i = 0; i < store.length; i++) {
      const old = store.key(i);
      if (!old?.startsWith("sard.")) continue;
      const now = "qassa." + old.slice("sard.".length);
      const value = store.getItem(old);
      if (store.getItem(now) === null && value !== null) store.setItem(now, value);
    }
  } catch {
    // Storage can be blocked; the defaults are fine.
  }
}

if (typeof localStorage !== "undefined") carryOverOldPrefs(localStorage);
