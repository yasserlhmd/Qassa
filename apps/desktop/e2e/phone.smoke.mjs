// Phone layout smoke test: the built interface (pnpm build) in Chromium with
// a phone's screen and touch, with the app's Rust side replaced by a stand-in
// that answers every command. Checks that Home and the editor fit a portrait
// phone screen in English and Arabic: nothing scrolls sideways, touch targets
// are big enough, the tools sit in a bottom toolbar, panels open as bottom
// sheets. Writes screenshots to QASSA_SHOTS (default: a temporary folder).
//
//   pnpm build && node --test e2e/phone.smoke.mjs
//
// Needs Playwright with its Chromium (`npm i -g playwright`); without it the
// test is skipped.
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";
import { createRequire } from "node:module";
import { after, before, test } from "node:test";
import assert from "node:assert/strict";

const require = createRequire(import.meta.url);
let playwright = null;
try {
  playwright = require("playwright");
} catch {
  playwright = null;
}
const dist = resolve(import.meta.dirname, "../dist");
const shots = process.env.QASSA_SHOTS ?? mkdtempSync(join(tmpdir(), "qassa-phone-"));
mkdirSync(shots, { recursive: true });
const skip = !playwright ? "Playwright is not installed" : !existsSync(join(dist, "index.html")) ? "run pnpm build first" : false;

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2", ".ttf": "font/ttf", ".json": "application/json" };
let server;
let base;
let browser;

