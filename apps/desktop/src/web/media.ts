// Files in the browser version. A browser gives files, not paths, so each
// picked file gets a made-up path ("/browser/<id>/<name>") that the engine
// and the screens use like a real one. The browser's own video and audio
// tools decode them; the pictures and sound are handed to the engine (see
// crates/qassa-media/src/web.rs).

import { getFile, putFile } from "./store";
import type { Engine } from "./engine";

export const TICKS = 705_600_000;
/** Sound is decoded at this rate for the engine. */
export const RATE = 48_000;
/** Pictures larger than this (long side) are scaled down when handed over. */
const MOST = 1920;
/** Pictures for a check: small, because a check keeps many at once. */
const CHECK_MOST = 360;

const IMAGE = /\.(png|jpe?g|webp|bmp|gif|avif)$/i;
const AUDIO = /\.(mp3|wav|m4a|aac|ogg|oga|opus|flac|weba)$/i;

export type Kind = "video" | "audio" | "image";

interface Source {
  path: string;
  kind: Kind;
  url: string;
  width: number;
  height: number;
  duration: number;
  video?: HTMLVideoElement;
  image?: ImageBitmap;
  /** Pictures are fetched one at a time per file. */
  busy: Promise<void>;
}

const sources = new Map<string, Source>();
const files = new Map<string, Blob>();
let counter = 0;

export function kindOf(name: string, type = ""): Kind {
  if (type.startsWith("image/") || IMAGE.test(name)) return "image";
  if (type.startsWith("audio/") || AUDIO.test(name)) return "audio";
  return "video";
}

/** A made-up path for a picked file, kept with the file. */
export async function keep(file: File): Promise<string> {
  const id = `${Date.now().toString(36)}${(counter++).toString(36)}`;
  const safe = file.name.replace(/[\\/]/g, "_") || "file";
  const path = `/browser/${id}/${safe}`;
  files.set(path, file);
  await putFile(path, file).catch(() => {
    /* storage full or refused: works until the page closes */
  });
  return path;
}

/** Keeps bytes made in the page (an export, a recording) under a path. */
export async function keepBlob(path: string, blob: Blob, store = true): Promise<void> {
  files.set(path, blob);
  if (store) await putFile(path, blob).catch(() => {});
}

export async function fileFor(path: string): Promise<Blob | undefined> {
  const known = files.get(path);
  if (known) return known;
  const stored = await getFile(path).catch(() => undefined);
  if (stored) files.set(path, stored);
  return stored;
}

export function nameOf(path: string): string {
  return path.split("/").pop() ?? path;
}

function once(el: EventTarget, ok: string, fail = "error"): Promise<void> {
  return new Promise((resolve, reject) => {
    const a = () => { el.removeEventListener(ok, a); el.removeEventListener(fail, b); resolve(); };
    const b = () => { el.removeEventListener(ok, a); el.removeEventListener(fail, b); reject(new Error(`Could not read this file in the browser.`)); };
    el.addEventListener(ok, a);
    el.addEventListener(fail, b);
  });
}

/** Decodes a file's sound to stereo at RATE; null when it has none. */
async function decodeSound(blob: Blob): Promise<Float32Array | null> {
  // Very large files would fill the memory: their sound is left out.
  if (blob.size > 600 * 1024 * 1024) return null;
  try {
    const bytes = await blob.arrayBuffer();
    const ctx = new OfflineAudioContext(2, RATE, RATE);
    const buf = await ctx.decodeAudioData(bytes);
    const left = buf.getChannelData(0);
    const right = buf.numberOfChannels > 1 ? buf.getChannelData(1) : left;
    const out = new Float32Array(buf.length * 2);
    for (let i = 0; i < buf.length; i++) {
      out[i * 2] = left[i];
      out[i * 2 + 1] = right[i];
    }
    return out;
  } catch {
    return null;
  }
}

/** Opens a file for the engine: probes it, decodes its sound, and
 * registers it. Already open: nothing to do. */
