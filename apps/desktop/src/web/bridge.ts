// Qassa in the browser: stands in for Tauri's bridge, so the desktop
// screens run unchanged. Every @tauri-apps call (commands, events, the file
// dialog, the opener) goes through window.__TAURI_INTERNALS__.invoke; here
// that is answered by the browser's own code (commands.ts) and the engine
// compiled to WebAssembly (engine.ts).

type Callback = (payload: unknown) => void;
export type Handler = (args: Record<string, unknown>) => unknown | Promise<unknown>;

const callbacks = new Map<number, Callback>();
let nextId = 1;
/** Event name -> listener ids (their callbacks). */
const listeners = new Map<string, Set<number>>();
let eventId = 1;

/** Tells the screens something happened, like the desktop's app.emit(). */
export function emit(event: string, payload?: unknown): void {
  for (const id of listeners.get(event) ?? []) {
    const cb = callbacks.get(id);
    if (cb) cb({ event, id: eventId++, payload });
  }
}

/** Asked for but not offered in the browser: the screens show this. */
export class NotInBrowser extends Error {
  constructor(what: string) {
    super(`${what}: this works in the desktop app. The browser preview does not have it yet.`);
  }
}

export function install(handlers: Record<string, Handler>, onMissing: (cmd: string) => void): void {
  const w = window as unknown as Record<string, unknown>;
  w.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
    transformCallback(cb: Callback, once = false): number {
      const id = nextId++;
      callbacks.set(id, once ? (p) => { callbacks.delete(id); cb(p); } : cb);
      return id;
    },
    unregisterCallback(id: number) {
      callbacks.delete(id);
    },
    convertFileSrc: (path: string) => path,
    async invoke(cmd: string, args: Record<string, unknown> = {}) {
      if (cmd === "plugin:event|listen") {
        const name = String(args.event);
        if (!listeners.has(name)) listeners.set(name, new Set());
        listeners.get(name)!.add(Number(args.handler));
        return Number(args.handler);
      }
      if (cmd === "plugin:event|unlisten") {
        for (const set of listeners.values()) set.delete(Number(args.eventId));
        return null;
      }
      if (cmd === "plugin:event|emit" || cmd === "plugin:event|emit_to") {
        emit(String(args.event), args.payload);
        return null;
      }
      const h = handlers[cmd];
      if (!h) {
        onMissing(cmd);
        throw new NotInBrowser(cmd).message;
      }
      try {
        return await h(args ?? {});
      } catch (e) {
        // Tauri rejects with the error text.
        throw e instanceof Error ? e.message : String(e);
      }
    },
  };
  w.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener(_event: string, id: number) {
      for (const set of listeners.values()) set.delete(id);
    },
  };
}
