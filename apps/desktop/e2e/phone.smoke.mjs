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
import { mkdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { open as openPage, playwright, serveDist, skip } from "./phoneHarness.mjs";

const shots = process.env.QASSA_SHOTS ?? mkdtempSync(join(tmpdir(), "qassa-phone-"));
mkdirSync(shots, { recursive: true });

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

const open = (mode, lang, device) => openPage(browser, base, mode, lang, device);

/** Checks every page must pass on a phone. */
async function fitsThePhone(page, name) {
  assert.equal(await page.evaluate(() => document.documentElement.classList.contains("phone")), true, "phone layout is on");
  const { scroll, width } = await page.evaluate(() => ({ scroll: document.documentElement.scrollWidth, width: window.innerWidth }));
  assert.ok(scroll <= width + 1, `${name}: nothing scrolls sideways (${scroll} > ${width})`);
  // Visible, enabled buttons are big enough to tap (links in text excepted).
  const small = await page.evaluate(() =>
    // The transition diamond on a cut is 32 px so the trim handles beside it stay reachable.
    [...document.querySelectorAll("button:not(.link):not(.join-chip):not(:disabled)")]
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
    await page.locator("#start-title").waitFor();
    assert.equal(await page.evaluate(() => document.documentElement.dir), lang === "ar" ? "rtl" : "ltr");
    await fitsThePhone(page, `home-${lang}`);
    // The message box is in sight, and its + menu is a bottom sheet.
    const height = await page.evaluate(() => window.innerHeight);
    const box = await page.getByTestId("composer").boundingBox();
    assert.ok(box.y >= 0 && box.y + box.height <= height, "the message box is on screen");
    await page.getByTestId("composer-add").click();
    await page.getByTestId("new-video").waitFor();
    await fitsThePhone(page, `home-add-${lang}`);
    await page.keyboard.press("Escape");
    // The videos wait in the side list, which closes again.
    await page.getByTestId("side-open").click();
    assert.equal(await page.locator(".project-card").count(), 2);
    await page.waitForTimeout(300);
    await fitsThePhone(page, `home-side-${lang}`);
    await page.getByTestId("side-close").click();
    assert.deepEqual(errors, []);
    await ctx.close();
  });

  test(`a video and its chat fit a phone (${lang})`, { skip }, async () => {
    for (const device of ["Pixel 7", "Pixel 7 landscape"]) {
      const { ctx, page, errors } = await open("chat", lang, device);
      await page.getByTestId("play").waitFor();
      await fitsThePhone(page, `chat-${lang}-${device.includes("land") ? "wide" : "tall"}`);
      const at = async (l) => l.evaluate((e) => e.getBoundingClientRect().toJSON());
      const { w, h } = await page.evaluate(() => ({ w: innerWidth, h: innerHeight }));
      for (const [name, l] of [["picture", page.locator(".canvas-area")], ["message box", page.getByTestId("composer")], ["Export", page.getByTestId("export")]]) {
        const b = await at(l.first());
        assert.ok(b.width > 60 && b.height > 30 && b.left >= -1 && b.right <= w + 1 && b.top >= -1 && b.bottom <= h + 1, `${device}: the ${name} is on screen (${JSON.stringify(b)})`);
      }
      assert.equal(await page.locator(".rail").isVisible(), false, "no tool buttons in the chat view");
      await page.getByTestId("chat-input").fill("/");
      await page.getByTestId("slash-menu").waitFor();
      await page.getByTestId("chat-input").fill("");
      await page.getByTestId("to-studio").click();
      await page.locator(".rail").waitFor();
      assert.deepEqual(errors, []);
      await ctx.close();
    }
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
    const jobs = await box(".rail");
    assert.ok(timeline.bottom <= jobs.top + 1 && jobs.bottom <= tools.top + 1, "the jobs sit between the timeline and their tools");
    assert.ok(actions.bottom >= height - 60 && actions.bottom <= height + 1, "clip actions at the bottom of the screen");
    // The timeline scrolls sideways inside its own box.
    const tl = await page.locator(".timeline").evaluate((e) => ({ w: e.clientWidth, s: e.scrollWidth }));
    assert.ok(tl.s > tl.w, "a long video scrolls in the timeline");
    // A panel opens as a bottom sheet.
    // The jobs are tabs above their tools; Captions is under Text.
    await page.getByTestId("job-words").click();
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
    await page.locator("#start-title").waitFor();
    await page.getByTestId("side-open").click();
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

for (const lang of ["en", "ar"]) {
  test(`a voice that cannot be downloaded says so in the chat, and the video goes on without it (${lang})`, { skip }, async () => {
    const { ctx, page, errors } = await open("home", lang, "Desktop Chrome"); // voices are for computers
    await page.getByTestId("chat-input").waitFor();
    await page.evaluate((lang) => {
      const beat = (kind, spoken) => ({ kind, start: 0, end: 3, spoken, onScreen: spoken, words: 3 });
      const scripts = [15, 30, 60].map((seconds) => ({ seconds, words: 9, beats: [beat("hook", "One"), beat("point", "Two"), beat("cta", "Three")] }));
      const answers = {
        idea_answer_for: (a) => a.brief,
        idea_points_for: () => ({ points: ["One", "Two"], byAi: false }),
        idea_plan_for: () => ({ angles: [{ id: "a", name: "A", reason: "", format: "", scripts, hooks: [], shots: [] }], scriptLanguage: lang, by: "rules" }),
        idea_check_for: () => [],
        tts_voices: () => [{ id: "v", name: "Norman", language: lang, female: false, bytes: 1, licence: "", free: true, missing: 90e6 }],
        // The first go has a voice and no internet.
        idea_read_cards: (a) => {
          if (a.video.voice) throw "https://example.org: connection failed";
          return a.video.cards.map(() => null);
        },
      };
      const was = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        window.__calls.push({ cmd, args });
        return cmd in answers ? answers[cmd](args) : was(cmd, args);
      };
    }, lang);
    await page.getByTestId("chat-input").fill(lang === "ar" ? "سوي فيديو عن 3 نصائح لنوم أفضل" : "Make a video about 3 tips for better sleep");
    await page.getByTestId("chat-send").click();
    await page.getByTestId("idea-chat-make").click();
    await page.getByTestId("script-voice").waitFor();
    await page.getByTestId("vibe-make").click();
    const said = page.getByTestId("script-voiceless");
    await said.waitFor();
    assert.match(await said.innerText(), lang === "ar" ? /الصوت/ : /voice/);
    await page.screenshot({ path: join(shots, `voiceless-${lang}.png`) });
    await page.getByTestId("script-voiceless-make").click();
    await page.waitForFunction(() => window.__calls.some((c) => c.cmd === "idea_text_video" && c.args.video.voice === null));
    assert.deepEqual(errors, []);
    await ctx.close();
  });
}