export async function open(engine: Engine, path: string): Promise<boolean> {
  if (sources.has(path)) return true;
  const blob = await fileFor(path);
  if (!blob) return false;
  const kind = kindOf(path, blob.type);
  const url = URL.createObjectURL(blob);
  const src: Source = { path, kind, url, width: 0, height: 0, duration: 0, busy: Promise.resolve() };
  if (kind === "image") {
    src.image = await createImageBitmap(blob);
    src.width = src.image.width;
    src.height = src.image.height;
  } else {
    const el = document.createElement(kind === "audio" ? "audio" : "video") as HTMLVideoElement;
    el.preload = "auto";
    el.muted = true;
    el.playsInline = true;
    el.crossOrigin = "anonymous";
    el.src = url;
    await once(el, "loadedmetadata");
    src.duration = Number.isFinite(el.duration) ? el.duration : 0;
    if (kind === "video") {
      src.width = el.videoWidth;
      src.height = el.videoHeight;
      src.video = el;
      // A recording without a length in its header: ask for the end.
      if (!src.duration) {
        el.currentTime = 1e9;
        await once(el, "seeked").catch(() => {});
        src.duration = el.duration || el.currentTime || 0;
        el.currentTime = 0;
      }
    }
  }
  let hasAudio = false;
  if (kind !== "image") {
    const sound = await decodeSound(blob);
    if (sound) {
      hasAudio = true;
      if (!src.duration) src.duration = sound.length / 2 / RATE;
      engine.pushAudio(path, RATE, sound);
    }
  }
  const realKind = kind === "video" && !src.width ? "audio" : kind;
  engine.register(path, { kind: realKind, duration: src.duration, width: src.width, height: src.height, fps: 30, hasAudio });
  sources.set(path, src);
  if (realKind === "image") await grab(engine, path, 0);
  return true;
}

export function isOpen(path: string): boolean {
  return sources.has(path);
}

let canvas: OffscreenCanvas | HTMLCanvasElement | null = null;
function surface(w: number, h: number): CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D {
  if (!canvas) canvas = typeof OffscreenCanvas !== "undefined" ? new OffscreenCanvas(w, h) : document.createElement("canvas");
  if (canvas.width !== w) canvas.width = w;
  if (canvas.height !== h) canvas.height = h;
  return canvas.getContext("2d", { willReadFrequently: true }) as CanvasRenderingContext2D;
}

function fitted(w: number, h: number, most: number): [number, number] {
  const s = Math.min(1, most / Math.max(w, h, 1));
  return [Math.max(2, Math.round(w * s)), Math.max(2, Math.round(h * s))];
}

function hand(engine: Engine, path: string, ticks: number, picture: CanvasImageSource, w0: number, h0: number, most = MOST): void {
  const [w, h] = fitted(w0, h0, most);
  const ctx = surface(w, h);
  ctx.drawImage(picture, 0, 0, w, h);
  const data = ctx.getImageData(0, 0, w, h).data;
  engine.pushFrame(path, ticks, w, h, new Uint8Array(data.buffer, data.byteOffset, data.byteLength));
}

/** While playing, files play along instead of seeking for every picture. */
let playing = false;
export function setPlaying(on: boolean): void {
  playing = on;
  if (!on) for (const s of sources.values()) s.video?.pause();
}

/** Fetches the picture of `path` at `ticks` and hands it to the engine. */
export function grab(engine: Engine, path: string, ticks: number): Promise<void> {
  const src = sources.get(path);
  if (!src) return Promise.resolve();
  const job = src.busy.then(async () => {
    if (src.image) {
      hand(engine, path, 0, src.image, src.width, src.height);
      return;
    }
    const el = src.video;
    if (!el) return;
    const want = Math.min(Math.max(0, ticks / TICKS), Math.max(0, src.duration - 0.001));
    if (playing) {
      const off = el.currentTime - want;
      if (el.paused || off < -0.25 || off > 0.4) {
        el.currentTime = want;
        await once(el, "seeked").catch(() => {});
        el.play().catch(() => {});
      }
    } else if (Math.abs(el.currentTime - want) > 0.001 || el.readyState < 2) {
      el.currentTime = want;
      await once(el, "seeked").catch(() => {});
    }
    hand(engine, path, ticks, el, src.width, src.height);
  });
  src.busy = job.catch(() => {});
  return job;
}

/** A second player for the video at `path`, giving small pictures to its
 * copy in the engine. Null when it is not a video. */
export async function openPictures(engine: Engine, path: string, copy: string): Promise<{ grab(ticks: number): Promise<void>; close(): void } | null> {
  const src = sources.get(path);
  if (!src?.video) return null;
  const el = document.createElement("video");
  el.preload = "auto";
  el.muted = true;
  el.playsInline = true;
  el.src = src.url;
  await once(el, "loadeddata");
  return {
    async grab(ticks) {
      const want = Math.min(Math.max(0, ticks / TICKS), Math.max(0, src.duration - 0.001));
      if (Math.abs(el.currentTime - want) > 0.001) {
        el.currentTime = want;
        await once(el, "seeked").catch(() => {});
      }
      hand(engine, copy, ticks, el, src.width, src.height, CHECK_MOST);
    },
    close() {
      el.removeAttribute("src");
      el.load();
    },
  };
}
