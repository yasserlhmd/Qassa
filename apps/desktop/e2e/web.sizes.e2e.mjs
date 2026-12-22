// The browser version on every screen size: phones upright and sideways,
// tablets, small laptops and big screens. At each size a new video gets a
// clip and is exported, and the buttons that move things forward (Add clips,
// the "Next:" step, Export, Export video) must be fully on screen and not
// covered by anything, with nothing spilling off the side of the page.
// Needs the built web app (scripts/build-web.sh), Playwright and ffmpeg.
import { createServer } from "node:http";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, statSync } from "node:fs";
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
const dist = resolve(import.meta.dirname, "../dist-web");
const hasFfmpeg = (() => {
  try {
    execFileSync("ffmpeg", ["-version"], { stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
})();
const skip = !playwright ? "Playwright is not installed" : !existsSync(join(dist, "index.html")) ? "run scripts/build-web.sh first" : !hasFfmpeg ? "ffmpeg is needed to make the test clip" : false;

// Real devices (their own screen, touch and browser name) and plain windows.
const SIZES = [
  ["small phone", { device: "iPhone SE" }],
  ["phone", { device: "Pixel 7" }],
  ["phone sideways", { device: "Pixel 7 landscape" }],
  ["iPhone", { device: "iPhone 13" }],
  ["iPhone sideways", { device: "iPhone 13 landscape" }],
  ["folded phone", { viewport: { width: 280, height: 653 } }],
  ["tablet", { device: "iPad (gen 7)" }],
  ["tablet sideways", { device: "iPad (gen 7) landscape" }],
  ["narrow window", { viewport: { width: 600, height: 800 } }],
  ["small laptop", { viewport: { width: 1024, height: 600 } }],
  ["laptop", { viewport: { width: 1366, height: 768 } }],
  ["big screen", { viewport: { width: 2560, height: 1440 } }],
  // Arabic, right to left.
  ["phone in Arabic", { device: "Pixel 7", lang: "ar" }],
  ["phone sideways in Arabic", { device: "Pixel 7 landscape", lang: "ar" }],
  ["laptop in Arabic", { viewport: { width: 1366, height: 768 }, lang: "ar" }],
];
const WORDS = {
  en: { newVideo: "New video", youtube: "YouTube", export: "Export", exportVideo: "Export video", readyExport: "Export" },
  ar: { newVideo: "فيديو جديد", youtube: "يوتيوب", export: "تصدير", exportVideo: "صدّر الفيديو", readyExport: "صدّر" },
};

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".json": "application/json" };
let server;
let base;
let browser;
let clip;
const work = mkdtempSync(join(tmpdir(), "qassa-sizes-"));

before(async () => {
  if (skip) return;
  clip = join(work, "bars.webm");
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "2", "-c:v", "libvpx", "-b:v", "1M", "-c:a", "libopus", clip]);
  server = createServer((req, res) => {
    const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
    let file = join(dist, path === "/" ? "index.html" : path);
    if (!file.startsWith(dist) || !existsSync(file) || statSync(file).isDirectory()) file = join(dist, "404.html");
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

/** Fully on screen and the top thing where a finger lands on it. */
async function reachable(page, locator, what, size) {
  await locator.waitFor({ timeout: 15_000 });
  await locator.scrollIntoViewIfNeeded();
  const r = await locator.evaluate((el) => {
    const b = el.getBoundingClientRect();
    const inside = b.left >= -1 && b.top >= -1 && b.right <= innerWidth + 1 && b.bottom <= innerHeight + 1 && b.width > 0 && b.height > 0;
    const top = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
    return { inside, onTop: !!top && (el === top || el.contains(top)), box: [Math.round(b.left), Math.round(b.top), Math.round(b.width), Math.round(b.height)], cover: top ? `${top.tagName}.${top.className}` : "nothing" };
  });
  assert.ok(r.inside, `${size}: ${what} is cut off the screen at ${r.box}`);
  assert.ok(r.onTop, `${size}: ${what} is covered by ${r.cover}`);
}

async function noSideScroll(page, size, where) {
  const extra = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  assert.ok(extra <= 1, `${size}: the ${where} spills ${extra}px off the side`);
}

for (const [size, spec] of SIZES) {
  test(`every step can go forward on a ${size}`, { skip, timeout: 120_000 }, async () => {
    const opts = spec.device ? { ...playwright.devices[spec.device] } : { viewport: spec.viewport };
    const ctx = await browser.newContext({ ...opts, acceptDownloads: true });
    const page = await ctx.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    const w = WORDS[spec.lang ?? "en"];
    await page.addInitScript((lang) => {
      localStorage.setItem("qassa.tips.done", "1");
      if (lang) localStorage.setItem("qassa.lang", lang);
    }, spec.lang ?? null);
    await page.goto(base);
    // The preview note can be closed (and goes by itself on a phone).
    const note = page.locator(".web-preview-badge button");
    await note.waitFor();
    await note.click();

    await reachable(page, page.getByTestId("composer"), "the message box", size);
    await reachable(page, page.getByTestId("composer-add"), "the + button", size);
    await noSideScroll(page, size, "opening screen");
    await page.getByTestId("composer-add").click();
    const newVideo = page.getByTestId("new-video");
    await reachable(page, newVideo, "New video", size);
    await noSideScroll(page, size, "home screen");
    await newVideo.click();
    const youtube = page.getByText(w.youtube, { exact: true }).first();
    await reachable(page, youtube, "the YouTube format", size);
    await youtube.click();

    const add = page.locator('[data-testid="say-add-clips"]:not([disabled])');
    await reachable(page, add, "Add clips", size);
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), add.click()]);
    await chooser.setFiles(clip);
    await page.locator(".app:not([data-empty])").waitFor({ timeout: 30_000 });
    await noSideScroll(page, size, "video and its chat");
    await reachable(page, page.getByTestId("composer"), "the message box beside the video", size);
    // Every tool by hand, and back to the chat.
    const byHand = page.getByTestId("to-studio");
    await reachable(page, byHand, "Edit by hand", size);
    await byHand.click();
    await page.getByText("bars.webm").first().waitFor();
    await noSideScroll(page, size, "editor");

    const next = page.getByTestId("next-step-go");
    if (await next.count()) await reachable(page, next, "the Next: step", size);
    await reachable(page, page.getByTestId("undo"), "Undo", size);
    // The clip check is a note over the picture: its close button must be
    // reachable, and once closed the picture is in full view.
    const closeCheck = page.getByTestId("clip-check-close");
    if (await closeCheck.count()) {
      await reachable(page, closeCheck, "the clip check's close button", size);
      await closeCheck.click();
    }
    await reachable(page, page.locator(".preview-canvas").first(), "the preview", size);
    const toChat = page.getByTestId("to-chat");
    await reachable(page, toChat, "Chat", size);
    await toChat.click();
    await reachable(page, page.locator(".preview-canvas").first(), "the preview beside the chat", size);
    const exportButton = page.getByRole("button", { name: w.export, exact: true });
    await reachable(page, exportButton, "Export", size);
    await exportButton.click();
    const go = page.getByRole("button", { name: w.exportVideo });
    await reachable(page, go, "Export video", size);
    const download = page.waitForEvent("download", { timeout: 90_000 });
    await go.click();
    // "Ready to post?" may ask first: its own Export must be reachable too.
    const ready = page.getByTestId("ready-check");
    await Promise.race([ready.waitFor({ timeout: 8_000 }).catch(() => {}), download.catch(() => {})]);
    if (await ready.isVisible().catch(() => false)) {
      const again = ready.getByRole("button", { name: w.readyExport, exact: true }).last();
      await reachable(page, again, "Ready to post's Export", size);
      await again.click();
    }
    await download;
    const done = page.getByTestId("exported");
    await done.waitFor({ timeout: 30_000 });
    for (const b of await done.locator("button:visible").all()) await reachable(page, b, `"Your video is ready" button ${await b.innerText()}`, size);
    assert.deepEqual(errors, []);
    await ctx.close();
  });
}
