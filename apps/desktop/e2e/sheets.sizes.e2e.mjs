// The way forward is always in sight. Opens every sheet, dialog and panel
// that Home and the editor can open (and, in the guided makers, every first
// choice inside), on phones upright and sideways, a tablet and a small
// laptop, and checks that each one's main button (button.primary) is fully
// on screen and not covered, without scrolling. A greyed-out main button
// must also say what it is waiting for in the No filming maker.
//
//   pnpm build && node --test e2e/sheets.sizes.e2e.mjs
//
// Needs Playwright with its Chromium; without it the test is skipped.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { editorSnapshot, fakeTauri, playwright, serveDist, skip } from "./phoneHarness.mjs";

let server;
let browser;

before(async () => {
  if (skip) return;
  server = await serveDist();
  browser = await playwright.chromium.launch();
});

after(async () => {
  await browser?.close();
  server?.close();
});

const SIZES = [
  ["small phone", () => playwright.devices["iPhone SE"]],
  ["phone sideways", () => playwright.devices["Pixel 7 landscape"]],
  ["tablet", () => ({ viewport: { width: 1078, height: 1120 }, hasTouch: true, isMobile: true })],
  ["small laptop", () => ({ viewport: { width: 1024, height: 600 } })],
];
const SHEET = ".modal, .ad-maker, [role=dialog], .side-panel";
// The guided makers and the series editor: their first choices lead to more pages.
const DEEP = /^(make-no-filming|make-ad|make-from-idea|new-episode)$/;
const SKIP = /^(back|undo|redo|play|nf-close|home-settings)$/;

/** A fresh page on Home ("home"), a video's chat ("chat") or its tools ("editor"). */
async function fresh(ctx, mode, lang = "en") {
  const page = await ctx.newPage();
  await page.addInitScript(fakeTauri, { snapshot: mode === "home" ? { ...editorSnapshot(), projectPath: null } : editorSnapshot(), lang, view: mode === "editor" ? "studio" : "chat" });
  await page.addInitScript(() => {
    localStorage.setItem("qassa.firstEdit.done", "1");
    // Lists the stand-in knows nothing about come back empty, not missing.
    const ask = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (c, a) => {
      const r = await ask(c, a);
      return r === null && /list|brand|profiles|series|voices|fonts|looks|models|devices|moments/.test(c) ? [] : r;
    };
  });
  await page.goto(server.base);
  await page.waitForSelector("#start-title, .app");
  return page;
}

/** The test ids of the buttons in sight, in the page or in the top sheet. */
const buttonsIn = (page, sheet) =>
  page.evaluate(
    ({ sheet, SHEET }) => {
      const root = sheet ? [...document.querySelectorAll(SHEET)].filter((e) => e.getClientRects().length).pop() : document;
      if (!root) return [];
      return [...root.querySelectorAll("button[data-testid]")]
        .filter((b) => b.getClientRects().length && !b.disabled && b.getBoundingClientRect().width > 0)
        .map((b) => b.dataset.testid);
    },
    { sheet, SHEET },
  );

/** The top sheet, and whether its main button can be seen and tapped. */
const mainButton = (page) =>
  page.evaluate((SHEET) => {
    const seen = (e) => {
      const r = e.getBoundingClientRect();
      return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== "hidden";
    };
    const sheet = [...document.querySelectorAll(SHEET)].filter(seen).pop();
    if (!sheet) return null;
    const mains = [...sheet.querySelectorAll("button.primary")].filter(seen);
    const tappable = mains.filter((b) => {
      const r = b.getBoundingClientRect();
      if (r.top < 0 || r.left < 0 || r.bottom > innerHeight + 0.5 || r.right > innerWidth + 0.5) return false;
      const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      return !!hit && (hit === b || b.contains(hit));
    });
    return { sheet: sheet.getAttribute("aria-label") || sheet.dataset.testid || sheet.className, mains: mains.length, tappable: tappable.length, top: mains[0] ? Math.round(mains[0].getBoundingClientRect().top) : null };
  }, SHEET);

