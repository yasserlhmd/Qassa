// Finger and trackpad gestures in the built interface, with real touch input
// in Chromium (the DevTools protocol sends multi-finger touches the way a
// phone's screen does). The app's Rust side is a stand-in (phoneHarness.mjs).
//
//   pnpm build && node --test e2e/gestures.e2e.mjs
//
// Needs Playwright with its Chromium (`npm i -g playwright`); without it the
// test is skipped.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { open as openPage, playwright, serveDist, skip } from "./phoneHarness.mjs";

let server;
let base;
let browser;

before(async () => {
  if (skip) return;
  server = await serveDist();
  base = server.base;
  browser = await playwright.chromium.launch();
});

after(async () => {
  await browser?.close();
  server?.close();
});

/** The editor on a phone, with a DevTools session for touches. */
async function editor(lang = "en", device = "Pixel 7") {
  const o = await openPage(browser, base, "editor", lang, device);
  await o.page.getByTestId("play").waitFor();
  await o.page.locator('.clip[data-clip-id="c1"]').waitFor();
  const cdp = await o.ctx.newCDPSession(o.page);
  const fingers = (type, points) =>
    cdp.send("Input.dispatchTouchEvent", { type, touchPoints: points.map((p, i) => ({ x: p.x, y: p.y, id: p.id ?? i, radiusX: 4, radiusY: 4 })) });
  return { ...o, cdp, fingers };
}

const frame = (page) => page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
const box = (page, sel) => page.locator(sel).first().evaluate((e) => e.getBoundingClientRect().toJSON());
const clipWidth = async (page, id = "c1") => (await box(page, `.clip[data-clip-id="${id}"]`)).width;
const scrollLeft = (page) => page.evaluate(() => document.querySelector(".timeline").scrollLeft);
const pageScale = (page) => page.evaluate(() => window.visualViewport?.scale ?? 1);
/** The middle of the part of `sel` that shows inside the timeline. */
async function shown(page, sel) {
  const r = await box(page, sel);
  const tl = await box(page, ".timeline");
  const left = Math.max(r.left, tl.left + 44);
  const right = Math.min(r.right, tl.right);
  return { x: (left + right) / 2, y: r.top + r.height / 2 };
}
const calls = (page, cmd) => page.evaluate((c) => (window.__calls ?? []).filter((x) => x.cmd === c).map((x) => x.args), cmd);

/** Seconds of video under screen point x, from where clip c1 sits (it starts at 6 s, 6 s long). */
async function secondsAt(page, x) {
  const c = await box(page, '.clip[data-clip-id="c1"]');
  return 6 + ((x - c.left) / c.width) * 6;
}

/** Two fingers spreading (or closing) from `d0` to `d1` px apart around `mid`, in `steps` moves. */
async function pinch(t, mid, d0, d1, steps = 12, after) {
  const at = (d) => [
    { x: mid.x - d / 2, y: mid.y, id: 1 },
    { x: mid.x + d / 2, y: mid.y, id: 2 },
  ];
  await t.fingers("touchStart", at(d0));
  for (let i = 1; i <= steps; i++) {
    await t.fingers("touchMove", at(d0 + ((d1 - d0) * i) / steps));
    await frame(t.page);
    await after?.(i);
  }
  await t.fingers("touchEnd", []);
  await frame(t.page);
}

for (const lang of ["en", "ar"]) {
  test(`pinching the timeline zooms smoothly around the fingers (${lang})`, { skip }, async () => {
    const t = await editor(lang);
    const w0 = await clipWidth(t.page);
    const mid = await shown(t.page, ".lane");
    const under = await secondsAt(t.page, mid.x);
    const widths = [w0];
    await pinch(t, mid, 80, 160, 12, async () => widths.push(await clipWidth(t.page)));
    // Every step grows a little; no jumps and no going back.
    for (let i = 1; i < widths.length; i++) {
      assert.ok(widths[i] >= widths[i - 1] - 0.5, `step ${i} never shrinks (${widths})`);
      assert.ok(widths[i] / widths[i - 1] < 1.2, `step ${i} grows a little at a time (${widths})`);
    }
    const w1 = await clipWidth(t.page);
    assert.ok(Math.abs(w1 / w0 - 2) < 0.15, `twice the spread, twice the zoom (${w0} → ${w1})`);
    assert.ok(Math.abs((await secondsAt(t.page, mid.x)) - under) < 0.25, "the moment under the fingers stays under them");
    assert.equal(await pageScale(t.page), 1, "the page itself does not zoom");
    // The zoom stays after the fingers lift (the editor keeps it).
    await t.page.waitForTimeout(250);
    assert.ok(Math.abs((await clipWidth(t.page)) - w1) < 1, "the zoom stays");
    // And pinching in zooms back out.
    await pinch(t, mid, 160, 80);
    assert.ok(Math.abs((await clipWidth(t.page)) / w0 - 1) < 0.15, "pinching in zooms out again");
    assert.deepEqual(t.errors, []);
    await t.ctx.close();
  });
}

