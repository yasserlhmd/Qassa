// Shared by the phone tests (phone.smoke.mjs, gestures.e2e.mjs): the built
// interface served from dist, and a stand-in for the app's Rust side.
import { createServer } from "node:http";
import { existsSync, readFileSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
export let playwright = null;
try {
  playwright = require("playwright");
} catch {
  playwright = null;
}
const dist = resolve(import.meta.dirname, "../dist");
// CI sets QASSA_NEED_PLAYWRIGHT so a missing Playwright fails instead of skipping.
if (!playwright && process.env.QASSA_NEED_PLAYWRIGHT) throw new Error("Playwright is needed for the phone tests (npm i -g playwright)");
export const skip = !playwright ? "Playwright is not installed" : !existsSync(join(dist, "index.html")) ? "run pnpm build first" : false;

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2", ".ttf": "font/ttf", ".json": "application/json" };

/** Serves dist; resolves to { base, close }. */
export async function serveDist() {
  const server = createServer((req, res) => {
    const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
    const file = join(dist, path === "/" ? "index.html" : path);
    if (!file.startsWith(dist) || !existsSync(file)) {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" }).end(readFileSync(file));
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  return { base: `http://127.0.0.1:${server.address().port}/`, close: () => server.close() };
}

export const S = 705_600_000;
/** A five-clip video, as the Rust side would describe it. */
export function editorSnapshot() {
  const assets = {};
  const clips = [];
  for (let i = 0; i < 5; i++) {
    assets[`a${i}`] = { id: `a${i}`, kind: "video", path: `/phone/Clip ${i + 1}.mp4`, duration: 6 * S, width: 1080, height: 1920, hasAudio: true };
    clips.push({ id: `c${i}`, asset: `a${i}`, start: i * 6 * S, sourceIn: 0, duration: 6 * S, volume: 1 });
  }
  return {
    timeline: {
      formatVersion: 1,
      settings: { width: 1080, height: 1920, fps: { num: 30, den: 1 }, sampleRate: 48000 },
      assets,
      tracks: [{ id: "t1", kind: "video", name: "Main", muted: false, hidden: false, locked: false, clips }],
      captions: { enabled: true, look: "pop", place: "bottom", size: 1, maxWords: 3 },
    },
    revision: 1, undoDepth: 0, canUndo: false, canRedo: false, undoLabel: null, redoLabel: null,
    projectPath: "/phone/Qassa/Trip.qassa", dirty: false, missingMedia: [],
  };
}

/** Stands in for the Rust side: every command answers, most with nothing. */
export function fakeTauri({ snapshot, lang, view }) {
  try {
    localStorage.setItem("qassa.lang", lang);
    localStorage.setItem("qassa.tips.done", "1");
    if (view) localStorage.setItem("qassa.view", view);
  } catch {
    /* no storage */
  }
  let n = 0;
  const answers = {
    get_project: snapshot,
    list_projects: [
      { path: "/phone/Qassa/Trip.qassa", name: "Trip", modified: Date.now(), duration: 30 * 705_600_000, format: "vertical" },
      { path: "/phone/Qassa/Recipe.qassa", name: "Recipe", modified: Date.now() - 3_600_000, duration: 12 * 705_600_000, format: "vertical" },
    ],
    autosave: snapshot,
    sync_status: null,
    update_check: null,
    has_recovery: false,
    playback_clock: null,
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
    transformCallback: () => ++n,
    unregisterCallback: () => {},
    convertFileSrc: (p) => p,
    invoke: async (cmd, args) => {
      (window.__calls ??= []).push({ cmd, args });
      if (cmd === "execute") return snapshot;
      if (cmd in answers) return answers[cmd];
      // A small grey picture: width and height, then the pixels.
      if (cmd === "render_frame") {
        const [w, h] = [270, 480];
        const b = new Uint8Array(8 + w * h * 4).fill(90);
        new DataView(b.buffer).setUint32(0, w, true);
        new DataView(b.buffer).setUint32(4, h, true);
        return b.buffer;
      }
      if (cmd.startsWith("plugin:event|")) return n;
      return null;
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
}

/** `mode`: "home", "chat" (a video with its chat) or "editor" (every tool by hand). */
export async function open(browser, base, mode, lang, device = "Pixel 7") {
  // Playwright's Chromium cannot pretend to be Safari, but an iPhone's
  // screen, touch and user agent are what the layout looks at.
  const { defaultBrowserType: _, ...phone } = playwright.devices[device];
  const ctx = await browser.newContext(phone);
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.addInitScript(fakeTauri, { snapshot: mode === "home" ? { ...editorSnapshot(), projectPath: null } : editorSnapshot(), lang, view: mode === "editor" ? "studio" : "chat" });
  await page.goto(base);
  return { ctx, page, errors };
}