async function follow(page, path) {
  for (const id of path) {
    await page.click(`[data-testid="${id}"]`, { timeout: 2000 });
    await page.waitForTimeout(120);
  }
}

for (const [size, device] of SIZES) {
  test(`every sheet's main button is in sight: ${size}`, { skip, timeout: 900_000 }, async () => {
    const ctx = await browser.newContext(device());
    const hidden = [];
    let checked = 0;
    for (const mode of ["home", "chat", "editor"]) {
      // Every way in: the page's own buttons, and in the editor each job's tools.
      const page = await fresh(ctx, mode);
      const paths = (await buttonsIn(page)).filter((id) => !SKIP.test(id)).map((id) => [id]);
      if (mode === "editor") {
        for (const [job] of paths.filter(([id]) => id.startsWith("job-"))) {
          await page.click(`[data-testid="${job}"]`);
          for (const id of await buttonsIn(page)) if (!SKIP.test(id) && !id.startsWith("job-")) paths.push([job, id]);
        }
      }
      // The + menu, and Settings in the side list, open more.
      const menus = mode === "editor" ? [] : [["composer-add"], [...(await page.getByTestId("side-open").isVisible() ? ["side-open"] : []), "home-settings"]];
      await page.close();
      for (const menu of menus) {
        const p = await fresh(ctx, mode);
        const before = new Set(await buttonsIn(p));
        await follow(p, menu);
        for (const id of await buttonsIn(p)) if (!before.has(id) && !SKIP.test(id)) paths.push([...menu, id]);
        await p.close();
      }
      const seen = new Set();
      const queue = paths.filter((p) => !seen.has(p.join(">")) && seen.add(p.join(">")));
      while (queue.length) {
        const path = queue.shift();
        const p = await fresh(ctx, mode);
        try {
          await follow(p, path);
          const m = await mainButton(p);
          if (m) {
            checked++;
            if (m.mains > 0 && m.tappable === 0) hidden.push(`${path.join(" > ")} (${m.sheet}: main button at y=${m.top})`);
            if (DEEP.test(path.at(-1))) {
              for (const id of await buttonsIn(p, true)) {
                if (/close|cancel|back/.test(id)) continue;
                const k = [...path, id].join(">");
                if (!seen.has(k)) seen.add(k) && queue.push([...path, id]);
              }
            }
          }
        } catch {
          // A button that went away or opened nothing here: nothing to check.
        }
        await p.close();
      }
    }
    await ctx.close();
    assert.ok(checked > 20, `only ${checked} sheets opened: the crawl is broken`);
    assert.deepEqual(hidden, [], `main button out of sight on ${size}`);
  });
}

test("No filming: the Make button sits right under the page on a tablet and says why it waits", { skip }, async () => {
  for (const lang of ["en", "ar"]) {
    const ctx = await browser.newContext({ viewport: { width: 1078, height: 1120 }, hasTouch: true, isMobile: true });
    const page = await fresh(ctx, "home", lang);
    await follow(page, ["composer-add", "make-no-filming", "nf-have-idea"]);
    const make = page.getByTestId("nf-make");
    await make.waitFor();
    assert.equal(await make.isDisabled(), true);
    assert.equal(await page.getByTestId("nf-why").isVisible(), true, "a greyed-out Make button says what it waits for");
    await page.locator(".no-filming textarea").first().fill("A video about plants");
    assert.equal(await make.isEnabled(), true);
    assert.equal(await page.getByTestId("nf-why").count(), 0);
    const box = await make.boundingBox();
    // Close under the last thing on the page, not far down in a corner.
    const last = await page.locator(".no-filming .ad-page").last().boundingBox();
    assert.ok(box.y - (last.y + last.height) < 80, `Make is ${Math.round(box.y - (last.y + last.height))}px below the page`);
    assert.ok(box.y + box.height <= 1120, "Make is on screen");
    await ctx.close();
  }
});
