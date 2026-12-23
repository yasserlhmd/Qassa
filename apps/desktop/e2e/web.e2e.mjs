// The browser version, end to end, in a real Chromium: the built web app
// (pnpm build:web after scripts/build-web.sh) with the Rust engine in
// WebAssembly. Starts a video, adds a clip, checks the preview really
// draws it, edits it by asking in the chat, undoes, exports an MP4 with
// WebCodecs, and finds the video and its chat again after a reload. Then
// makes a whole video from one sentence. Needs Playwright and ffmpeg (to make the clip).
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

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".wasm": "application/wasm", ".json": "application/json", ".woff2": "font/woff2", ".ttf": "font/ttf" };
let server;
let base;
let browser;
let clip;
const work = mkdtempSync(join(tmpdir(), "qassa-web-"));

before(async () => {
  if (skip) return;
  // Four seconds of colour bars and a tone, in a format every browser plays.
  clip = join(work, "bars.webm");
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "4", "-c:v", "libvpx", "-b:v", "1M", "-c:a", "libopus", clip]);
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

/** How colourful the preview is: 0 for a black or empty picture. */
function colourOf(page) {
  return page.evaluate(() => {
    const c = document.querySelector(".preview-canvas");
    if (!c || !c.width) return 0;
    const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
    let lit = 0;
    for (let i = 0; i < d.length; i += 16) if (d[i] + d[i + 1] + d[i + 2] > 120) lit++;
    return lit / (d.length / 16);
  });
}

test("make, edit, export and reopen a video in the browser", { skip, timeout: 300_000 }, async () => {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, acceptDownloads: true });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  // On CI, show what the page said, so a failure there can be read.
  if (process.env.CI) page.on("console", (m) => console.log(`[page ${m.type()}] ${m.text()}`));
  await page.addInitScript(() => localStorage.setItem("qassa.tips.done", "1"));
  await page.goto(base);

  // Home, marked as a preview, with the heavy AI left to the desktop app.
  await page.getByText("What are we making?").waitFor();
  assert.ok(await page.getByText("Browser preview").isVisible());
  await page.getByRole("button", { name: "Settings" }).click();
  assert.equal(await page.getByText("Your voice", { exact: true }).count(), 0);
  assert.ok(await page.getByText("Your brand", { exact: true }).count());
  await page.keyboard.press("Escape");

  // A new wide video, and a clip from the file picker.
  await page.getByTestId("composer-add").click();
  await page.getByTestId("new-video").click();
  await page.getByText("YouTube", { exact: true }).click();
  // The button is disabled while the new video is still being set up; a
  // click on it then does nothing, so wait until it can be pressed.
  const add = page.locator('[data-testid="say-add-clips"]:not([disabled])');
  await add.waitFor();
  const [chooser] = await Promise.all([page.waitForEvent("filechooser"), add.click()]);
  await chooser.setFiles(clip);
  await page.getByText("bars.webm").first().waitFor({ timeout: 30_000 });
  await page.waitForFunction(() => document.body.innerText.includes("0:04"));

  // The engine draws the real picture (colour bars), not a black frame.
  await page.waitForTimeout(1500);
  assert.ok((await colourOf(page)) > 0.3, "the preview shows the clip");

  // Undo takes the clip away; redo puts it back.
  await page.keyboard.press("Control+z");
  await page.waitForFunction(() => !document.body.innerText.includes("bars.webm"));
  await page.keyboard.press("Control+Shift+z");
  await page.getByText("bars.webm").first().waitFor();

  // Asking in the chat: a plan first, "yes" runs it, and it is really done.
  const ask = page.getByTestId("chat-input");
  await ask.fill("Make it vertical and add calm music, then add captions");
  await ask.press("Enter");
  await page.getByTestId("plan-run").waitFor();
  assert.deepEqual(await page.getByTestId("chat-step").evaluateAll((l) => l.map((e) => e.dataset.tool).sort()), ["music", "vertical"]);
  // What the browser cannot do yet is said, not skipped in silence.
  assert.match(await page.locator(".chat-turn").last().innerText(), /desktop app/i);
  await ask.fill("yes");
  await ask.press("Enter");
  await page.getByTestId("chat-undo-all").waitFor({ timeout: 60_000 });
  assert.deepEqual(await page.getByTestId("chat-step").evaluateAll((l) => l.map((e) => e.dataset.status)), ["done", "done"]);
  await page.waitForTimeout(500);
  const shape = await page.evaluate(() => { const c = document.querySelector(".preview-canvas"); return c.height / c.width; });
  assert.ok(shape > 1.5, `the picture is tall now (${shape})`);
  if (process.env.SHOTS) await page.screenshot({ path: join(process.env.SHOTS, "web-chat.png") });
  assert.ok((await colourOf(page)) > 0.3, "and still shows the clip");

  // Export: an MP4 made by the browser's encoder, downloaded.
  const download = page.waitForEvent("download", { timeout: 240_000 });
  await page.getByRole("button", { name: "Export" }).first().click();
  await page.getByText("Export video", { exact: true }).click();
  const ready = page.getByText("Ready to post?");
  if (await ready.isVisible().catch(() => false)) await page.getByRole("button", { name: "Export", exact: true }).last().click();
  const file = join(work, "out.mp4");
  await (await download).saveAs(file);
  const bytes = readFileSync(file);
  assert.ok(bytes.length > 10_000, "the video has content");
  assert.equal(bytes.subarray(4, 8).toString("latin1"), "ftyp", "it is an MP4");
  await page.getByText("Your video is ready").waitFor();

  // Kept in the browser: after a reload the video is in "My videos".
  await page.reload();
  await page.getByText("My videos").first().waitFor();
  await page.locator(".project-card", { hasText: "My video" }).first().click();
  // ... with its conversation.
  await page.getByText("Make it vertical and add calm music, then add captions").first().waitFor();

  assert.deepEqual(errors.filter((e) => !/favicon|Failed to load resource/.test(e)), []);
  await ctx.close();
});