test("a trackpad pinch (Ctrl + small wheel steps) zooms smoothly about the pointer", { skip }, async () => {
  const t = await editor("en", "Desktop Chrome");
  const at = await shown(t.page, ".lane");
  await t.page.mouse.move(at.x, at.y);
  const w0 = await clipWidth(t.page);
  const under = await secondsAt(t.page, at.x);
  const widths = [w0];
  for (let i = 0; i < 25; i++) {
    await t.cdp.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: at.x, y: at.y, deltaX: 0, deltaY: -4, modifiers: 2 });
    await frame(t.page);
    widths.push(await clipWidth(t.page));
  }
  for (let i = 1; i < widths.length; i++) assert.ok(widths[i] / widths[i - 1] < 1.05, `small steps zoom a little (${widths})`);
  const w1 = await clipWidth(t.page);
  assert.ok(Math.abs(w1 / w0 - 1.2) < 0.05, `25 steps of 4 px make one wheel notch (${w0} → ${w1})`);
  assert.ok(Math.abs((await secondsAt(t.page, at.x)) - under) < 0.25, "the moment under the pointer stays under it");
  assert.equal(await t.page.evaluate(() => window.devicePixelRatio), 1, "the page itself does not zoom");
  assert.deepEqual(t.errors, []);
  await t.ctx.close();
});

test("one finger: a swipe scrolls without seeking, a tap seeks", { skip }, async () => {
  const t = await editor();
  const { y } = await shown(t.page, ".lane");
  const lane = await box(t.page, ".timeline");
  const playhead0 = await t.page.locator(".playhead").getAttribute("style");
  // Swipe left across the clips.
  const s0 = await scrollLeft(t.page);
  await t.fingers("touchStart", [{ x: lane.right - 20, y }]);
  for (let i = 1; i <= 10; i++) {
    await t.fingers("touchMove", [{ x: lane.right - 20 - i * 20, y }]);
    await frame(t.page);
  }
  await t.fingers("touchEnd", []);
  await t.page.waitForTimeout(100);
  assert.ok((await scrollLeft(t.page)) > s0 + 50, "the timeline scrolled");
  assert.equal(await t.page.locator(".playhead").getAttribute("style"), playhead0, "a swipe does not move the playhead");
  assert.equal(await t.page.locator(".clip.selected").count(), 0, "a swipe picks no clip");
  assert.deepEqual(await calls(t.page, "execute"), [], "a swipe changes nothing");
  // A tap on the ruler moves the playhead there.
  const ruler = await box(t.page, '[data-testid="ruler"]');
  await t.fingers("touchStart", [{ x: Math.max(ruler.left, 0) + 200, y: ruler.top + 10 }]);
  await t.fingers("touchEnd", []);
  await frame(t.page);
  assert.notEqual(await t.page.locator(".playhead").getAttribute("style"), playhead0, "a tap on the ruler seeks");
  assert.deepEqual(t.errors, []);
  await t.ctx.close();
});

test("a clip: tap picks it, a swipe from it scrolls, hold then slide moves it", { skip }, async () => {
  const t = await editor();
  const { x, y } = await shown(t.page, '.clip[data-clip-id="c0"]');
  // Tap.
  await t.fingers("touchStart", [{ x, y }]);
  await t.page.waitForTimeout(60);
  await t.fingers("touchEnd", []);
  await frame(t.page);
  assert.equal(await t.page.locator('.clip.selected[data-clip-id="c0"]').count(), 1, "a tap picks the clip");
  // A quick swipe that starts on a clip scrolls and leaves the clip alone.
  const s0 = await scrollLeft(t.page);
  await t.fingers("touchStart", [{ x, y }]);
  for (let i = 1; i <= 8; i++) {
    await t.fingers("touchMove", [{ x: x - i * 20, y }]);
    await frame(t.page);
  }
  await t.fingers("touchEnd", []);
  await t.page.waitForTimeout(100);
  assert.ok((await scrollLeft(t.page)) > s0 + 40, "swiping from a clip scrolls");
  assert.deepEqual(await calls(t.page, "execute"), [], "and does not move it");
  // Hold, then slide right: the clip moves.
  await t.page.evaluate(() => (document.querySelector(".timeline").scrollLeft = 0));
  await frame(t.page);
  const hx = (await shown(t.page, '.clip[data-clip-id="c0"]')).x;
  await t.fingers("touchStart", [{ x: hx, y }]);
  await t.page.waitForTimeout(500);
  assert.equal(await t.page.locator('.clip.dragging[data-clip-id="c0"]').count(), 1, "holding lifts the clip");
  const s1 = await scrollLeft(t.page);
  for (let i = 1; i <= 8; i++) {
    await t.fingers("touchMove", [{ x: hx + i * 10, y }]);
    await frame(t.page);
  }
  assert.equal(await scrollLeft(t.page), s1, "a lifted clip does not scroll the timeline");
  await t.fingers("touchEnd", []);
  await frame(t.page);
  const moves = await calls(t.page, "execute");
  assert.equal(moves.length, 1, "one change");
  assert.equal(moves[0].command.command, "move");
  assert.equal(moves[0].command.clip, "c0");
  assert.deepEqual(t.errors, []);
  await t.ctx.close();
});

