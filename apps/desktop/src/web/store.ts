// Where the browser version keeps things: the browser's own storage
// (IndexedDB) on this device. Nothing is uploaded. Projects are kept as the
// same JSON the desktop app writes; picked files are kept as they are, so
// a project opens again after the page is closed.

const DB = "qassa";
const VERSION = 1;

export interface StoredProject {
  path: string;
  name: string;
  /** Seconds since 1970, like the desktop's file times. */
  modified: number;
  json: string;
}

let opened: Promise<IDBDatabase> | null = null;

function db(): Promise<IDBDatabase> {
  opened ??= new Promise((ok, fail) => {
    const req = indexedDB.open(DB, VERSION);
    req.onupgradeneeded = () => {
      const d = req.result;
      if (!d.objectStoreNames.contains("projects")) d.createObjectStore("projects", { keyPath: "path" });
      if (!d.objectStoreNames.contains("files")) d.createObjectStore("files");
      if (!d.objectStoreNames.contains("kv")) d.createObjectStore("kv");
    };
    req.onsuccess = () => ok(req.result);
    req.onerror = () => fail(req.error);
  });
  return opened;
}

function done<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((ok, fail) => {
    req.onsuccess = () => ok(req.result);
    req.onerror = () => fail(req.error);
  });
}

async function store(name: string, mode: IDBTransactionMode = "readonly"): Promise<IDBObjectStore> {
  return (await db()).transaction(name, mode).objectStore(name);
}

export async function listProjects(): Promise<StoredProject[]> {
  const all = await done((await store("projects")).getAll() as IDBRequest<StoredProject[]>);
  return all.sort((a, b) => b.modified - a.modified);
}

export async function getProject(path: string): Promise<StoredProject | undefined> {
  return done((await store("projects")).get(path) as IDBRequest<StoredProject | undefined>);
}

export async function putProject(p: StoredProject): Promise<void> {
  await done((await store("projects", "readwrite")).put(p));
}

export async function deleteProject(path: string): Promise<void> {
  await done((await store("projects", "readwrite")).delete(path));
}

export async function putFile(path: string, file: Blob): Promise<void> {
  await done((await store("files", "readwrite")).put(file, path));
}

export async function getFile(path: string): Promise<Blob | undefined> {
  return done((await store("files")).get(path) as IDBRequest<Blob | undefined>);
}

export async function getValue<T>(key: string): Promise<T | undefined> {
  return done((await store("kv")).get(key) as IDBRequest<T | undefined>);
}

export async function setValue(key: string, value: unknown): Promise<void> {
  await done((await store("kv", "readwrite")).put(value, key));
}

/** Asks the browser not to clear Qassa's storage when space runs low. */
export function keepStorage(): void {
  navigator.storage?.persist?.().catch(() => {});
}