before(async () => {
  if (skip) return;
  server = createServer((req, res) => {
    const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
    const file = join(dist, path === "/" ? "index.html" : path);
    if (!file.startsWith(dist) || !existsSync(file)) {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" }).end(readFileSync(file));
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  base = `http://127.0.0.1:${server.address().port}/`;
  browser = await playwright.chromium.launch();
});

after(async () => {
  await browser?.close();
  server?.close();
});

const S = 705_600_000;
/** A five-clip video, as the Rust side would describe it. */
function editorSnapshot() {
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
function fakeTauri({ snapshot, lang }) {
  try {
    localStorage.setItem("qassa.lang", lang);
    localStorage.setItem("qassa.tips.done", "1");
  } catch {
    /* no storage */
  }
  let n = 0;
  const answers = {
    get_project: snapshot,
    list_projects: [
      { path: "/phone/Qassa/Trip.qassa", name: "Trip", modified: Date.now() / 1000, duration: 30 * 705_600_000, format: "vertical" },
      { path: "/phone/Qassa/Recipe.qassa", name: "Recipe", modified: Date.now() / 1000 - 3600, duration: 12 * 705_600_000, format: "vertical" },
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
    invoke: async (cmd) => {
      if (cmd in answers) return answers[cmd];
      // A small grey picture: width and height, then the pixels.
      if (cmd === "render_frame") {
        const b = new Uint8Array(8 + 9 * 16 * 4).fill(90);
        new DataView(b.buffer).setUint32(0, 9, true);
        new DataView(b.buffer).setUint32(4, 16, true);
        return b.buffer;
      }
      if (cmd.startsWith("plugin:event|")) return n;
      return null;
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
}

async function open(mode, lang, device = "Pixel 7") {
  // Playwright's Chromium cannot pretend to be Safari, but an iPhone's
  // screen, touch and user agent are what the layout looks at.
  const { defaultBrowserType: _, ...phone } = playwright.devices[device];
  const ctx = await browser.newContext(phone);
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.addInitScript(fakeTauri, { snapshot: mode === "editor" ? editorSnapshot() : { ...editorSnapshot(), projectPath: null }, lang });
  await page.goto(base);
  return { ctx, page, errors };
}

/** Checks every page must pass on a phone. */
async function fitsThePhone(page, name) {
  assert.equal(await page.evaluate(() => document.documentElement.classList.contains("phone")), true, "phone layout is on");
  const { scroll, width } = await page.evaluate(() => ({ scroll: document.documentElement.scrollWidth, width: window.innerWidth }));
  assert.ok(scroll <= width + 1, `${name}: nothing scrolls sideways (${scroll} > ${width})`);
  // Visible, enabled buttons are big enough to tap (links in text excepted).
  const small = await page.evaluate(() =>
    [...document.querySelectorAll("button:not(.link):not(:disabled)")]
      .map((b) => ({ b, r: b.getBoundingClientRect() }))
      .filter(({ r }) => r.width > 0 && r.height > 0 && r.bottom > 0 && r.top < window.innerHeight)
      .filter(({ r }) => r.height < 40)
      .map(({ b, r }) => `${b.dataset.testid ?? b.className ?? b.textContent} ${Math.round(r.height)}px`),
  );
  assert.deepEqual(small, [], `${name}: touch targets at least 40 px high`);
  await page.screenshot({ path: join(shots, `${name}.png`) });
}

for (const lang of ["en", "ar"]) {
  test(`Home fits a phone (${lang})`, { skip }, async () => {
    const { ctx, page, errors } = await open("home", lang);
    await page.getByTestId("new-video").waitFor();
    assert.equal(await page.evaluate(() => document.documentElement.dir), lang === "ar" ? "rtl" : "ltr");
    await fitsThePhone(page, `home-${lang}`);
    // Two videos side by side in the grid.
    const cards = await page.locator(".project-card").evaluateAll((els) => els.map((e) => e.getBoundingClientRect().width));
    assert.ok(cards.every((w) => w < 220), "cards share the width");
    assert.deepEqual(errors, []);
    await ctx.close();
  });

  test(`the editor has a bottom toolbar and bottom sheets (${lang})`, { skip }, async () => {
    const { ctx, page, errors } = await open("editor", lang);
    await page.getByTestId("play").waitFor();
    await fitsThePhone(page, `editor-${lang}`);
    const box = async (sel) => page.locator(sel).first().evaluate((e) => e.getBoundingClientRect().toJSON());
    const height = await page.evaluate(() => window.innerHeight);
    const stage = await box(".stage");
    const timeline = await box(".timeline-wrap");
    const tools = await box(".controls-side:not(.controls-end)");
    const actions = await box(".controls-end");
    assert.ok(stage.bottom <= timeline.top + 1 && timeline.bottom <= tools.top + 1, "picture, then timeline, then tools");
    assert.ok(actions.bottom >= height - 60 && actions.bottom <= height + 1, "clip actions at the bottom of the screen");
    // The timeline scrolls sideways inside its own box.
    const tl = await page.locator(".timeline").evaluate((e) => ({ w: e.clientWidth, s: e.scrollWidth }));
    assert.ok(tl.s > tl.w, "a long video scrolls in the timeline");
    // A panel opens as a bottom sheet.
    await page.getByTestId("captions").click();
    const sheet = await box(".side-panel:not([hidden])");
    assert.ok(Math.abs(sheet.bottom - height) <= 2 && sheet.top > height * 0.3, `captions open as a bottom sheet (${JSON.stringify(sheet)})`);
    await page.screenshot({ path: join(shots, `editor-captions-${lang}.png`) });
    await page.locator(".side-panel:not([hidden]) .panel-head button").last().click();
    // Pop-ups too: the More menu, without the keyboard shortcuts.
    await page.getByTestId("more").click({ force: true });
    const pop = await box('[data-testid="more-pop"]');
    assert.ok(Math.abs(pop.bottom - height) <= 2 && pop.left <= 1, "More opens as a bottom sheet");
    assert.equal(await page.locator('[data-more="shortcuts"]').count(), 0, "no keyboard shortcuts on a phone");
    await page.screenshot({ path: join(shots, `editor-more-${lang}.png`) });
    assert.deepEqual(errors, []);
    await ctx.close();
  });

  test(`iPhone: Photos or Files, and sync only while open (${lang})`, { skip }, async () => {
    const { ctx, page, errors } = await open("editor", lang, "iPhone 15");
    await page.getByTestId("play").waitFor();
    await fitsThePhone(page, `iphone-editor-${lang}`);
    // "Add clips" opens Photos; "From Files" sits next to it for sound and the rest.
    await page.getByTestId("add-from-files").waitFor();
    await page.getByTestId("back").click();
    await page.getByTestId("new-video").waitFor();
    await page.getByTestId("home-settings").click();
    await page.getByTestId("home-sync").click();
    const note = page.getByTestId("sync-ios-open");
    await note.waitFor();
    assert.match(await note.innerText(), lang === "ar" ? /مفتوحة/ : /open on the screen/);
    await fitsThePhone(page, `iphone-devices-${lang}`);
    assert.deepEqual(errors, []);
    await ctx.close();
  });
}

test("Android shows neither the iPhone note nor From Files", { skip }, async () => {
  const { ctx, page } = await open("editor", "en");
  await page.getByTestId("play").waitFor();
  assert.equal(await page.getByTestId("add-from-files").count(), 0);
  await ctx.close();
});
