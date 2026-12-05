// Thumbnails and waveforms per media file, loaded once and shared by every clip.
import { useEffect, useState } from "react";
import { api, type Thumbs } from "./api";
import type { AudioSetup, Time } from "./types";

/** Height the engine renders timeline pictures at; drawn scaled. */
const THUMB_HEIGHT = 96;
const thumbs = new Map<string, Promise<Thumbs | null>>();
const waves = new Map<string, Promise<Uint8Array | null>>();

function load<T>(cache: Map<string, Promise<T | null>>, key: string, get: () => Promise<T>): Promise<T | null> {
  let p = cache.get(key);
  if (!p) {
    // A file that can't be read just shows a plain clip.
    p = get().catch(() => null);
    cache.set(key, p);
  }
  return p;
}

function usePromise<T>(make: (() => Promise<T | null>) | null, deps: unknown[]): T | null {
  const [value, setValue] = useState<T | null>(null);
  useEffect(() => {
    setValue(null);
    if (!make) return;
    let live = true;
    make().then((v) => live && setValue(v));
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
  return value;
}

export function useThumbs(path: string | undefined, duration: Time): Thumbs | null {
  return usePromise(path ? () => load(thumbs, path, () => api.mediaThumbnails(path, duration, THUMB_HEIGHT)) : null, [path]);
}

export function useWaveform(path: string | undefined, audio?: AudioSetup): Uint8Array | null {
  const key = `${path}|${audio?.track ?? 0}|${audio?.ears ?? "both"}`;
  return usePromise(path ? () => load(waves, key, () => api.mediaWaveform(path, audio)) : null, [key]);
}
