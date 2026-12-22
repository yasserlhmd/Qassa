// Each video keeps its own conversation with Qassa, on this device only
// (the browser storage of the app): one video is one chat. Closing and
// opening a video brings its chat back; renaming moves it along.
import type { Mode } from "./agents";
import { MODES } from "./agents";
import type { Turn } from "./chatTurns";

const PREFIX = "qassa.chat:";
const MODE_KEY = "qassa.chatMode";
const VIEW_KEY = "qassa.view";
/** Messages kept per video, and videos whose chats are kept. */
export const KEEP_TURNS = 40;
export const KEEP_CHATS = 60;

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem" | "key" | "length">;

function storage(): Store | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

/** A chat as it can be shown again: nothing still "running", and no Undo for
 * changes whose undo history ended when the video was closed. */
export function settled(turns: Turn[]): Turn[] {
  return turns.map((t): Turn => {
    if (t.kind === "plan") {
      const cut = !t.finished && (t.ran || !t.bp);
      const status = Object.fromEntries(Object.entries(t.status).map(([k, s]) => [k, t.ran && (s === "run" || s === "wait") ? "skip" : s])) as typeof t.status;
      return { ...t, status, finished: t.finished || cut, stopped: t.stopped || (cut && t.ran), undoable: 0, after: null, closed: true };
    }
    if (t.kind === "debug" && !t.report) return { ...t, topics: t.topics ?? [], report: { findings: [], cause: null, fix: [] } };
    return t;
  });
}

export function loadChat(path: string | null, store: Store | null = storage()): Turn[] {
  if (!path || !store) return [];
  try {
    const got = JSON.parse(store.getItem(PREFIX + path) ?? "null") as { turns?: Turn[] } | null;
    return Array.isArray(got?.turns) ? settled(got.turns) : [];
  } catch {
    return [];
  }
}

export function saveChat(path: string | null, turns: Turn[], store: Store | null = storage(), now = Date.now()): void {
  if (!path || !store) return;
  try {
    if (turns.length === 0) return store.removeItem(PREFIX + path);
    store.setItem(PREFIX + path, JSON.stringify({ at: now, turns: turns.slice(-KEEP_TURNS) }));
    trim(store);
  } catch {
    // Full: the oldest chats make room next time; editing goes on without it.
  }
}

/** Renamed: the chat follows its video. */
export function moveChat(from: string | null, to: string | null, store: Store | null = storage()): void {
  if (!from || !to || from === to || !store) return;
  try {
    const got = store.getItem(PREFIX + from);
    if (got !== null) store.setItem(PREFIX + to, got);
    store.removeItem(PREFIX + from);
  } catch {
    /* storage unavailable */
  }
}

function trim(store: Store) {
  const keys: string[] = [];
  for (let i = 0; i < store.length; i++) {
    const k = store.key(i);
    if (k?.startsWith(PREFIX)) keys.push(k);
  }
  if (keys.length <= KEEP_CHATS) return;
  const at = (k: string) => {
    try {
      return Number((JSON.parse(store.getItem(k) ?? "{}") as { at?: number }).at) || 0;
    } catch {
      return 0;
    }
  };
  keys
    .map((k) => [k, at(k)] as const)
    .sort((a, b) => a[1] - b[1])
    .slice(0, keys.length - KEEP_CHATS)
    .forEach(([k]) => store.removeItem(k));
}

function read(key: string): string | null {
  try {
    return storage()?.getItem(key) ?? null;
  } catch {
    return null;
  }
}
function write(key: string, value: string) {
  try {
    storage()?.setItem(key, value);
  } catch {
    /* storage unavailable */
  }
}

export function savedMode(): Mode {
  const m = read(MODE_KEY);
  return MODES.includes(m as Mode) ? (m as Mode) : "plan";
}
export const saveMode = (m: Mode) => write(MODE_KEY, m);

/** How a video opens: the chat beside the picture, or every tool by hand. */
export type View = "chat" | "studio";
export const savedView = (): View => (read(VIEW_KEY) === "studio" ? "studio" : "chat");
export const saveView = (v: View) => write(VIEW_KEY, v);