test("a trim handle trims with a finger straight away", { skip }, async () => {
  const t = await editor();
  // Bring the end of the first clip on screen.
  await t.page.evaluate(() => (document.querySelector(".timeline").scrollLeft = 300));
  await frame(t.page);
  const h = await box(t.page, '.clip[data-clip-id="c0"] .handle-end');
  assert.ok(h.width >= 20, `the handle is wide enough for a finger (${h.width} px)`);
  // Above the transition diamond on the cut.
  const y = h.top + 16;
  assert.equal(await t.page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.classList.contains("handle-end"), [h.left + h.width / 2, y]), true, "nothing covers the handle");
  await t.fingers("touchStart", [{ x: h.left + h.width / 2, y }]);
  for (let i = 1; i <= 6; i++) {
    await t.fingers("touchMove", [{ x: h.left + h.width / 2 - i * 10, y }]);
    await frame(t.page);
  }
  await t.fingers("touchEnd", []);
  await frame(t.page);
  const trims = await calls(t.page, "execute");
  assert.equal(trims.length, 1);
  assert.equal(trims[0].command.command, "trim");
  assert.equal(trims[0].command.edge, "end");
  assert.deepEqual(t.errors, []);
  await t.ctx.close();
});

test("a double tap on the timeline fits the whole video", { skip }, async () => {
  const t = await editor();
  const tl = await box(t.page, ".timeline");
  // The empty lane after the last clip.
  await t.page.evaluate(() => {
    const el = document.querySelector(".timeline");
    el.scrollLeft = el.scrollWidth;
  });
  await frame(t.page);
  const spot = { x: tl.right - 20, y: (await shown(t.page, ".lane")).y };
  for (let i = 0; i < 2; i++) {
    await t.fingers("touchStart", [spot]);
    await t.fingers("touchEnd", []);
    await t.page.waitForTimeout(80);
  }
  await t.page.waitForTimeout(100);
  const first = await box(t.page, '.clip[data-clip-id="c0"]');
  const end = await box(t.page, '.clip[data-clip-id="c4"]');
  assert.ok(first.left >= tl.left && end.right <= tl.right + 1, `all five clips on screen (${first.left}..${end.right} in ${tl.left}..${tl.right})`);
  assert.deepEqual(t.errors, []);
  await t.ctx.close();
});

test("the preview: two fingers zoom the picture, one moves it, a double tap fits it again", { skip }, async () => {
  const t = await editor();
  const c = await box(t.page, ".preview-canvas");
  const mid = { x: c.left + c.width / 2, y: c.top + c.height / 2 };
  const scale = () => t.page.locator('[data-testid="preview-zoom"]').evaluate((e) => new DOMMatrix(getComputedStyle(e).transform).a);
  await pinch(t, mid, 60, 120);
  assert.ok(Math.abs((await scale()) - 2) < 0.15, `twice the spread, twice the size (${await scale()})`);
  assert.equal(await pageScale(t.page), 1, "the page itself does not zoom");
  await t.page.getByTestId("preview-fit").waitFor();
  // One finger moves the zoomed picture.
  const before = await t.page.locator('[data-testid="preview-zoom"]').evaluate((e) => new DOMMatrix(getComputedStyle(e).transform).e);
  await t.fingers("touchStart", [mid]);
  for (let i = 1; i <= 5; i++) {
    await t.fingers("touchMove", [{ x: mid.x + i * 8, y: mid.y }]);
    await frame(t.page);
  }
  await t.fingers("touchEnd", []);
  await frame(t.page);
  const moved = await t.page.locator('[data-testid="preview-zoom"]').evaluate((e) => new DOMMatrix(getComputedStyle(e).transform).e);
  assert.ok(moved > before + 20, `one finger moves the picture (${before} → ${moved})`);
  // Double tap: back to the whole picture.
  await t.page.waitForTimeout(400);
  for (let i = 0; i < 2; i++) {
    await t.fingers("touchStart", [mid]);
    await t.fingers("touchEnd", []);
    await t.page.waitForTimeout(80);
  }
  await frame(t.page);
  assert.equal(await scale(), 1, "a double tap shows the whole picture again");
  assert.equal(await t.page.getByTestId("preview-fit").count(), 0);
  assert.deepEqual(t.errors, []);
  await t.ctx.close();
});