for (const [lang, idea, points] of [
  // Everyday subjects: Qassa has the points itself, and asks nothing.
  ["en", "Make a video about 3 tips for better sleep", null],
  ["ar", "سوي فيديو عن 3 نصائح لنوم أفضل", null],
  // A subject only the person knows: three short lines to fill in, once.
  ["en", "Make a video about 3 things I love about my grandmother's village", ["The smell of fresh bread", "Everyone knows your name", "The stars at night"]],
  ["ar", "سوي فيديو عن 3 أشياء أحبها في قرية جدتي", ["رائحة الخبز الطازج", "الكل يعرف اسمك", "النجوم في الليل"]],
]) {
  const kind = points ? "own" : "known";
  test(`one sentence becomes a video, with no clips and no key (${lang}, ${kind} subject)`, { skip, timeout: 120_000 }, async () => {
    const ctx = await browser.newContext({ ...playwright.devices["Pixel 7"] });
    const page = await ctx.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.addInitScript((l) => localStorage.setItem("qassa.lang", l), lang);
    await page.goto(base);
    await page.getByTestId("chat-input").fill(idea);
    await page.getByTestId("chat-send").click();
    await page.getByTestId("idea-chat-make").click();
    if (points) {
      await page.locator('[data-question="points"]').waitFor();
      for (const [i, line] of points.entries()) await page.getByTestId("idea-chat-point").nth(i).fill(line);
      if (process.env.SHOTS) await page.screenshot({ path: join(process.env.SHOTS, `web-points-${lang}.png`), scale: "css" });
      await page.getByTestId("idea-chat-points").click();
    }
    const script = page.getByTestId("script-card");
    await script.waitFor({ timeout: 20_000 });
    if (process.env.SHOTS) await page.screenshot({ path: join(process.env.SHOTS, `web-script-${lang}-${kind}.png`), scale: "css" });
    const lines = await page.getByTestId("script-line").evaluateAll((l) => l.map((x) => x.value));
    assert.ok(!lines.some((l) => l.includes("[")), `nothing left to fill in: ${lines.join(" | ")}`);
    assert.ok(lines.length >= 5, lines.join(" | "));
    if (points) for (const line of points) assert.ok(lines.some((l) => l.includes(line)), `"${line}" is in the script: ${lines.join(" | ")}`);
    assert.equal(await page.getByTestId("scene-tile").count(), lines.length, "each line shows its scene");
    await page.getByTestId("scene-look").nth(3).click();
    await page.getByTestId("vibe-make").click();
    await page.getByTestId("play").waitFor({ timeout: 60_000 });
    await page.waitForTimeout(1500);
    const drawn = await page.evaluate(() => { const c = document.querySelector(".preview-canvas"); return new Set(c.getContext("2d").getImageData(0, 0, c.width, c.height).data.filter((_, i) => i % 4 === 0)).size; });
    assert.ok(drawn > 10, "the first card is drawn");
    if (process.env.SHOTS) await page.screenshot({ path: join(process.env.SHOTS, `web-made-${lang}-${kind}.png`), scale: "css" });
    assert.deepEqual(errors, []);
    await ctx.close();
  });
}
