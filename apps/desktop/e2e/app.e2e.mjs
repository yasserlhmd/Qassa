// End-to-end test: launches the real Qassa app through tauri-driver
// (WebKitWebDriver) and edits a project the way a person would.
//
// Needs a debug build with the UI embedded:
//   pnpm tauri build --debug --no-bundle
// plus tauri-driver and WebKitWebDriver on PATH, ffmpeg, and a display
// (CI uses xvfb-run). Run with: pnpm e2e
import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { remote } from "webdriverio";

const root = resolve(import.meta.dirname, "../../..");
const app = process.env.QASSA_APP ?? join(root, "target/debug/qassa-desktop");
const work = mkdtempSync(join(tmpdir(), "qassa-e2e-"));
const library = join(work, "library");
const TICKS = 705_600_000;

function makeClip(name, color, seconds, sound = `sine=duration=${seconds}`) {
  const path = join(work, `${name}.mp4`);
  execFileSync("ffmpeg", [
    "-y", "-loglevel", "error",
    "-f", "lavfi", "-i", `color=c=${color}:size=360x640:rate=30:duration=${seconds}`,
    "-f", "lavfi", "-i", sound,
    "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", path,
  ]);
  return path;
}

let driver;
let browser;
let talk;
let logo;
let player = null;
let matteModel = process.env.QASSA_MATTE_MODEL ?? null;

before(async () => {
  // The red clip "talks" with a silence from 0.45 s to 1.55 s, for pause removal.
  const red = makeClip("red", "red", 4, "aevalsrc=0.5*sin(2*PI*440*t)*(lt(t\\,0.45)+gte(t\\,1.55)):s=44100:d=4");
  const blue = makeClip("blue", "blue", 2);
  // A wide 75 s "talk": speech with a 1 s breath every 8 s, so it falls into sentences.
  logo = join(work, "logo.png");
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=0x12b886:size=256x256", "-frames:v", "1", logo]);
  // Background removal runs the real model on a real photo (OpenCV's football
  // sample), both fetched once; without a network that scenario is skipped.
  try {
    const cache = join(tmpdir(), "qassa-e2e-cache");
    execFileSync("mkdir", ["-p", cache]);
    if (!matteModel) {
      matteModel = join(cache, "rvm_mobilenetv3_fp32.onnx");
      execFileSync("curl", ["-sSfL", "-z", matteModel, "-o", matteModel,
        "https://github.com/PeterL1n/RobustVideoMatting/releases/download/v1.0.0/rvm_mobilenetv3_fp32.onnx"]);
    }
    const jpg = join(cache, "messi5.jpg");
    execFileSync("curl", ["-sSfL", "-z", jpg, "-o", jpg, "https://raw.githubusercontent.com/opencv/opencv/4.x/samples/data/messi5.jpg"]);
    player = join(work, "player.mp4");
    execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-loop", "1", "-i", jpg, "-t", "2", "-r", "15",
      "-vf", "scale=548:342,format=yuv420p", "-c:v", "libx264", player]);
  } catch (e) {
    console.log("# background removal will be skipped:", String(e).split("\n")[0]);
    player = null;
  }
  talk = join(work, "talk.mp4");
  execFileSync("ffmpeg", [
    "-y", "-loglevel", "error",
    "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30:duration=75",
    "-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*300*t)*lt(mod(t\\,8)\\,7):s=44100:d=75",
    "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", talk,
  ]);
  // A fresh data folder, so no recovery file from earlier runs shows up.
  const env = {
    ...process.env,
    XDG_DATA_HOME: join(work, "data"),
    XDG_CONFIG_HOME: join(work, "config"),
    XDG_CACHE_HOME: join(work, "cache"),
    QASSA_PROJECTS_DIR: library,
    // Captions use the stand-in transcriber: the cloud can't fetch the model.
    QASSA_FAKE_SPEECH: "1",
    // The AI director answers with its simple rules: no 2.5 GB model here.
    QASSA_FAKE_THINK: "1",
    // Voice-overs record a hum: there is no microphone here.
    QASSA_FAKE_MIC: "1",
    // Read aloud makes a tone: Piper's voices can't be fetched here.
    QASSA_FAKE_TTS: "1",
    // Make an ad reads photos with a stand-in: no vision model here.
    QASSA_FAKE_SEE: "1",
    // Copies of a voice are a hum, made with no model download.
    QASSA_FAKE_CLONE: "1",
    // The Presenter pack sets up with nothing downloaded; moved lips are a drawn mouth.
    QASSA_FAKE_PRESENTER: "1",
    // Free stock answers with drawn pictures: the tests run with no network.
    QASSA_FAKE_STOCK: "1",
    // The AI pack sets up with nothing downloaded; pictures, clips and music are drawn stand-ins (depth motion runs for real on a stand-in depth map).
    QASSA_FAKE_MAKE: "1",
    ...(matteModel ? { QASSA_MATTE_MODEL: matteModel } : {}),
  };
  driver = spawn("tauri-driver", [], { env, stdio: ["ignore", "ignore", "inherit"] });
  await new Promise((r) => setTimeout(r, 1500));
  browser = await remote({
    hostname: "127.0.0.1",
    port: 4444,
    logLevel: "error",
    capabilities: {
      browserName: "wry",
      // WebKitWebDriver speaks classic WebDriver only, not BiDi.
      "wdio:enforceWebDriverClassic": true,
      "tauri:options": { application: app, args: [red, blue] },
    },
  });
});

after(async () => {
  await browser?.deleteSession().catch(() => {});
  driver?.kill();
});

const clips = () => browser.$$(".clip");
// Set SHOTS=<folder> to save screenshots of the main screens.
const shot = async (name) => process.env.SHOTS && browser.saveScreenshot(join(process.env.SHOTS, `${name}.png`));
// WebKitWebDriver's getText can come back empty for some styled elements; read innerText.
const text = (sel) => browser.execute((sel) => document.querySelector(sel)?.innerText ?? null, sel);
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then(done, (e) => done({ error: String(e) })),
    cmd,
    args,
  );
const project = () => invoke("get_project", {});
// Test switches (debug builds only) set while the app runs; no value clears one.
const testSwitch = async (name, value) => {
  const r = await invoke("test_switch", { name, value: value ?? null });
  assert.ok(!r?.error, r?.error);
};
// Advanced controls wait behind "More options" (docs/UX.md rule 12); open one
// the way a person would. It stays open from then on.
async function more(id) {
  const box = await browser.$(`[data-testid="more-${id}"]`);
  await box.waitForExist({ timeoutMsg: `no More options for ${id}` });
  if (!(await box.getProperty("open"))) await box.$("summary").click();
  await browser.waitUntil(async () => box.getProperty("open"), { timeoutMsg: `More options for ${id} did not open` });
  // The pop-over fits itself to the window as it grows (popFit.ts): a click
  // aimed before it settles lands beside the button.
  const place = () => browser.execute((s) => JSON.stringify(document.querySelector(s)?.getBoundingClientRect() ?? null), `[data-testid="more-${id}"]`);
  let last = await place();
  await browser.waitUntil(async () => {
    const now = await place();
    const still = now === last;
    last = now;
    return still;
  }, { interval: 100, timeoutMsg: `More options for ${id} never settled` });
}
// Project tools live under their job on the rail (docs/UX.md, "Where things
// live"); pick the job first when another one is showing, as a person would.
async function tool(id) {
  const sel = `[data-testid="${id}"], [data-more="${id}"]`;
  let el = await browser.$(sel);
  if (!(await el.isDisplayed().catch(() => false))) {
    const job = await browser.$(`.rail-item[data-tools~="${id}"]`);
    if (await job.isExisting()) {
      await job.click();
      el = await browser.$(sel);
      await el.waitForDisplayed({ timeout: 5000, timeoutMsg: `${id} did not show under its job` });
    }
  }
  await el.click();
}
// Home's settings live in one menu.
async function home(id) {
  await browser.$('[data-testid="home-settings"]').click();
  await browser.$(`[data-testid="${id}"]`).click();
}
// Ways to start sit in the message box's + menu on the opening screen.
async function start(id) {
  await browser.$('.home [data-testid="composer-add"]').click();
  await browser.$(`[data-testid="${id}"]`).click();
}
/** Types a message and sends it. */
async function say(words) {
  await browser.$('[data-testid="chat-input"]').setValue(words);
  await browser.keys("Enter");
}
const durations = async () =>
  (await project()).timeline.tracks[0].clips.map((c) => Math.round((c.duration / TICKS) * 10) / 10);

test("a video opens as a chat beside the picture; Edit by hand shows every tool", async () => {
  await browser.$('[data-testid="chat-panel"]').waitForDisplayed({ timeout: 15000, timeoutMsg: "no chat beside the video" });
  await browser.waitUntil(async () => (await clips()).length === 2, { timeout: 15000 });
  assert.ok(await browser.$(".preview-canvas").isDisplayed(), "the video sits beside the chat");
  assert.equal(await browser.$('[data-testid="rail"]').isDisplayed(), false, "no tool buttons in the way");
  assert.match(await text('[data-testid="chat-intro"]'), /2 clips/);
  await shot("vibe-chat-open");
  await browser.$('[data-testid="to-studio"]').click();
  await browser.$('[data-testid="rail"]').waitForDisplayed({ timeoutMsg: "no tools after Edit by hand" });
});

test("opening files starts a saved project with them on the timeline", async () => {
  await browser.waitUntil(async () => (await clips()).length === 2, { timeout: 15000 });
  // The project lives in the library under the first file's name, saved already.
  assert.ok(readdirSync(library).includes("red.qassa"));
  assert.equal(await text(".project-title"), "red");
  assert.deepEqual(await durations(), [4, 2]);
  // The preview canvas shows red at the start.
  await browser.waitUntil(
    async () => {
      const px = await browser.execute(() => {
        const c = document.querySelector(".preview-canvas");
        return Array.from(c.getContext("2d").getImageData(c.width / 2, c.height / 2, 1, 1).data);
      });
      return px[0] > 200 && px[2] < 60;
    },
    { timeout: 10000, timeoutMsg: "preview never showed the red clip" },
  );
  // Clips show pictures from the video and the shape of its sound.
  await browser.waitUntil(
    async () => {
      const px = await browser.execute(() => {
        const c = document.querySelector(".clip .clip-picture");
        if (!c || !c.width) return null;
        const g = c.getContext("2d");
        return {
          top: Array.from(g.getImageData(c.width / 2, 4, 1, 1).data),
          wave: Array.from(g.getImageData(0, c.height - 2, c.width, 1).data),
        };
      });
      if (!px) return false;
      // The red picture has no green, so green pixels on the bottom row are wave bars.
      const whiteBars = px.wave.filter((v, i) => i % 4 === 1 && v > 100).length;
      return px.top[0] > 200 && px.top[2] < 60 && whiteBars > 10;
    },
    { timeout: 10000, timeoutMsg: "timeline clip never showed its thumbnails and waveform" },
  );
  await shot("editor-first-tip");
});

// v1.7: the clip check looks at clips as they come in.
test("the clip check flags the dark clip, brightens it in one click, and undoes", async () => {
  // The blue test clip is dark (little light anywhere); the red one is fine.
  const card = () => browser.$('[data-testid="clip-check"]');
  await (await card()).waitForExist({ timeout: 30000, timeoutMsg: "no clip check card after import" });
  const dark = () => browser.$('[data-testid="clip-issue"][data-code="dark"]');
  await (await dark()).waitForExist({ timeout: 30000, timeoutMsg: "the dark clip was not flagged" });
  assert.equal((await browser.$$(".clip-check-clip")).length, 1, "only the blue clip has something to fix");
  assert.ok((await text('[data-testid="clip-check"]')).includes("blue.mp4"));
  await shot("clip-check");
  const blueLook = async () => (await project()).timeline.tracks[0].clips[1].look ?? null;
  assert.equal(await blueLook(), null);
  await (await dark()).$('[data-testid="clip-fix"]').click();
  await browser.waitUntil(async () => (await blueLook()) !== null, { timeout: 10000, timeoutMsg: "brighten did not change the look" });
  assert.ok((await blueLook()).light > 0, "brighter");
  await (await dark()).$(".clip-fixed").waitForExist();
  // One undo takes it back.
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => (await blueLook()) === null, { timeoutMsg: "undo did not take the look off" });
  await browser.$('[data-testid="clip-check-close"]').click();
  assert.equal(await (await card()).isExisting(), false);
});

test("first-use tips teach the layout, then a first edit is one click away", async () => {
  const tip = () => browser.$('[data-testid="tip"]');
  await (await tip()).waitForExist();
  // Watch, pick a job, change a clip, or let Qassa do it.
  for (const target of ["play", "rail", "clip-tools", "for-me"]) {
    assert.ok(await browser.$(`[data-tip="${target}"].tip-target`).isExisting(), `the tip points at ${target}`);
    await (await tip()).$("button.primary").click();
  }
  assert.equal(await (await tip()).isExisting(), false);
  // A beginner's first video: one click asks Qassa for a whole first edit, as a plan.
  const offer = await browser.$('[data-testid="first-edit"]');
  if (await offer.isExisting()) {
    await shot("first-edit-offer");
    const before = (await project()).revision;
    await browser.$('[data-testid="first-edit-go"]').click();
    await browser.$('[data-testid="chat-step"]').waitForExist({ timeout: 15000, timeoutMsg: "no first-edit plan" });
    await shot("first-edit-plan");
    assert.equal((await project()).revision, before, "the plan changes nothing until Do it");
    assert.equal(await browser.$('[data-testid="first-edit"]').isExisting(), false, "offered once");
    await browser.$('[data-testid="ask-qassa"]').click();
  }
});

test("every tool has one place: jobs on the rail, clip tools beside Play", async () => {
  // One place for everything: the rail picks a job, the bar shows only that
  // job's tools, and the clip tools always sit on the other side of Play.
  const jobs = await browser.$$(".rail-item[data-tools]");
  assert.equal(jobs.length, 6, "six jobs on the rail");
  for (const id of ["layout", "crop", "motion", "speed", "volume", "cut", "delete"])
    assert.ok(await browser.$(`[data-testid="${id}"]`).isDisplayed(), `${id} (a clip tool) always shows`);
  const shown = {
    "job-media": ["library", "add-scenes"],
    "job-edit": ["text", "shorts", "make-vertical"],
    "job-words": ["captions", "titles"],
    "job-audio": ["music", "tool-voice"],
    "job-look": ["look", "background", "style", "effects"],
    "job-publish": ["finish-check", "tool-cover", "tool-postKit"],
  };
  for (const [job, ids] of Object.entries(shown)) {
    await browser.$(`[data-testid="${job}"]`).click();
    assert.equal(await browser.$(`[data-testid="${job}"]`).getAttribute("aria-pressed"), "true");
    for (const id of ids) assert.ok(await browser.$(`[data-testid="${id}"]`).isDisplayed(), `${id} shows under ${job}`);
    for (const [other, theirs] of Object.entries(shown))
      if (other !== job) for (const id of theirs) assert.equal(await browser.$(`[data-testid="${id}"]`).isDisplayed(), false, `${id} waits under ${other}`);
    await shot(`tools-${job}`);
  }
  // Opening a panel from elsewhere (here: its key-less path, the Next step or
  // Ask Qassa) shows its job: captions belong to Text.
  await browser.$('[data-testid="job-edit"]').click();
  await tool("captions");
  assert.equal(await browser.$('[data-testid="job-words"]').getAttribute("aria-pressed"), "true");
  await tool("captions");
  // "Do it for me" hands the job to Ask Qassa as a plan that changes nothing yet.
  const before = (await project()).revision;
  await browser.$('[data-testid="do-for-me"]').click();
  await browser.$('[data-testid="chat-step"]').waitForExist({ timeout: 15000, timeoutMsg: "no plan from Do it for me" });
  await shot("do-for-me-plan");
  assert.equal((await project()).revision, before, "a plan changes nothing until Do it");
  await browser.$('[data-testid="ask-qassa"]').click();
  await browser.$('[data-testid="job-edit"]').click();
});

test("cut, delete, undo and redo with the keyboard", async () => {
  await browser.$(".preview").click();
  await browser.keys(["Shift", "ArrowRight"]); // playhead to 1 s
  await browser.keys(["Shift", "ArrowRight"]); // 2 s
  await browser.keys("s");
  await browser.waitUntil(async () => (await clips()).length === 3);
  assert.deepEqual(await durations(), [2, 2, 2]);

  // Select the middle clip and delete it; the blue clip closes the gap.
  await (await clips())[1].click();
  await browser.keys("Delete");
  await browser.waitUntil(async () => (await clips()).length === 2);
  const after = (await project()).timeline.tracks[0].clips;
  assert.equal(after[1].start / TICKS, 2, "ripple delete should close the gap");

  // Undo names what it undoes, in plain words.
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo delete");
  await browser.keys(["Control", "z"]);
  await browser.waitUntil(async () => (await clips()).length === 3);
  await browser.keys(["Control", "Shift", "z"]);
  await browser.waitUntil(async () => (await clips()).length === 2);
});

test("volume turns a clip down as one undo step", async () => {
  await (await clips())[0].click();
  await browser.$('[data-testid="volume"]').click();
  const slider = await browser.$('[data-testid="volume-slider"]');
  await slider.click();
  await browser.keys("End"); // 200 %
  for (let i = 0; i < 30; i++) await browser.keys("ArrowLeft"); // down to 50 %
  await shot("volume");
  await browser.keys("Escape");
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].volume !== 1);
  const vols = (await project()).timeline.tracks[0].clips.map((c) => c.volume);
  assert.deepEqual(vols, [0.5, 1]);
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo volume");
  await browser.keys(["Control", "z"]);
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].volume === 1);
  await browser.keys(["Control", "Shift", "z"]);
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].volume === 0.5);
});

test("sound on one side plays in both ears, and undoes", async () => {
  await (await clips())[0].click();
  await browser.$('[data-testid="volume"]').click();
  const asset = async () => {
    const p = await project();
    return p.timeline.assets[p.timeline.tracks[0].clips[0].asset];
  };
  assert.equal((await asset()).audio?.ears ?? "both", "both");
  await more("volume");
  await browser.$('[data-ears="left"]').click();
  await browser.waitUntil(async () => (await asset()).audio?.ears === "left");
  await browser.$('[data-testid="ears-note"]').waitForDisplayed();
  await shot("ears");
  await browser.keys("Escape");
  await browser.keys(["Control", "z"]);
  await browser.waitUntil(async () => ((await asset()).audio?.ears ?? "both") === "both");
});

test("captions are made, shown, fixed and restyled", async () => {
  await tool("captions");
  await browser.$("button=English").click();
  await shot("captions-start");
  await browser.$('[data-testid="add-captions"]').click();
  const lines = () => browser.$$('[data-testid="caption-lines"] li');
  await browser.waitUntil(async () => (await lines()).length > 0, { timeout: 20000, timeoutMsg: "no caption lines" });
  const tl = (await project()).timeline;
  assert.equal(Object.keys(tl.transcripts).length, 2, "both clips were listened to");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo captions");

  // Clicking a line jumps there and the preview shows caption text low down.
  await (await lines())[0].$("button").click();
  const whiteLow = () =>
    browser.execute(() => {
      const c = document.querySelector(".preview-canvas");
      const g = c.getContext("2d");
      const d = g.getImageData(0, Math.floor(c.height * 0.55), c.width, Math.floor(c.height * 0.3)).data;
      let n = 0;
      // White words, or the yellow spoken word: both are bright in red and green.
      for (let i = 0; i < d.length; i += 4) if (d[i] > 200 && d[i + 1] > 200) n++;
      return n;
    });
  await browser.waitUntil(async () => (await whiteLow()) > 50, { timeout: 10000, timeoutMsg: "no caption on the preview" });
  await shot("captions-panel");

  // Fix the words of the first line.
  const input = await (await lines())[0].$("input");
  await input.click();
  await browser.keys(["Control", "a"]);
  await browser.keys("Hi there friend"); // WebKitWebDriver drops doubled letters
  await browser.keys("Enter");
  await browser.waitUntil(async () => {
    const t = (await project()).timeline;
    const words = Object.values(t.transcripts).flatMap((tr) => tr.words.map((w) => w.text));
    return words.includes("Hi") && words.includes("friend");
  });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo caption edit");

  // Another look, then undo it.
  await browser.$('[data-look="boxed"]').click();
  await browser.waitUntil(async () => (await project()).timeline.captions.look === "boxed");
  await browser.keys(["Control", "z"]);
  await browser.waitUntil(async () => (await project()).timeline.captions.look === "pop");
  // The font picker: Cairo comes with the app and is picked; others download when picked (not here: no network).
  await more("captions");
  const cairo = await browser.$('[data-testid="font-picker"] [data-font="cairo"]');
  await cairo.waitForExist({ timeoutMsg: "no font picker" });
  assert.equal(await cairo.getAttribute("data-state"), "builtIn");
  assert.equal(await cairo.getAttribute("aria-pressed"), "true");
  assert.ok((await browser.$$('[data-testid="font-picker"] [data-font]')).length >= 10, "the Arabic fonts are listed");
  assert.ok(!(await project()).timeline.captions.font, "no font set means Cairo");
  // Animated: word by word, numbers in colour, an emoji. One undo step each.
  await browser.$('[data-animation="words"]').click();
  await browser.waitUntil(async () => (await project()).timeline.captions.animation === "words", { timeoutMsg: "not word by word" });
  await browser.$('[data-testid="caption-keywords"]').click();
  await browser.$('[data-testid="caption-emoji"]').click();
  await browser.waitUntil(async () => {
    const c = (await project()).timeline.captions;
    return c.keywords === true && c.emoji === true;
  }, { timeoutMsg: "key words and emoji not on" });
  await browser.pause(300);
  await shot("captions-animated");
  for (let i = 0; i < 3; i++) {
    await browser.$('[data-testid="undo"]').click();
    await browser.pause(150);
  }
  await browser.waitUntil(async () => !(await project()).timeline.captions.animation || (await project()).timeline.captions.animation === "none", { timeoutMsg: "animation not undone" });
  // The captions as a subtitle file, saved in Exports.
  await browser.$('[data-testid="save-srt"]').click();
  await browser.$('[data-testid="caption-file-saved"]').waitForExist({ timeoutMsg: "no captions file" });
  const srt = readdirSync(join(library, "Exports")).find((f) => f.endsWith(".srt"));
  assert.ok(srt, "an .srt in Exports");
  assert.match(readFileSync(join(library, "Exports", srt), "utf8"), /^1\n00:00:0\d,\d{3} --> 00:00:0\d,\d{3}\n\S/);
  // Translate into Arabic (the test build marks each line instead of running the model).
  assert.equal(await browser.$('[data-testid="translate-to"]').getValue(), "ar");
  await browser.$('[data-testid="translate-captions"]').click();
  await browser.waitUntil(async () => {
    const t = (await project()).timeline;
    return t.captions.translated === true && Object.values(t.translations ?? {}).some((tr) => tr.language === "ar" && tr.words[0]?.text === "[ar]");
  }, { timeout: 15000, timeoutMsg: "captions not translated" });
  await browser.$('[data-testid="translate-done"]').waitForExist({ timeoutMsg: "no done note" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo translation");
  await shot("captions-translated");
  // Back to what was said, then the translation again: one undo step each.
  await browser.$('[data-caption-text="spoken"]').click();
  await browser.waitUntil(async () => (await project()).timeline.captions.translated === false, { timeoutMsg: "not back to spoken" });
  await browser.$('[data-caption-text="translated"]').click();
  await browser.waitUntil(async () => (await project()).timeline.captions.translated === true, { timeoutMsg: "translation not shown again" });
  for (let i = 0; i < 3; i++) {
    await browser.$('[data-testid="undo"]').click();
    await browser.pause(150);
  }
  await browser.waitUntil(async () => Object.keys((await project()).timeline.translations ?? {}).length === 0, { timeoutMsg: "translation not undone" });
  // A subtitles file replaces the captions, as one undo step.
  const subs = join(library, "made elsewhere.srt");
  writeFileSync(subs, "1\r\n00:00:00,200 --> 00:00:01,500\r\n<i>Imported</i> words\r\n\r\n");
  await browser.execute((p) => { window.__qassaPickFile = () => p; }, subs);
  await browser.$('[data-testid="import-subs"]').click();
  await browser.waitUntil(async () => Object.values((await project()).timeline.transcripts).some((tr) => tr.words.map((w) => w.text).join(" ") === "Imported words"), { timeoutMsg: "subtitles not imported" });
  await browser.execute(() => { delete window.__qassaPickFile; });
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => !Object.values((await project()).timeline.transcripts).some((tr) => tr.words[0]?.text === "Imported"), { timeoutMsg: "import not undone" });
  await tool("captions");
  // The post kit (P): words to paste under the video, by rules, then by the AI.
  await browser.keys("p");
  await browser.$('[data-testid="postkit-title"]').waitForExist({ timeoutMsg: "no post kit" });
  assert.match(await browser.$('[data-testid="postkit-title"]').getValue(), /\S/);
  assert.match(await browser.$('[data-testid="postkit-description"]').getValue(), /\S/);
  assert.ok((await browser.$$('[data-testid="postkit-chapters"]')).length + (await browser.$$('[data-testid="postkit-no-chapters"]')).length === 1);
  await browser.$('[data-testid="postkit-ai"]').click();
  await browser.waitUntil(async () => (await browser.$('[data-testid="postkit-title"]').getValue()).startsWith("[ai] "), { timeout: 8000, timeoutMsg: "the AI kit never came" });
  await shot("post-kit");
  await browser.$('[data-testid="postkit-modal"] .modal-row .ghost').click();
  await browser.$('[data-testid="postkit-modal"]').waitForExist({ reverse: true, timeout: 3000, timeoutMsg: "post kit stayed open" });
  // Search what was said, from the start screen: the place opens in the video.
  await browser.$('[data-testid="back"]').click();
  const search = await browser.$('[data-testid="library-search"]');
  await search.waitForClickable({ timeout: 10000, timeoutMsg: "no library search" });
  await browser.$('[data-testid="library-search"]').click();
  await browser.keys("frend");
  await browser.$('[data-testid="search-results"]').waitForExist({ timeoutMsg: "no search results" });
  assert.equal((await browser.$$('[data-testid="search-hit"]')).length, 0, "a word not said is not found");
  await browser.keys(["Control", "a"]);
  await browser.keys("friend");
  await browser.waitUntil(async () => (await browser.$$('[data-testid="search-hit"]')).length > 0, { timeoutMsg: "the said word is not found" });
  assert.equal(await browser.$('[data-testid="search-hit"] mark').getText(), "friend");
  const when = await browser.$('[data-testid="search-hit"] .search-time').getText();
  await shot("library-search");
  await browser.$('[data-testid="search-hit"]').click();
  await browser.$('[data-testid="clock"]').waitForExist({ timeoutMsg: "the video did not open" });
  assert.ok((await browser.$('[data-testid="clock"]').getText()).startsWith(`${when} /`));
});

test("text editing cuts words, pauses and fillers", async () => {
  const total = async () =>
    (await project()).timeline.tracks[0].clips.reduce((sum, c) => sum + c.duration, 0) / TICKS;
  const near = (want) => async () => Math.abs((await total()) - want) < 0.02;
  const undoText = () => browser.$('[data-testid="undo"]').getText();
  assert.ok(await near(4)());

  await tool("text");
  const words = () => browser.$$('[data-testid="text-doc"] .tw');
  await browser.waitUntil(async () => (await words()).length === 8, { timeoutMsg: "words never showed" });
  // The fake listener says "um" every fourth word: one is on the timeline.
  assert.equal((await browser.$$('[data-testid="text-doc"] .tw.filler')).length, 1);
  await browser.waitUntil(async () => (await browser.$('[data-testid="remove-fillers"]').getText()).includes("1 found"));
  // No line is said twice here, so bad takes finds nothing and says so.
  assert.ok((await browser.$('[data-testid="remove-takes"]').getText()).startsWith("Remove bad takes"));
  assert.equal((await invoke("cleanup_summary")).takes.count, 0);
  await shot("text-panel");

  // See it before you cut: focusing the button marks the filler on the timeline.
  await browser.execute(() => document.querySelector('[data-testid="remove-fillers"]').focus());
  await browser.waitUntil(async () => (await browser.$$(".cut-mark")).length === 1, { timeoutMsg: "no cut marks" });
  await shot("cut-marks");
  await browser.execute(() => document.querySelector('[data-testid="remove-fillers"]').blur());
  await browser.waitUntil(async () => (await browser.$$(".cut-mark")).length === 0);

  // The cut comes with a receipt in plain words, and its Undo works.
  await browser.$('[data-testid="remove-fillers"]').click();
  await browser.waitUntil(near(3.5), { timeoutMsg: "filler was not cut" });
  await browser.waitUntil(async () => (await browser.$('[data-testid="receipt"]').getText()).includes("Removed 1 filler word."));
  await shot("receipt");
  await browser.$('[data-testid="receipt-undo"]').click();
  await browser.waitUntil(near(4), { timeoutMsg: "receipt undo did nothing" });
  await browser.$('[data-testid="remove-fillers"]').click();
  await browser.waitUntil(near(3.5), { timeoutMsg: "filler was not cut" });
  assert.equal(await undoText(), "Undo remove fillers");
  await browser.waitUntil(async () => (await words()).length === 7);

  // The next step suggests the pauses; one click there shrinks the silence in
  // the red clip to two short breaths.
  const chip = () => browser.$('[data-testid="next-step"]');
  await browser.waitUntil(async () => (await (await chip()).getAttribute("data-step")) === "pauses", { timeoutMsg: "no pauses suggestion" });
  assert.ok((await (await chip()).getText()).includes("(0.8 s)"), "the suggestion says how much shorter");
  await shot("next-step");
  await browser.$('[data-testid="next-step-go"]').click();
  await browser.waitUntil(near(2.7), { timeoutMsg: "pause was not cut" });
  await browser.waitUntil(async () => (await (await chip()).getAttribute("data-step")) !== "pauses");
  assert.equal(await undoText(), "Undo remove pauses");

  // Select the first three words (click, shift-click) and delete them.
  const press = (i, shiftKey) =>
    browser.execute(
      (i, shiftKey) =>
        document
          .querySelectorAll('[data-testid="text-doc"] .tw')
          [i].dispatchEvent(new MouseEvent("mousedown", { bubbles: true, shiftKey })),
      i,
      shiftKey,
    );
  await press(0, false);
  await press(2, true);
  await browser.waitUntil(async () => (await browser.$$('[data-testid="text-doc"] .tw.sel')).length === 3);
  await shot("text-selected");
  await browser.keys("Delete");
  await browser.waitUntil(near(2.0), { timeoutMsg: "words were not cut" });
  assert.equal(await undoText(), "Undo cut words");
  assert.equal((await project()).timeline.tracks[0].clips.length >= 2, true, "Delete cut words, not the clip");
  await browser.waitUntil(async () => (await words()).length === 4);

  for (let i = 0; i < 3; i++) await browser.keys(["Control", "z"]);
  await browser.waitUntil(near(4), { timeoutMsg: "undo did not bring everything back" });
  await tool("text");
});

test("vertical and voice clean-up are one click and one undo each", async () => {
  const undoText = () => browser.$('[data-testid="undo"]').getText();
  await tool("make-vertical");
  await browser.waitUntil(async () => (await undoText()) === "Undo vertical", { timeout: 20000, timeoutMsg: "vertical never finished" });
  const tl = (await project()).timeline;
  assert.deepEqual([tl.settings.width, tl.settings.height], [1080, 1920]);
  assert.ok(tl.tracks[0].clips.every((c) => c.framing), "every clip fills the frame");
  await browser.keys(["Control", "z"]);
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips.every((c) => !c.framing));

  // Clean up the first clip's voice: the cleaned copy is made in the background.
  await (await clips())[0].click();
  await browser.$('[data-testid="volume"]').click();
  // Video clips aren't music, so there's nothing to duck.
  assert.equal(await browser.$('[data-testid="duck-music"]').isExisting(), false);
  await browser.$('[data-testid="clean-voice"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].cleanVoice === true);
  assert.equal(await undoText(), "Undo clean voice");
  await browser.waitUntil(async () => (await invoke("voice_pending", {})) === false, { timeout: 20000, timeoutMsg: "voice never cleaned" });
  // Studio is the default; Podcast is one click and makes its own copy.
  assert.equal(await browser.$('[data-voice="studio"]').getAttribute("aria-checked"), "true");
  await browser.$('[data-voice="podcast"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].voice === "podcast", { timeoutMsg: "podcast voice not set" });
  await browser.waitUntil(async () => (await invoke("voice_pending", {})) === false, { timeout: 20000, timeoutMsg: "podcast voice never made" });
  await shot("clean-voice");
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => !(await project()).timeline.tracks[0].clips[0].voice, { timeoutMsg: "preset not undone" });
  await browser.keys("Escape");
  await browser.keys(["Control", "z"]);
  await browser.waitUntil(async () => !(await project()).timeline.tracks[0].clips[0].cleanVoice);
});

test("play advances the playhead and stops when asked", async () => {
  const timecode = () => browser.$(".timecode").getText();
  await browser.keys("Home");
  const start = await timecode();
  await browser.keys(" ");
  await browser.pause(1200);
  await browser.keys(" ");
  const stopped = await timecode();
  assert.notEqual(stopped, start);
  await browser.pause(500);
  assert.equal(await timecode(), stopped, "playback should have stopped");
});

test("export writes an MP4 without asking where, plus the extras picked", async () => {
  await browser.$("button.primary=Export").click();
  await browser.$('[data-testid="export-pop"]').waitForExist({ timeout: 5000, timeoutMsg: "no export choices" });
  await more("export");
  await browser.$('[data-size="720"]').click();
  const own = await browser.$('[data-shape-out][disabled]').getAttribute("data-shape-out");
  const extra = own === "1:1" ? "16:9" : "1:1";
  await browser.$(`[data-shape-out="${extra}"]`).click();
  for (const x of ["audio", "gif", "cover"]) await browser.$(`[data-also="${x}"]`).click();
  await shot("export-choices");
  assert.equal(await browser.$('[data-testid="export-go"]').getText(), "Export 5 files");
  // v1.7: an Arabic title with an English question mark, for the ready-to-post check.
  await invoke("execute", { command: { command: "addTitle", title: { id: "ready1", text: "هل جربت هذا?", start: 0, duration: 3 * TICKS, look: "hook" } } });
  await browser.$('[data-testid="export-go"]').click();
  // The ready-to-post check comes first, beside the preview, with the safe area drawn on it.
  await browser.$('[data-testid="ready-check"]').waitForExist({ timeout: 5000, timeoutMsg: "no ready-to-post check" });
  const punct = () => browser.$('[data-testid="ready-item"][data-code="punctuation"]');
  await browser.waitUntil(async () => (await (await punct()).isExisting()) && (await (await punct()).getAttribute("data-ok")) === "no", {
    timeout: 60000,
    timeoutMsg: "the English question mark in Arabic was not flagged",
  });
  assert.ok(await browser.$('[data-testid="safe-area"]').isExisting(), "safe area over the preview");
  for (const code of ["safeArea", "direction", "contrast", "faces", "loudness", "length", "aiLabel", "licences"]) {
    assert.ok(await browser.$(`[data-testid="ready-item"][data-code="${code}"]`).isExisting(), `${code} line`);
  }
  assert.equal(await browser.$('[data-testid="ready-item"][data-code="loudness"]').getAttribute("data-ok"), "yes");
  await shot("ready-check");
  const titleText = async () => (await project()).timeline.titles?.find((x) => x.id === "ready1")?.text;
  await (await punct()).$('[data-testid="ready-fix"]').click();
  await browser.waitUntil(async () => (await titleText()) === "هل جربت هذا؟", { timeoutMsg: "punctuation was not fixed" });
  // Checked again after the fix: that line passes now.
  await browser.waitUntil(async () => (await (await punct()).getAttribute("data-ok")) === "yes", { timeout: 60000, timeoutMsg: "the check did not pass after the fix" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo punctuation");
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => (await titleText()) === "هل جربت هذا?", { timeoutMsg: "undo did not bring the mark back" });
  await invoke("execute", { command: { command: "removeTitle", id: "ready1" } });
  // It is advice: export goes ahead from the check.
  await browser.$('[data-testid="ready-export"]').click();
  await browser.$('[data-testid="exported"]').waitForExist({ timeout: 90000 });
  assert.equal(await browser.$('[data-testid="ready-check"]').isExisting(), false);
  const exports = join(library, "Exports");
  const files = readdirSync(exports);
  for (const f of [`red (${extra.replace(":", "x")}).mp4`, "red.gif", "red (cover).png"]) assert.ok(files.includes(f), `${f} in ${files}`);
  assert.ok(files.includes("red.mp3") || files.includes("red.m4a"), `sound in ${files}`);
  const dims = (f) => execFileSync("ffprobe", ["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", join(exports, f)]).toString().trim().split(",").map(Number);
  assert.equal(Math.min(...dims("red.mp4")), 720, "720p");
  const [w, h] = dims(`red (${extra.replace(":", "x")}).mp4`);
  assert.equal(extra === "1:1" ? w === h : w > h, true, `${extra}: ${w}x${h}`);
  const out = join(library, "Exports", "red.mp4");
  const probe = execFileSync("ffprobe", [
    "-v", "error", "-show_entries", "format=duration:stream=codec_name", "-of", "json", out,
  ]).toString();
  const info = JSON.parse(probe);
  assert.ok(Math.abs(Number(info.format.duration) - 4) < 0.15, `duration ${info.format.duration}`);
  assert.deepEqual(info.streams.map((s) => s.codec_name).sort(), ["aac", "h264"]);
});

test("export can keep a video under a file size", async () => {
  await browser.$("button.primary=Export").click();
  await browser.$('[data-testid="export-pop"]').waitForExist({ timeout: 5000 });
  await browser.$('[data-target="10"]').click();
  for (const x of ["audio", "gif", "cover"]) await browser.$(`[data-also="${x}"]`).click();
  // A second export of the same project gets the next free name.
  const out = join(library, "Exports", "red 2.mp4");
  await browser.$('[data-testid="export-go"]').click();
  // v1.7: "Don't show again for this video" skips the check next time.
  await browser.$('[data-testid="ready-check"]').waitForExist({ timeout: 5000 });
  await browser.$('[data-testid="ready-dont-show"]').click();
  await browser.$('[data-testid="ready-export"]').click();
  await browser.waitUntil(async () => existsSync(out) && (await browser.$('[data-testid="exported"]').isExisting()) && (await browser.$('[data-testid="exported"]').getText()).includes("red 2"), { timeout: 90000, timeoutMsg: "not exported again" });
  await browser.pause(500);
  const size = statSync(out).size;
  assert.ok(size > 1000 && size <= 10_000_000, `${size} bytes`);
  await browser.execute(() => localStorage.removeItem("qassa.export"));
});

test("picture in picture: a video on top, moved, split screen, full frame", async () => {
  const blue = join(work, "blue.mp4");
  await browser.$('[data-testid="layout"]').click();
  await browser.execute((p) => { window.__qassaPickFile = () => p; }, blue);
  await browser.$('[data-testid="add-on-top"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].name === "On top", { timeoutMsg: "no On top track" });
  await browser.execute(() => { delete window.__qassaPickFile; });
  const onTop = () => project().then((p) => p.timeline.tracks[0].clips[0]);
  const l = (await onTop()).layout;
  assert.ok(l && l.x > 0.5 && l.y > 0.5, JSON.stringify(l));
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo picture in picture");
  await browser.pause(900);
  await shot("picture-in-picture");
  // Pick it, then move it to the top left and share the frame.
  await browser.keys("Escape");
  await browser.$(`[data-clip-id="${(await onTop()).id}"]`).click();
  await browser.waitUntil(async () => (await browser.$(`[data-clip-id="${(await onTop()).id}"]`).getAttribute("class")).includes("selected"), { timeoutMsg: "the video on top was not picked" });
  if (!(await browser.$('[data-testid="layout-pop"]').isExisting())) await browser.$('[data-testid="layout"]').click();
  await browser.$('[data-corner="topLeft"]').click();
  await browser.waitUntil(async () => (await onTop()).layout?.x < 0.2, { timeoutMsg: "not moved" });
  await browser.$('[data-testid="split-screen"]').click();
  await browser.waitUntil(async () => (await onTop()).layout?.h === 0.5, { timeoutMsg: "no split screen" });
  await browser.pause(300);
  await shot("split-screen");
  await browser.$('[data-testid="full-frame"]').click();
  await browser.waitUntil(async () => !(await onTop()).layout, { timeoutMsg: "not full frame" });
  for (let i = 0; i < 4; i++) {
    await browser.$('[data-testid="undo"]').click();
    await browser.pause(150);
  }
  await browser.waitUntil(async () => (await project()).timeline.tracks.every((t) => t.name !== "On top"), { timeoutMsg: "picture in picture not undone" });
  await browser.keys("Escape");
});

test("podcast cameras: cut to whoever is talking", async () => {
  await browser.$('[data-testid="layout"]').click();
  assert.match(await browser.$('[data-testid="cameras-note"]').getText(), /two or more cameras/);
  await browser.execute((p) => { window.__qassaPickFile = () => p; }, join(work, "blue.mp4"));
  await browser.$('[data-testid="add-on-top"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].name === "On top", { timeoutMsg: "no second camera" });
  await browser.execute(() => { delete window.__qassaPickFile; });
  if (!(await browser.$('[data-testid="layout-pop"]').isExisting())) await browser.$('[data-testid="layout"]').click();
  await browser.$('[data-testid="switch-cameras"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks.some((t) => t.name === "Camera 2 sound"), { timeout: 30000, timeoutMsg: "cameras not cut" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo show whoever is talking");
  assert.match(await browser.$('[data-testid="cameras-note"]').getText(), /^Done/);
  await browser.pause(300);
  await shot("podcast-cameras");
  await browser.keys("Escape");
  for (let i = 0; i < 2; i++) {
    await browser.$('[data-testid="undo"]').click();
    await browser.pause(150);
  }
  await browser.waitUntil(async () => (await project()).timeline.tracks.every((t) => t.name !== "On top" && !t.name.startsWith("Camera")), { timeoutMsg: "cameras not undone" });
});

test("the library puts a time card and a sound on the video", async () => {
  await tool("library");
  await browser.$('[data-testid="library-panel"]').waitForExist();
  // Search finds the time cards in either language; a click puts one at the playhead.
  await browser.$('[data-testid="library-search"]').setValue("later");
  const card = await browser.$('[data-item="card-time-later-sunny"]');
  await card.waitForExist({ timeout: 10000, timeoutMsg: "no time card found for 'later'" });
  await card.click();
  await browser.waitUntil(async () => (await project()).timeline.overlays?.length === 1, { timeout: 5000, timeoutMsg: "card not added" });
  const added = (await project()).timeline.overlays[0];
  assert.equal(added.item, "card-time-later-sunny");
  assert.equal(added.full, true);
  assert.equal(added.texts.text, "1000 years later");
  // "Play its sound" is on, so the card's sound goes on the Sound effects track too.
  const sfx = async () => (await project()).timeline.tracks.filter((t) => t.name.startsWith("Sound effects")).flatMap((t) => t.clips);
  await browser.waitUntil(async () => (await sfx()).length === 1, { timeout: 5000, timeoutMsg: "the card's sound was not added" });
  // Its words change in the panel; Enter sends them.
  const field = await browser.$('[data-testid="overlay-edit"] [data-field="text"]');
  await field.waitForExist({ timeoutMsg: "the new card is not picked" });
  await field.setValue("Two hours later");
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await project()).timeline.overlays?.[0]?.texts?.text === "Two hours later", { timeout: 5000, timeoutMsg: "card words not changed" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo library item edit");
  assert.match(await browser.$('[data-testid="overlay-licence"]').getText(), /Free to use \(CC0 1\.0\) · Made for Qassa/);
  await browser.pause(300);
  await shot("library-card");
  // A sound from the Sounds tab goes on at the playhead.
  await browser.$('[data-kind="sound"]').click();
  const whoosh = await browser.$('[data-item="sound-whoosh-soft"]');
  await whoosh.waitForExist({ timeoutMsg: "no soft whoosh in Sounds" });
  await whoosh.$("[data-add]").click();
  await browser.waitUntil(async () => (await sfx()).length === 2, { timeout: 5000, timeoutMsg: "whoosh not added" });
  assert.ok((await project()).timeline.tracks.some((t) => t.name === "Sound effects"));
  // Undo takes it all back, one step at a time.
  const clean = (tl) => !(tl.overlays?.length) && !tl.tracks.some((t) => t.name.startsWith("Sound effects"));
  for (let i = 0; i < 6 && !clean((await project()).timeline); i++) {
    const depth = (await project()).undoDepth;
    await browser.$('[data-testid="undo"]').click();
    await browser.waitUntil(async () => (await project()).undoDepth < depth, { timeout: 5000, timeoutMsg: "undo did nothing" });
  }
  await browser.waitUntil(async () => clean((await project()).timeline), { timeoutMsg: "library additions not undone" });
  await browser.$('[data-testid="library-panel"] .panel-head button').click();
  await browser.$('[data-testid="library-panel"]').waitForExist({ reverse: true });
});

test("the project can be finished in another editor", async () => {
  await browser.$("button.primary=Export").click();
  await browser.$('[data-testid="handoff"] summary').click();
  await browser.$('[data-handoff="fcpxml"]').click();
  await browser.$('[data-testid="handoff-saved"]').waitForExist({ timeoutMsg: "no project file" });
  const file = readdirSync(join(library, "Exports")).find((f) => f.endsWith(".fcpxml"));
  assert.ok(file, "an .fcpxml in Exports");
  const xml = readFileSync(join(library, "Exports", file), "utf8");
  assert.match(xml, /<fcpxml version="1\.9"/);
  assert.match(xml, /red\.mp4/);
  await browser.keys("Escape");
});

test("the home screen lists the video and opens it again", async () => {
  // Wait for autosave, then go back to the library.
  await browser.waitUntil(async () => (await browser.$(".save-state").getText()).includes("saved"));
  const json = JSON.parse(readFileSync(join(library, "red.qassa"), "utf8"));
  assert.equal(json.tracks[0].clips.length, 2, "the last edit should be saved");
  await browser.$('[data-testid="back"]').click();
  const card = await browser.$(".project-card*=red");
  await card.waitForExist({ timeout: 10000 });
  await browser.pause(800); // let the thumbnail draw
  await shot("home");
  await card.click();
  await browser.waitUntil(async () => (await clips()).length === 2, { timeout: 10000 });
  await browser.$('[data-testid="back"]').click();
});

test("the AI models screen picks a lighter model and deletes a download", async () => {
  const { folder } = await invoke("ai_models", {});
  mkdirSync(folder, { recursive: true });
  const part = join(folder, "ggml-small-q5_1.bin.part");
  writeFileSync(part, "x".repeat(50_000_000 / 1000));
  await home("home-ai");
  await browser.$('[data-testid="ai-models"]').waitForExist();
  assert.equal((await browser.$$('[data-testid="ai-pick"]')).length, 9, "captions, Qassa's helper and photo reading models");
  await browser.$('[data-model="whisper-small"] [data-testid="ai-pick"]').click();
  await browser.waitUntil(async () => (await invoke("captions_model", {})).bytes === 190085487, { timeoutMsg: "captions did not switch to the lighter model" });
  await browser.$('[data-model="whisper-small"] [data-testid="ai-delete"]').waitForExist();
  await browser.pause(200);
  await shot("ai-models");
  await browser.$('[data-model="whisper-small"] [data-testid="ai-delete"]').click();
  await browser.waitUntil(async () => !existsSync(part), { timeoutMsg: "the download was not deleted" });
  await browser.$('[data-model="whisper-turbo"] [data-testid="ai-pick"]').click();
  await browser.waitUntil(async () => (await invoke("captions_model", {})).bytes === 574041195);
  await browser.$('[data-testid="ai-done"]').click();
});

test("the device screen says what this computer can do", async () => {
  await home("home-device");
  await browser.$('[data-testid="device-verdict"]').waitForExist({ timeout: 60000 });
  const tier = await browser.$('[data-testid="device-verdict"]').getAttribute("data-tier");
  assert.ok(["basic", "light", "standard", "strong", "workstation"].includes(tier), tier);
  assert.equal((await browser.$$('[data-testid="device-screen"] li[data-feature]')).length, 11);
  // The crash log: a way to show it, or word that nothing has crashed.
  await browser.$('[data-testid="crash-log"]').waitForExist({ timeoutMsg: "no crash log line" });
  await browser.pause(200);
  await shot("device-screen");
  await browser.$('[data-testid="device-done"]').click();
  await browser.$('[data-testid="device-screen"]').waitForExist({ reverse: true });
});

test("the teleprompter scrolls a script, mirrors it, and goes back home", async () => {
  await start("home-prompter");
  await browser.$('[data-testid="prompter"]').waitForExist();
  const script = Array.from({ length: 8 }, (_, i) => `Line ${i + 1}: hello and welcome, today I will show you something simple.`).join("\n");
  await browser.execute((script) => {
    const area = document.querySelector('[data-testid="prompter-script"]');
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(area, script);
    area.dispatchEvent(new Event("input", { bubbles: true }));
    const speed = document.querySelector('[data-testid="prompter-speed"]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(speed, "260");
    speed.dispatchEvent(new Event("input", { bubbles: true }));
  }, script);
  await browser.waitUntil(async () => (await text('[data-testid="prompter-estimate"]'))?.includes("96 words"), { timeoutMsg: "no read time for the script" });
  // Escape while typing in the script keeps the teleprompter open.
  await browser.$('[data-testid="prompter-script"]').click();
  await browser.keys("Escape");
  await browser.pause(200);
  assert.ok(await browser.$('[data-testid="prompter"]').isExisting(), "Escape in the script box closed the teleprompter");
  assert.ok((await text(".prompter-slider .field-label")).includes("260"));
  await browser.$('[data-testid="prompter-start"]').click();
  await browser.$('[data-testid="prompter-countdown"]').waitForExist({ timeoutMsg: "no countdown" });
  await browser.$('[data-testid="prompter-countdown"]').waitForExist({ reverse: true, timeout: 6000, timeoutMsg: "the countdown never finished" });
  const offset = async () => Number(await browser.$('[data-testid="prompter-text"]').getAttribute("data-offset"));
  await browser.waitUntil(async () => (await offset()) > 20, { timeout: 5000, timeoutMsg: "the words did not move" });
  // Pause holds the words still; space sets them going again.
  await browser.$('[data-testid="prompter-pause"]').click();
  const held = await offset();
  await browser.pause(600);
  assert.equal(await offset(), held, "the words moved while paused");
  await browser.keys(" ");
  await browser.waitUntil(async () => (await offset()) > held, { timeout: 5000, timeoutMsg: "space did not resume" });
  await browser.$('[data-testid="prompter-mirror"]').click();
  assert.equal(await browser.$('[data-testid="prompter"]').getAttribute("data-mirror"), "on");
  const flip = await browser.execute(() => getComputedStyle(document.querySelector(".prompter-flip")).transform);
  assert.ok(flip.startsWith("matrix(-1"), flip);
  await browser.pause(200);
  await shot("prompter");
  await browser.$('[data-testid="prompter-close"]').click();
  await browser.$('[data-testid="prompter"]').waitForExist({ reverse: true });
  await browser.$("#start-title").waitForExist();
  await browser.execute(() => localStorage.removeItem("qassa.prompter"));
});

test("a new video asks what you are making and sets the size", async () => {
  await start("new-video");
  await shot("new-video-picker");
  await browser.$('[data-format="landscape"]').click();
  await browser.$(".empty").waitForExist();
  const s = (await project()).timeline.settings;
  assert.deepEqual([s.width, s.height], [1920, 1080]);
  assert.ok(readdirSync(library).includes("My video.qassa"));
});

test("rename changes the file name", async () => {
  await browser.$(".project-title").click();
  // The name field opens focused; type over the old name.
  await browser.waitUntil(() => browser.execute(() => document.activeElement?.className === "project-title-input"));
  await browser.keys(["Control", "a"]);
  await browser.keys("Trip to Muscat");
  await browser.keys("Enter");
  await browser.waitUntil(async () => readdirSync(library).includes("Trip to Muscat.qassa"));
  assert.ok(!readdirSync(library).includes("My video.qassa"));
});

test("the AI director finds shorts and makes one into its own vertical video", async () => {
  // "Trip to Muscat" is open and empty: add the long talk, then reopen it from the library.
  const imported = await invoke("import_media", { paths: [talk] });
  assert.ok(!imported.error, imported.error);
  await browser.$('[data-testid="back"]').click();
  await browser.$(".project-card*=Trip to Muscat").click();
  await browser.waitUntil(async () => (await clips()).length === 1, { timeout: 15000, timeoutMsg: "talk never imported" });

  await tool("shorts");
  await browser.$('[data-testid="shorts-listen"]').click();
  const find = browser.$('[data-testid="find-shorts"]');
  await find.waitForExist({ timeout: 30000, timeoutMsg: "never listened" });
  await find.click();
  await browser.$('[data-testid="stop-shorts"]').waitForExist({ timeout: 5000 });
  const cards = () => browser.$$('[data-testid="short-card"]');
  await browser.waitUntil(async () => (await cards()).length > 0, { timeout: 20000, timeoutMsg: "no shorts found" });
  const found = await cards();
  assert.ok(found.length >= 2 && found.length <= 5, `${found.length} shorts`);
  const meta = await text(".short-meta");
  const secs = Number(/· (\d+) s/.exec(meta)[1]);
  assert.ok(secs >= 20 && secs <= 60, meta);
  // Each pick says honestly how sure Qassa is, who picked it, and why.
  const honest = await browser.$$('[data-testid="short-honest"]');
  assert.equal(honest.length, found.length);
  for (const h of honest) {
    assert.ok(["high", "medium", "low"].includes(await h.getAttribute("data-sure")));
    assert.ok((await h.$$("[data-signal]")).length > 0, "every pick lists its reasons");
  }
  assert.match(await honest[0].getText(), /picked by/);
  await shot("shorts-found");

  // The story outline: the talk in parts, reordered like paragraphs.
  await tool("text");
  await browser.$('[data-testid="tab-story"]').click();
  const parts = () => browser.$$('[data-testid="story-part"]');
  await browser.waitUntil(async () => (await parts()).length >= 3, { timeout: 10000, timeoutMsg: "no story parts" });
  const titles = () => browser.execute(() => [...document.querySelectorAll(".story-title")].map((e) => e.textContent.trim()));
  const before = await titles();
  const lengthOf = async () => (await project()).timeline.tracks[0].clips.reduce((n, c) => n + c.duration, 0);
  const total = await lengthOf();
  await shot("story-outline");
  await (await browser.$$('[data-testid="part-up"]'))[1].click();
  await browser.waitUntil(async () => (await titles())[0] === before[1], { timeout: 10000, timeoutMsg: "part did not move" });
  assert.equal((await titles())[1], before[0]);
  assert.equal(await lengthOf(), total, "moving a part keeps the length");
  assert.ok((await text('[data-testid="receipt"]')).includes("Moved"));
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo move part");
  await shot("story-moved");
  await browser.$('[data-testid="receipt-undo"]').click();
  await browser.waitUntil(async () => (await titles())[0] === before[0], { timeout: 10000, timeoutMsg: "undo did not put it back" });
  await tool("shorts");

  // Clicking a suggestion goes there; "Make this short" opens it as its own video.
  await (await browser.$$('[data-testid="make-short"]'))[0].click();
  await browser.waitUntil(async () => (await project()).timeline.settings.height === 1920, {
    timeout: 30000,
    timeoutMsg: "the short was never made vertical",
  });
  const snap = await project();
  assert.ok(!snap.projectPath.endsWith("Trip to Muscat.qassa"), snap.projectPath);
  const length = snap.timeline.tracks[0].clips.reduce((n, c) => n + c.duration, 0) / TICKS;
  assert.ok(length > 10 && length <= 60, `short is ${length} s`);
  assert.ok(snap.timeline.tracks[0].clips.every((c) => c.framing), "fills the tall frame");
  assert.ok(Object.keys(snap.timeline.transcripts).length === 1, "keeps its words for captions");
  assert.ok(readdirSync(library).includes("Trip to Muscat.qassa"), "the long video is kept");
  // Its hook is on screen for the first seconds, where viewers decide.
  const hook = snap.timeline.titles?.[0];
  assert.ok(hook && hook.id === "hook" && hook.start === 0 && hook.text.length > 3, JSON.stringify(snap.timeline.titles));
  assert.ok(hook.duration <= 3 * TICKS);
  await browser.$('[data-testid="title-mark"]').waitForExist();
  await browser.pause(500);
  await shot("short-made");
});

test("your own AI service is set up, tested, and picks shorts from the words only", async () => {
  const { createServer } = await import("node:http");
  const got = [];
  const server = createServer((req, res) => {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      got.push({ url: req.url, auth: req.headers.authorization, body });
      const content = body.includes("Reply with")
        ? '{"ok": true}'
        : '{"moments":[{"start":0,"end":6,"title":"From your service","hook":"A hook from your service","why":"test"}]}';
      res.writeHead(200, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ choices: [{ index: 0, message: { role: "assistant", content } }] }));
    });
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const url = `http://127.0.0.1:${server.address().port}/v1`;
  try {
    await browser.$('[data-testid="back"]').click();
    await home("home-ai");
    await browser.$('[data-testid="ai-own-edit"]').click();
    await browser.$('[data-testid="ai-own-form"]').waitForExist();
    await browser.$('[data-service="groq"]').click();
    assert.equal(await browser.$('[data-testid="ai-own-url"]').getValue(), "https://api.groq.com/openai/v1");
    assert.equal(await browser.$('[data-testid="ai-own-key"]').isExisting(), true, "a key is asked for a service on the internet");
    await browser.$('[data-testid="ai-own-url"]').setValue(url);
    await browser.$('[data-testid="ai-own-model"]').setValue("test-model");
    await browser.$('[data-testid="ai-own-test"]').click();
    await browser.$('[data-testid="ai-own-ok"]').waitForExist({ timeout: 10000, timeoutMsg: "the test did not pass" });
    await shot("ai-own-key");
    await browser.$('[data-testid="ai-own-save"]').click();
    await browser.waitUntil(async () => (await invoke("ai_models", {})).ownChosen === true, { timeoutMsg: "not saved" });
    assert.equal((await invoke("shorts_model", {})).own, true);
    await browser.$('[data-testid="ai-done"]').click();
    // Back into the short, and ask for shorts: the service gets the words.
    await (await browser.$$(".project-card:not(.new-card)"))[0].click();
    await browser.waitUntil(async () => (await clips()).length > 0, { timeout: 10000 });
    const asked = got.length;
    await invoke("find_shorts", { smart: true });
    await browser.waitUntil(async () => got.length > asked, { timeout: 10000, timeoutMsg: "the service was never asked" });
    const req = got[got.length - 1];
    assert.equal(req.url, "/v1/chat/completions");
    assert.ok(req.body.includes('"model":"test-model"') && !req.body.includes("im_start"));
    assert.ok(!/\.mp4|\.wav|base64/.test(req.body), "no media is sent");
  } finally {
    await invoke("ai_service_forget", {});
    server.close();
  }
  assert.equal((await invoke("ai_models", {})).ownChosen, false);
});

test("titles and the brand kit go on the video, and templates start new ones", async () => {
  // The short is open. Add a banner at the playhead from the Titles panel.
  await tool("titles");
  await browser.$('[data-testid="title-text"]').setValue("Wait for the end");
  await browser.$('[data-title-look="banner"]').click();
  await browser.$('[data-testid="title-add"]').click();
  await browser.waitUntil(async () => (await project()).timeline.titles?.length === 2, { timeout: 5000, timeoutMsg: "title not added" });
  const banner = (await project()).timeline.titles.find((x) => x.look === "banner");
  assert.equal(banner.text, "Wait for the end");
  assert.equal(banner.duration, 3 * TICKS);
  assert.equal((await browser.$$('[data-testid="title-mark"]')).length, 2);
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo add title");
  assert.equal(banner.motion, "pop", "new titles pop in unless another way is picked");
  // How it comes in can be changed on the title itself.
  await browser.$('.title-item:last-child [data-row-motion]').selectByAttribute("value", "type");
  await browser.waitUntil(async () => (await project()).timeline.titles.some((x) => x.motion === "type"), { timeoutMsg: "motion not changed" });
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => !(await project()).timeline.titles.some((x) => x.motion === "type"));

  // The brand kit: handle, colour, corner and a logo, saved for every new video.
  await browser.execute((path) => {
    // The file picker is the system's; answer it with the test logo.
    window.__qassaPickFile = () => path;
  }, logo);
  await more("brand");
  await browser.$('[data-testid="brand-handle"]').setValue("qassa");
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await project()).timeline.brand?.handle === "@qassa", { timeout: 5000, timeoutMsg: "handle not saved" });
  assert.equal((await project()).timeline.brand.show, true, "shown once set up");
  await browser.$('[data-swatch="#7c5cff"]').click();
  await browser.waitUntil(async () => (await project()).timeline.brand?.accent === "#7c5cff");
  await browser.$('[data-corner="bottomLeft"]').click();
  await browser.waitUntil(async () => (await project()).timeline.brand?.corner === "bottomLeft");
  // A progress bar fills along the bottom, in the accent colour; it can move to the top.
  await browser.$('[data-testid="progress-bar"]').click();
  await browser.waitUntil(async () => (await project()).timeline.progress?.place === "bottom", { timeoutMsg: "no progress bar" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo progress bar");
  await browser.$('[data-progress-place="top"]').click();
  await browser.waitUntil(async () => (await project()).timeline.progress?.place === "top");
  await shot("progress-bar");
  await browser.$('[data-testid="progress-bar"]').click();
  await browser.waitUntil(async () => !(await project()).timeline.progress, { timeoutMsg: "progress bar not off" });
  await browser.$('[data-testid="brand-logo"]').click();
  await browser.waitUntil(async () => !!(await project()).timeline.brand?.logo, { timeout: 5000, timeoutMsg: "logo not set" });
  const kept = (await project()).timeline.brand.logo;
  assert.ok(kept.startsWith(join(library, ".brand")), `logo copied into the kit: ${kept}`);
  const kit = JSON.parse(readFileSync(join(library, ".brand", "brand.json"), "utf8"));
  assert.deepEqual([kit.handle, kit.accent, kit.corner], ["@qassa", "#7c5cff", "bottomLeft"]);
  // The preview shows the logo in its corner (green), raised above the app buttons.
  await browser.waitUntil(
    async () =>
      browser.execute(() => {
        const c = document.querySelector(".preview-canvas");
        const g = c.getContext("2d");
        // Where the engine puts a bottom-left logo on a tall frame.
        const m = Math.min(c.width, c.height);
        const size = Math.round(m * 0.11);
        const x = Math.round(m * 0.045);
        const y = Math.round(c.height - c.height * 0.17 - size);
        const d = g.getImageData(x + 2, y + 2, size - 4, size - 4).data;
        let green = 0;
        for (let i = 0; i < d.length; i += 4) if (d[i + 1] > 150 && d[i] < 60 && d[i + 2] > 100 && d[i + 2] < 170) green++;
        return green > (d.length / 4) * 0.8;
      }),
    { timeout: 10000, timeoutMsg: "logo never showed in the preview" },
  );
  await shot("titles-brand");
  // One switch hides it on this video only.
  await browser.$('[data-testid="brand-show"]').click();
  await browser.waitUntil(async () => (await project()).timeline.brand?.show === false);
  await browser.$('[data-testid="brand-show"]').click();
  await browser.waitUntil(async () => (await project()).timeline.brand?.show === true);

  // Removing a title is one undo step.
  await (await browser.$$('[data-testid="title-remove"]'))[1].click();
  await browser.waitUntil(async () => (await project()).timeline.titles.length === 1);
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => (await project()).timeline.titles.length === 2);

  // Home: the brand kit is there to change, and a template starts a new video
  // with its look and the brand already on.
  await browser.$('[data-testid="back"]').click();
  await home("home-brand");
  await browser.$('[data-testid="brand-modal"]').waitForExist();
  assert.equal(await browser.$('[data-testid="brand-handle"]').getValue(), "@qassa");
  // Colours from a picture: three palettes, each easy to read; picking one sets the accent.
  await browser.execute((p) => { window.__qassaPickFile = () => p; }, logo);
  await browser.$('[data-testid="brand-from-picture"]').click();
  await browser.$('[data-palette="bold"]').waitForExist({ timeout: 10000, timeoutMsg: "no palettes from the logo" });
  await browser.execute(() => { delete window.__qassaPickFile; });
  assert.equal((await browser.$$('[data-palette]')).length, 3);
  await shot("brand-palettes");
  await browser.$('[data-palette="picture"]').click();
  await browser.waitUntil(async () => ((await invoke("get_brand", {}))?.colours?.length ?? 0) > 0, { timeoutMsg: "the palette was not saved" });
  // Brand profiles: add a second brand, switch back, the first one is unchanged.
  await browser.$('[data-testid="brand-add"]').click();
  await browser.$('[data-testid="brand-name"]').waitForExist();
  await browser.$('[data-testid="brand-name"]').setValue("Client");
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await invoke("brand_profiles", {})).list.some((x) => x.name === "Client"), { timeoutMsg: "the new brand was not named" });
  assert.equal(await browser.$('[data-testid="brand-handle"]').getValue(), "");
  await browser.$('[data-profile="p1"]').click();
  await browser.waitUntil(async () => (await browser.$('[data-testid="brand-handle"]').getValue()) === "@qassa", { timeoutMsg: "switching back did not bring the first brand" });
  await shot("home-brand");
  await browser.$('[data-testid="brand-done"]').click();
  await start("new-video");
  await browser.$('[data-template="talk"]').waitForExist();
  await shot("templates");
  await browser.$('[data-template="talk"]').click();
  await browser.$(".empty").waitForExist();
  const fresh = (await project()).timeline;
  assert.deepEqual([fresh.settings.width, fresh.settings.height], [1080, 1920]);
  assert.equal(fresh.captions.maxWords, 3);
  assert.equal(fresh.brand?.handle, "@qassa");
  assert.equal(fresh.brand?.logo, kept);
  assert.ok(readdirSync(library).includes("Talking short.qassa"));
});

test("background removal keeps the person and changes what is behind", async (t) => {
  if (!player) return t.skip("no network for the model or the photo");
  // The "Talking short" video is open and empty: add the football photo clip.
  const imported = await invoke("import_media", { paths: [player] });
  assert.ok(!imported.error, imported.error);
  await browser.$('[data-testid="back"]').click();
  await browser.$(".project-card*=Talking short").click();
  await browser.waitUntil(async () => (await clips()).length === 1, { timeout: 15000 });
  const blueShare = () =>
    browser.execute(() => {
      const c = document.querySelector(".preview-canvas");
      const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
      let n = 0;
      for (let i = 0; i < d.length; i += 4) if (Math.abs(d[i] - 0x1f) < 25 && Math.abs(d[i + 1] - 0xa2) < 25 && d[i + 2] > 230) n++;
      return n / (d.length / 4);
    });
  assert.ok((await blueShare()) < 0.01);

  await tool("background");
  await browser.$('[data-testid="background-pop"]').waitForExist();
  assert.match(await text('[data-testid="background-pop"]'), /whole video/);
  await browser.$('[data-backdrop-color="#1fa2ff"]').click();
  await browser.$('[data-testid="background-ready"]').waitForExist({ timeout: 60000, timeoutMsg: "the person was never found" });
  const clip = (await project()).timeline.tracks[0].clips[0];
  assert.deepEqual(clip.backdrop, { kind: "color", color: "#1fa2ff" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo background");
  // The grass and crowd turn blue; the player stays (a photo filling a third of the tall frame).
  await browser.waitUntil(async () => (await blueShare()) > 0.12, { timeout: 10000, timeoutMsg: "the background never turned blue" });
  const share = await blueShare();
  assert.ok(share < 0.3, `the player is kept: ${share}`);
  await shot("background-colour");

  await browser.$('[data-backdrop="blur"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].backdrop?.kind === "blur");
  await browser.waitUntil(async () => (await blueShare()) < 0.01, { timeout: 10000 });
  await browser.pause(400);
  await shot("background-blur");
  // Export waits for nothing now: the masks are made.
  assert.equal((await invoke("matte_state", {})).pending, false);
  await browser.$('[data-backdrop="none"]').click();
  await browser.waitUntil(async () => !(await project()).timeline.tracks[0].clips[0].backdrop);
  // Green screen: the grass is green enough to go, the player stays.
  await more("background");
  await browser.$('[data-screen="#00b140"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].greenScreen?.color === "#00b140", { timeoutMsg: "no green screen" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo green screen");
  await browser.$('[data-testid="gs-strength"]').waitForExist({ timeoutMsg: "no strength slider" });
  await browser.pause(400);
  await shot("green-screen");
  await browser.$('[data-screen="none"]').click();
  await browser.waitUntil(async () => !(await project()).timeline.tracks[0].clips[0].greenScreen, { timeoutMsg: "green screen not turned off" });
  await browser.keys("Escape");
});

test("a look colours the video, shown on your own frame first", async (t) => {
  if (!player) return t.skip("no photo to colour");
  const redness = () =>
    browser.execute(() => {
      const c = document.querySelector(".preview-canvas");
      const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
      let r = 0, b = 0;
      for (let i = 0; i < d.length; i += 4) { r += d[i]; b += d[i + 2]; }
      return (r - b) / (d.length / 4);
    });
  const before = await redness();
  await tool("look");
  await browser.$('[data-testid="look-pop"]').waitForExist();
  // Every ready-made look is drawn on the frame under the playhead.
  await browser.waitUntil(async () => (await browser.$$(".look-pic:not(.loading)")).length === 8, { timeout: 20000, timeoutMsg: "the look pictures never came" });
  await browser.$('[data-look="warm"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].look?.preset === "warm");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo look");
  await browser.waitUntil(async () => (await redness()) > before + 2.5, { timeout: 10000, timeoutMsg: "the picture never got warmer" });
  await browser.pause(300);
  await shot("look-warm");

  await browser.$('[data-look="auto"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].look?.preset === "auto");
  // A slider makes it a look of your own.
  await browser.$('[data-slider="light"]').click();
  await browser.keys(["ArrowRight", "ArrowRight", "ArrowRight"]);
  await browser.waitUntil(async () => {
    const look = (await project()).timeline.tracks[0].clips[0].look;
    return look && !look.preset;
  }, { timeoutMsg: "the slider change was not kept" });
  assert.equal(await browser.$('[data-look="auto"]').getAttribute("aria-pressed"), "false");

  await browser.$('[data-look="original"]').click();
  await browser.waitUntil(async () => !(await project()).timeline.tracks[0].clips[0].look);
  await browser.waitUntil(async () => Math.abs((await redness()) - before) < 2, { timeout: 10000 });
  await browser.keys("Escape");
});

test("look extras: film grain, dark edges and cinema bars, and the colours saved for other apps", async (t) => {
  if (!player) return t.skip("no photo to colour");
  const look = async () => (await project()).timeline.tracks[0].clips[0].look ?? null;
  const light = () =>
    browser.execute(() => {
      const c = document.querySelector(".preview-canvas");
      const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
      let s = 0;
      for (let i = 0; i < d.length; i += 4) s += d[i] + d[i + 1] + d[i + 2];
      return s / (d.length / 4);
    });
  const before = await light();
  await tool("look");
  await browser.$('[data-testid="look-pop"]').waitForExist();
  await more("look");
  // Colours untouched: nothing to save for other apps yet.
  assert.equal(await browser.$('[data-testid="look-save-cube"]').isEnabled(), false);
  await browser.$('[data-testid="look-grain"]').click();
  await browser.waitUntil(async () => (await look())?.grain === 0.3, { timeoutMsg: "no grain" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo look");
  await browser.$('[data-testid="look-vignette"]').click();
  await browser.waitUntil(async () => (await look())?.vignette === 0.4, { timeoutMsg: "no dark edges" });
  // Cinema bars are for wide videos: this one is tall, so they are not offered.
  assert.equal(await browser.$('[data-testid="look-letterbox"]').isEnabled(), false, "no cinema bars on a tall video");
  // The engine draws the touches: the preview changes.
  await browser.waitUntil(async () => Math.abs((await light()) - before) > 1, { timeout: 10000, timeoutMsg: "the preview did not change" });
  await shot("look-extras");
  // A ready-made look changes the colours and keeps the touches.
  await browser.$('[data-look="warm"]').scrollIntoView({ block: "center" });
  await browser.$('[data-look="warm"]').click();
  await browser.waitUntil(async () => (await look())?.preset === "warm");
  const warm = await look();
  assert.deepEqual([warm.grain, warm.vignette, !!warm.letterbox], [0.3, 0.4, false]);
  // The colours go out as a 33-point .cube file another editor can load.
  await browser.$('[data-testid="look-save-cube"]').scrollIntoView({ block: "center" });
  await browser.$('[data-testid="look-save-cube"]').click();
  await browser.$('[data-testid="look-cube-saved"]').waitForExist({ timeoutMsg: "the .cube was not saved" });
  const cube = readdirSync(join(library, "Exports")).find((f) => f.endsWith(".cube"));
  assert.ok(cube, "a .cube in Exports");
  const lines = readFileSync(join(library, "Exports", cube), "utf8").split("\n");
  assert.ok(lines.includes("LUT_3D_SIZE 33"));
  assert.equal(lines.filter((l) => /^\d\.\d{6} \d\.\d{6} \d\.\d{6}$/.test(l)).length, 33 ** 3);
  // Back to the clip as filmed.
  for (const id of ["grain", "vignette"]) {
    await browser.$(`[data-testid="look-${id}"]`).scrollIntoView({ block: "center" });
    await browser.$(`[data-testid="look-${id}"]`).click();
  }
  await browser.$('[data-look="original"]').scrollIntoView({ block: "center" });
  await browser.$('[data-look="original"]').click();
  await browser.waitUntil(async () => !(await look()), { timeoutMsg: "the look did not come off" });
  await browser.keys("Escape");
});

test("a transition between two clips, and a faster clip", async (t) => {
  if (!player) return t.skip("no photo clip");
  const brightness = () =>
    browser.execute(() => {
      const c = document.querySelector(".preview-canvas");
      const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
      let s = 0;
      for (let i = 0; i < d.length; i += 4) s += d[i] + d[i + 1] + d[i + 2];
      return s / (d.length / 4) / 3;
    });
  // Cut the photo clip in two at 1 s: the playhead stays on the cut.
  await browser.$(".preview").click();
  await browser.keys(["Shift", "ArrowRight"]);
  await browser.keys("s");
  await browser.waitUntil(async () => (await clips()).length === 2);
  await browser.pause(300);
  const plain = await brightness();

  const join = browser.$('[data-testid="join"]');
  await join.waitForExist();
  await join.click();
  await browser.$('[data-testid="join-pop"]').waitForExist();
  await browser.$('[data-transition="dip"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[1].transition?.kind === "dip");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo transition");
  // Right on the cut a dip is black.
  await browser.waitUntil(async () => (await brightness()) < plain / 3, { timeout: 10000, timeoutMsg: "the picture never dipped to black" });
  await join.click();
  await browser.$('[data-length="long"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[1].transition?.duration === TICKS);
  // A meme flash: right on the cut the picture goes white.
  await join.click();
  await browser.$('[data-transition="flash"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[1].transition?.kind === "flash");
  await browser.waitUntil(async () => (await brightness()) > Math.max(plain * 1.5, 200), { timeout: 10000, timeoutMsg: "no flash on the cut" });
  await join.click();
  await browser.$('[data-transition="fade"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[1].transition?.kind === "fade");
  await browser.waitUntil(async () => Math.abs((await brightness()) - plain) < 6, { timeout: 10000 });
  await join.click();
  await browser.pause(300);
  await shot("transition");
  await browser.keys("Escape");

  // Twice as fast: the first half lasts half a second, the second moves up.
  await (await clips())[0].click();
  await browser.waitUntil(async () => (await browser.$$(".clip.selected")).length === 1, { timeoutMsg: "the first clip was not selected" });
  await shot("speed-before");
  await browser.$('[data-testid="speed"]').click();
  await browser.$('[data-testid="speed-pop"]').waitForExist({ timeoutMsg: "the speed choices did not open" });
  await browser.$('[data-speed="2"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks[0].clips[0].speed === 2);
  const [a, b] = (await project()).timeline.tracks[0].clips;
  assert.equal(a.duration / TICKS, 0.5);
  assert.equal(b.start / TICKS, 0.5);
  assert.equal(await browser.$('[data-testid="speed"]').getText(), "2×");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo speed");
  await browser.pause(300);
  await shot("speed");
  await browser.keys("Escape");
});

test("a sticker goes on the video, moves and comes off", async (t) => {
  if (!player) return t.skip("no photo clip");
  const stickers = async () => (await project()).timeline.stickers ?? [];
  await tool("titles");
  await browser.$('[data-testid="sticker-picker"]').waitForExist();
  await browser.$('[data-sticker="1f525"]').click();
  await browser.waitUntil(async () => (await stickers()).length === 1, { timeout: 5000, timeoutMsg: "sticker not added" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo add sticker");
  assert.equal((await browser.$$('[data-testid="sticker-mark"]')).length, 1);
  const box = browser.$('[data-testid="sticker-box"]');
  await box.waitForExist({ timeoutMsg: "no box over the sticker" });
  const x0 = (await stickers())[0].x;
  await box.dragAndDrop({ x: -60, y: 30 });
  await browser.waitUntil(async () => (await stickers())[0].x < x0 - 0.05, { timeout: 5000, timeoutMsg: "drag did not move the sticker" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo sticker move");
  // Picked, it can keep moving: spin.
  const spin = browser.$('[data-testid="sticker-animate"] [data-animate="spin"]');
  await spin.waitForExist({ timeoutMsg: "no moves under the picked sticker" });
  await spin.click();
  await browser.waitUntil(async () => (await stickers())[0].animate === "spin", { timeout: 5000, timeoutMsg: "the sticker does not spin" });
  assert.equal(await spin.getAttribute("aria-checked"), "true");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo sticker motion");
  await browser.pause(400);
  await shot("sticker");
  await box.click();
  await browser.keys("Delete");
  await browser.waitUntil(async () => (await stickers()).length === 0, { timeout: 5000, timeoutMsg: "Delete did not take it off" });
  assert.equal((await project()).timeline.tracks[0].clips.length, 2, "the clips stay");
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => (await stickers()).length === 1);
  await tool("titles");
});

test("music is written for the video's length and goes under it", async () => {
  const wav = await invoke("music_preview", { mood: "arabic", seed: 1 });
  assert.ok(!wav.error, String(wav.error));
  await tool("music");
  await browser.$('[data-testid="music-panel"]').waitForExist();
  await browser.$('[data-mood="arabic"] .mood-pick').click();
  await browser.$('[data-mood="arabic"] [data-testid="mood-again"]').waitForExist();
  await browser.$('[data-testid="music-add"]').click();
  const music = async () => (await project()).timeline.tracks.find((t) => t.name === "Music");
  await browser.waitUntil(async () => (await music())?.clips.length === 1, { timeout: 20000, timeoutMsg: "no music track" });
  const tl = (await project()).timeline;
  const videoEnd = Math.max(...tl.tracks.filter((t) => t.kind === "video").flatMap((t) => t.clips.map((c) => c.start + c.duration)));
  const clip = (await music()).clips[0];
  assert.ok(Math.abs(clip.duration - videoEnd) < TICKS / 20, `music lasts as long as the video: ${clip.duration / TICKS} vs ${videoEnd / TICKS}`);
  assert.equal((await music()).duck, true);
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo music");
  assert.equal(await browser.$('[data-testid="music-add"]').getText(), "Use this instead");
  // Sound effects: hear one, put a pop at the playhead, then fill the cuts and titles.
  const sfxWav = await invoke("sfx_preview", { effect: "whoosh" });
  assert.ok(!sfxWav.error, String(sfxWav.error));
  const sfx = async () => (await project()).timeline.tracks.filter((t) => t.name.startsWith("Sound effects")).flatMap((t) => t.clips);
  await more("music");
  await browser.$('[data-sfx="pop"] [data-testid="sfx-add"]').click();
  await browser.waitUntil(async () => (await sfx()).length === 1, { timeout: 10000, timeoutMsg: "no pop added" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo sound effects");
  await browser.$('[data-testid="sfx-auto"]').click();
  await browser.$('[data-testid="sfx-note"]').waitForExist({ timeoutMsg: "no word on what was added" });
  const auto = (await sfx()).length;
  assert.ok(auto >= 1, "the pop stays");
  const titles = (await project()).timeline.titles?.length ?? 0;
  if (titles > 0 && auto > 1) assert.match(await browser.$('[data-testid="sfx-note"]').getText(), /Added \d+ sound effects/);
  await browser.pause(300);
  await shot("sfx");
  for (let i = 0; i < (auto > 1 ? 2 : 1); i++) await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => (await sfx()).length === 0, { timeout: 5000, timeoutMsg: "sound effects not undone" });
  assert.equal((await music()).clips.length, 1, "the music stays");
  // Cut to the beat: the cuts move onto the music's beat, and one undo puts them back.
  const cuts = async () => (await project()).timeline.tracks.find((t) => t.kind === "video").clips.map((c) => [c.start, c.duration].join());
  const before = await cuts();
  await browser.$('[data-testid="beat-cut"]').click();
  await browser.$('[data-testid="beat-note"]').waitForExist({ timeout: 20000, timeoutMsg: "no word on the beat cut" });
  const note = await browser.$('[data-testid="beat-note"]').getText();
  if (/on the beat/.test(note)) {
    assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo cut to the beat");
    await browser.pause(300);
    await shot("beat-cut");
    await browser.$('[data-testid="undo"]').click();
    await browser.waitUntil(async () => (await cuts()).join("|") === before.join("|"), { timeout: 5000, timeoutMsg: "beat cut not undone" });
  } else {
    assert.match(note, /no clear beat|two or more clips/, note);
  }
  await browser.pause(300);
  await shot("music");
  await tool("music");
});

test("Copy a style: a ready-made style applies in one undo step", async () => {
  const cards = await invoke("style_presets", { lang: "en" });
  assert.ok(!cards.error && cards.length === 12, "twelve ready-made styles");
  const before = JSON.stringify((await project()).timeline.tracks);
  await tool("style");
  await browser.$('[data-testid="style-panel"]').waitForExist();
  await browser.$('[data-style="calm-vlog"]').click();
  await more("style");
  await browser.waitUntil(async () => (await browser.$$('[data-testid="style-card"] .style-line')).length >= 3, { timeout: 5000, timeoutMsg: "no style card" });
  // Keep it quick: leave out the music part.
  const music = await browser.$('[data-part="music"] input');
  if (await music.isExisting()) await music.click();
  await browser.$('[data-strength="light"]').click();
  await browser.$('[data-testid="style-apply"]').click();
  await browser.$('[data-testid="style-note"]').waitForExist({ timeout: 30000, timeoutMsg: "no word on the style" });
  const note = await browser.$('[data-testid="style-note"]').getText();
  if (/Applied/.test(note)) {
    assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo style");
    await browser.pause(300);
    await shot("style");
    await browser.$('[data-testid="undo"]').click();
    await browser.waitUntil(async () => JSON.stringify((await project()).timeline.tracks) === before, { timeout: 5000, timeoutMsg: "style not undone" });
  } else {
    assert.match(note, /already matches/, note);
  }
  await tool("style");
});

test("motion zooms a clip in one click and adds a moment at the playhead", async () => {
  await browser.keys("Escape");
  await browser.keys("Home");
  const first = async () => (await project()).timeline.tracks.find((t) => t.kind === "video").clips[0];
  await browser.$('[data-testid="motion"]').click();
  await browser.$('[data-testid="motion-pop"]').waitForExist({ timeoutMsg: "the motion choices did not open" });
  // Auto zoom finds the stand-in words ("word1"... count as numbers).
  const hasWords = Object.keys((await project()).timeline.transcripts ?? {}).length > 0;
  assert.equal(await browser.$('[data-testid="auto-zoom"]').isEnabled(), hasWords, "auto zoom is offered only once there are words");
  if (hasWords) await browser.$('[data-testid="auto-zoom"]').click();
  await browser.pause(400);
  if ((await browser.$('[data-testid="undo"]').getText()) === "Undo auto zoom") {
    assert.ok((await project()).timeline.tracks.some((t) => t.clips.some((c) => c.motion?.keys.some((k) => k.scale > 1.1))), "a zoom was added");
    await browser.keys(["Control", "z"]);
    await browser.keys(["Control"]);
    await browser.waitUntil(async () => !(await first()).motion, { timeoutMsg: "auto zoom not undone" });
  }
  await browser.$('[data-preset="zoomIn"]').click();
  await browser.waitUntil(async () => (await first()).motion?.keys.length === 2, { timeoutMsg: "no zoom" });
  const keys = (await first()).motion.keys;
  assert.ok(keys[1].scale > 1.1 && keys[0].scale === 1, JSON.stringify(keys));
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo motion");
  assert.equal(await browser.$$('[data-testid="clip-key"]').length >= 2, true, "diamonds on the clip");
  // A fade on top keeps the zoom.
  await browser.$('[data-preset="fadeOut"]').click();
  await browser.waitUntil(async () => (await first()).motion.keys.some((k) => k.opacity === 0), { timeoutMsg: "no fade" });
  await browser.pause(300);
  await shot("motion");
  await more("motion");
  await browser.$('[data-testid="motion-clear"]').click();
  await browser.waitUntil(async () => !(await first()).motion, { timeoutMsg: "motion not removed" });
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => (await first()).motion?.keys.length > 0, { timeoutMsg: "undo did not bring it back" });
  await browser.keys("Escape");
});

test("the basics: crop, freeze frame, markers, shortcuts, voice-over and a slideshow", async () => {
  await browser.keys("Escape");
  await browser.keys("Home");
  const video = async () => (await project()).timeline.tracks.find((t) => t.kind === "video");
  // Mirror the clip, crop it square, then put it back.
  await browser.$('[data-testid="crop"]').click();
  await browser.$('[data-testid="crop-pop"]').waitForExist({ timeoutMsg: "crop did not open" });
  await browser.$('[data-testid="mirror"]').click();
  await browser.waitUntil(async () => (await video()).clips[0].picture?.flipX === true, { timeoutMsg: "not mirrored" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo crop");
  await browser.$('[data-shape="1:1"]').click();
  await browser.waitUntil(async () => (await video()).clips[0].picture?.crop.some((c) => c > 0), { timeoutMsg: "no square crop" });
  await browser.$('[data-testid="crop-reset"]').click();
  await browser.waitUntil(async () => !(await video()).clips[0].picture, { timeoutMsg: "crop not reset" });
  // Steady: the shake is measured in the background, export waits for it.
  if (await browser.$('[data-steady="on"]').isExisting()) {
    await browser.$('[data-steady="on"]').click();
    await browser.waitUntil(async () => (await video()).clips[0].steady === true, { timeoutMsg: "not set to steady" });
    assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo steady");
    await browser.waitUntil(async () => !(await invoke("steady_pending", {})), { timeout: 30000, timeoutMsg: "the shake was never measured" });
    await browser.pause(300);
    await shot("steady");
    await browser.$('[data-steady="off"]').click();
    await browser.waitUntil(async () => !(await video()).clips[0].steady, { timeoutMsg: "steady not turned off" });
  }
  await browser.keys("Escape");
  // Freeze frame with Shift+F: one more clip, a still picture.
  const before = (await video()).clips.length;
  await browser.keys(["Shift", "F"]);
  await browser.keys(["Shift"]);
  await browser.waitUntil(async () => (await video()).clips.length === before + 1, { timeoutMsg: "no freeze frame" });
  const tl = (await project()).timeline;
  assert.ok((await video()).clips.some((c) => tl.assets[c.asset].kind === "image"), "the held frame is a picture");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo freeze frame");
  // A marker with M, and a note on it.
  await browser.keys("m");
  await browser.waitUntil(async () => ((await project()).timeline.markers ?? []).length === 1, { timeoutMsg: "no marker" });
  await browser.$('[data-testid="marker"]').click();
  await browser.$('[data-testid="marker-note"]').setValue("hook");
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await project()).timeline.markers[0].label === "hook", { timeoutMsg: "note not saved" });
  // The shortcuts list.
  await browser.keys("?");
  await browser.$('[data-testid="shortcuts"]').waitForExist({ timeoutMsg: "no shortcuts list" });
  await browser.pause(200);
  await shot("shortcuts");
  await browser.keys("Escape");
  // The ⋯ menu keeps the view tools; Record voice-over sits under Audio, its key in the tooltip.
  await browser.$('[data-testid="more"]').click();
  await browser.$('[data-testid="more-pop"]').waitForExist();
  assert.equal(await browser.$('[data-testid="more-pop"] [data-more="voice"]').isExisting(), false, "voice-over left the ⋯ menu");
  await shot("more-menu");
  await browser.$('[data-testid="more"]').click();
  assert.match(await browser.$('[data-testid="tool-voice"]').getAttribute("title"), /\(R\)/);
  await tool("voice");
  // Voice-over: 3-2-1, record about a second, stop.
  await browser.$('[data-testid="voice-modal"]').waitForExist({ timeoutMsg: "no voice-over window" });
  await browser.$('[data-testid="voice-button"]').click();
  await browser.waitUntil(async () => (await browser.$$(".voice-button.rec")).length === 1, { timeout: 6000, timeoutMsg: "never started recording" });
  await browser.pause(1300);
  await shot("voice-over");
  await browser.$('[data-testid="voice-button"]').click();
  await browser.waitUntil(async () => (await project()).timeline.tracks.some((t) => t.name === "Voice-over" && t.clips.length === 1), { timeout: 8000, timeoutMsg: "no voice-over track" });
  // Read text aloud (T): the Arabic text picks an Arabic voice; hear it, then add it.
  await browser.keys("t");
  await browser.$('[data-testid="speak-modal"]').waitForExist({ timeoutMsg: "no read-aloud window" });
  await browser.execute(() => {
    const el = document.querySelector('[data-testid="speak-text"]');
    const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set;
    set.call(el, "أهلاً بكم في قصّة. هذا صوت من جهازك");
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await browser.waitUntil(async () => (await browser.$$('.speak-voices .chip.on[data-voice-id^="ar-"]')).length === 1, { timeoutMsg: "no Arabic voice picked" });
  assert.match(await text('[data-testid="speak-licence"]'), /\S/);
  await browser.$('[data-testid="speak-hear"]').click();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="speak-progress"]')).length === 0, { timeout: 8000 });
  await shot("read-aloud");
  await browser.$('[data-testid="speak-add"]').click();
  await browser.$('[data-testid="speak-modal"]').waitForExist({ reverse: true, timeout: 8000, timeoutMsg: "read-aloud window stayed open" });
  await browser.waitUntil(async () => (await project()).timeline.tracks.filter((t) => t.name.startsWith("Voice-over")).flatMap((t) => t.clips).length === 2, { timeout: 8000, timeoutMsg: "spoken text not on the timeline" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo reading aloud");
  // The cover maker (K): frames to pick from, words on it, saved in Exports.
  await browser.keys("k");
  await browser.$('[data-testid="cover-modal"]').waitForExist({ timeoutMsg: "no cover maker" });
  await browser.waitUntil(async () => (await browser.$$('[data-testid="cover-frame"]')).length > 0, { timeout: 20000, timeoutMsg: "no frames to pick" });
  await browser.$('[data-testid="cover-preview"]').waitForExist({ timeout: 10000, timeoutMsg: "no cover preview" });
  await browser.execute(() => {
    const el = document.querySelector('[data-testid="cover-text"]');
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    set.call(el, "3 tips for bread");
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await browser.$('[data-cover-shape="tall"]').click();
  await browser.pause(400);
  await shot("cover");
  await browser.$('[data-testid="cover-save"]').click();
  await browser.$('[data-testid="cover-saved"]').waitForExist({ timeout: 10000, timeoutMsg: "cover not saved" });
  const cover = readdirSync(join(library, "Exports")).find((f) => / cover tall\.png$/.test(f));
  assert.ok(cover, "a tall cover in Exports");
  assert.equal(readFileSync(join(library, "Exports", cover)).readUInt32BE(20), 1920);
  await browser.$('[data-testid="cover-modal"] .modal-row .ghost').click();
  await browser.$('[data-testid="cover-modal"]').waitForExist({ reverse: true, timeout: 3000, timeoutMsg: "cover maker stayed open" });
  // Two pictures at once: Qassa offers a slideshow.
  const pics = ["orange", "purple"].map((c) => {
    const p = join(work, `${c}.png`);
    execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", `color=c=${c}:size=640x360`, "-frames:v", "1", p]);
    return p;
  });
  await browser.execute((paths) => { window.__qassaPickFiles = () => paths; }, pics);
  await browser.$(".controls .add-clips").click();
  await browser.$('[data-testid="make-slideshow"]').waitForExist({ timeout: 8000, timeoutMsg: "no slideshow offer" });
  await browser.$('[data-testid="make-slideshow"]').click();
  await browser.waitUntil(async () => {
    const t = (await project()).timeline;
    const shown = (await video()).clips.filter((c) => pics.some((p) => t.assets[c.asset].path === p));
    return shown.length === 2 && shown.every((c) => c.motion) && Boolean(shown[1].transition);
  }, { timeoutMsg: "the pictures did not become a slideshow" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo slideshow");
  await browser.execute(() => { window.__qassaPickFiles = undefined; });
});

test("Ask Qassa: Plan lists the steps, Action runs them with checks, and they undo together", async () => {
  await browser.keys("Escape");
  const before = JSON.stringify((await project()).timeline);
  await browser.$('[data-testid="ask-qassa"]').click();
  await browser.$('[data-testid="chat-panel"]').waitForDisplayed({ timeoutMsg: "no chat panel" });
  // Plan is where Qassa starts, and says so.
  assert.equal(await browser.$('[data-testid="mode-plan"]').getAttribute("aria-checked"), "true");
  assert.equal((await browser.$$('[data-testid="chat-suggestion"]')).length, 4);
  await shot("chat-start");
  await browser.$('[data-testid="chat-input"]').setValue("Add upbeat music and warm colours, then fade in at the start. Also dub it in French");
  await browser.keys("Enter");
  await browser.$('[data-testid="plan-run"]').waitForExist({ timeout: 20000, timeoutMsg: "no plan" });
  const planned = [];
  for (const s of await browser.$$('[data-testid="chat-step"]')) planned.push(await s.getAttribute("data-tool"));
  assert.deepEqual([...planned].sort(), ["fadeIn", "look", "music"]);
  assert.ok(await browser.$('[data-testid="chat-unknown"]').isExisting(), "the part Qassa can't do is said");
  assert.equal(JSON.stringify((await project()).timeline), before, "a plan changes nothing");
  // Helpers: Picture and Sound, side by side.
  const helpers = [];
  for (const h of await browser.$$('[data-testid="helper"]')) helpers.push(await h.getAttribute("data-agent"));
  assert.deepEqual(helpers.sort(), ["picture", "sound"]);
  // Leave a step out, then put it back.
  const fade = await browser.$('[data-tool="fadeIn"] [data-testid="plan-toggle"]');
  await fade.click();
  assert.equal(await browser.$('[data-testid="plan-run"]').getText(), "Do these 2 steps");
  await fade.click();
  assert.equal(await browser.$('[data-testid="plan-run"]').getText(), "Do these 3 steps");
  await shot("chat-plan");
  // Do it: Action runs exactly that plan, checking each step.
  await browser.$('[data-testid="plan-run"]').click();
  assert.equal(await browser.$('[data-testid="mode-action"]').getAttribute("aria-checked"), "true");
  await browser.$('[data-testid="chat-undo-all"]').waitForExist({ timeout: 20000, timeoutMsg: "the steps did not finish" });
  const steps = await browser.$$('.chat-turn:last-child [data-testid="chat-step"]');
  assert.equal(steps.length, 3);
  for (const s of steps) assert.equal(await s.getAttribute("data-status"), "done", `${await s.getAttribute("data-tool")} did not finish`);
  const checks = await browser.$$('.chat-turn:last-child [data-testid="chat-check"]');
  assert.equal(checks.length, 3, "every step was checked");
  for (const c of checks) assert.equal(await c.getAttribute("data-ok"), "true");
  assert.match(await text('.chat-turn:last-child [data-testid="board-progress"]'), /3 of 3 done/);
  const tl = (await project()).timeline;
  assert.ok(tl.tracks.some((t) => t.name === "Music" && t.clips.length > 0), "music added");
  assert.ok(tl.tracks.find((t) => t.kind === "video").clips.every((c) => c.look?.preset === "warm"), "warm look on every clip");
  assert.equal(await browser.$('[data-testid="chat-undo-all"]').getText(), "Undo all (3)");
  await shot("chat-done");
  await browser.$('[data-testid="chat-undo-all"]').click();
  await browser.waitUntil(async () => JSON.stringify((await project()).timeline) === before, { timeoutMsg: "Undo all did not put everything back" });
  // In Action, Make it ready runs the whole routine for a talking video at once.
  const titles = ((await project()).timeline.titles ?? []).length;
  await browser.$('[data-testid="make-ready"]').click();
  await browser.waitUntil(async () => (await browser.$$('.chat-turn:last-child [data-testid="chat-undo-all"]')).length === 1, { timeout: 90000, timeoutMsg: "Make it ready did not finish" });
  const ready = await browser.$$('.chat-turn:last-child [data-testid="chat-step"]');
  assert.ok(ready.length >= 9, `${ready.length} steps`);
  for (const s of ready) assert.notEqual(await s.getAttribute("data-status"), "fail", `${await s.getAttribute("data-tool")} failed: ${await s.getText()}`);
  const made = (await project()).timeline;
  assert.equal(made.titles.length, titles + 1, "a hook title");
  assert.equal(made.progress?.place, "bottom", "a progress bar");
  assert.ok(made.tracks.some((t) => t.name === "Music" && t.clips.length > 0), "music");
  await shot("make-ready");
  await browser.$('.chat-turn:last-child [data-testid="chat-undo-all"]').click();
  await browser.waitUntil(async () => JSON.stringify((await project()).timeline) === before, { timeoutMsg: "Undo all did not take Make it ready back" });
});

test("Ask Qassa: Debug finds why the voice is hard to hear and fixes it", async () => {
  const before = JSON.stringify((await project()).timeline);
  await browser.$('[data-testid="chat-input"]').setValue("add calm music");
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await browser.$$('.chat-turn:last-child [data-testid="chat-undo-all"]')).length === 1, { timeout: 20000, timeoutMsg: "no music" });
  await browser.$('[data-testid="mode-debug"]').click();
  assert.match(await text('[data-testid="mode-hint"]'), /investigates/);
  await browser.$('[data-testid="chat-input"]').setValue("The music is too loud, I can't hear my voice");
  await browser.keys("Enter");
  await browser.$('[data-testid="debug-report"]').waitForExist({ timeout: 20000, timeoutMsg: "no investigation report" });
  const looked = [];
  for (const i of await browser.$$('[data-testid="investigator"]')) looked.push(await i.getAttribute("data-topic"));
  assert.deepEqual(looked, ["files", "sound"], "it looked where the problem was said to be");
  assert.equal(await browser.$('[data-testid="debug-cause"]').getAttribute("data-probe"), "musicLoud");
  await shot("chat-debug");
  await browser.$('[data-testid="debug-fix"]').click();
  await browser.waitUntil(async () => (await browser.$$('.chat-turn:last-child [data-testid="chat-undo-all"]')).length === 1, { timeout: 20000, timeoutMsg: "the fix did not run" });
  assert.equal(await browser.$('.chat-turn:last-child [data-tool="duck"]').getAttribute("data-status"), "done");
  assert.ok((await project()).timeline.tracks.filter((t) => t.name === "Music").every((t) => t.duck), "the music dips under the voice");
  // Back to where it was: the fix, then the music.
  await browser.$('.chat-turn:last-child [data-testid="chat-undo-all"]').click();
  await browser.keys(["Control", "z"]);
  await browser.keys(["Control"]);
  await browser.waitUntil(async () => JSON.stringify((await project()).timeline) === before, { timeoutMsg: "not back to the start" });
  await browser.$('[data-testid="mode-plan"]').click();
  await browser.$('[data-testid="ask-qassa"]').click();
  await browser.$('[data-testid="chat-panel"]').waitForDisplayed({ reverse: true });
});

test("vibe editing: ask from the chat, change it with a tap, and the chat is still there after closing the video", async () => {
  await browser.$('[data-testid="to-chat"]').click();
  await browser.$('[data-testid="composer"]').waitForDisplayed();
  const before = JSON.stringify((await project()).timeline);
  // "/" lists what Qassa can do; picking one fills in the words.
  await browser.$('[data-testid="chat-input"]').setValue("/mus");
  await browser.$('[data-testid="slash-music"]').waitForExist({ timeoutMsg: "no / menu" });
  await shot("vibe-slash");
  await browser.$('[data-testid="slash-music"]').click();
  await browser.waitUntil(async () => (await browser.$$('.chat-turn:last-child [data-testid="plan-run"]')).length === 1, { timeout: 20000, timeoutMsg: "no plan for the music" });
  await say("yes");
  await browser.waitUntil(async () => (await project()).timeline.tracks.some((t) => t.name === "Music" && t.clips.length > 0), { timeout: 30000, timeoutMsg: "yes did not run the plan" });
  await browser.$('[data-testid="chat-next"]').waitForExist({ timeout: 20000, timeoutMsg: "no ideas for what is next" });
  await shot("vibe-done");
  await say("undo");
  await browser.waitUntil(async () => JSON.stringify((await project()).timeline) === before, { timeout: 10000, timeoutMsg: "undo in words did nothing" });
  const said = (await browser.$$('[data-testid="chat-said"]')).length;
  assert.ok(said >= 2, `${said} messages`);
  // The side list goes back to the start; the video's chat waits there.
  const name = await text(".project-title");
  await browser.$('[data-testid="side-new"]').click();
  await browser.$("#start-title").waitForDisplayed();
  await browser.$(`.project-card*=${name}`).click();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="chat-said"]')).length === said, { timeout: 15000, timeoutMsg: "the chat was not kept with its video" });
  await browser.$('[data-testid="to-studio"]').click();
});

test("a video from one sentence: the opening chat writes the script and makes it", async () => {
  await browser.$('[data-testid="back"]').click();
  await browser.$("#start-title").waitForDisplayed();
  assert.equal(await text("#start-title"), "What are we making?");
  await shot("vibe-home");
  await say("Make a video about 3 tips for better sleep");
  await browser.$('[data-testid="idea-chat-make"]').waitForExist({ timeout: 10000, timeoutMsg: "no reply to an idea" });
  await browser.$('[data-testid="idea-chat-make"]').click();
  // An everyday subject: Qassa has the points itself and asks nothing.
  await browser.$('[data-testid="script-card"]').waitForExist({ timeout: 30000, timeoutMsg: "no script" });
  const lines = await browser.execute(() => [...document.querySelectorAll('[data-testid="script-line"]')].map((x) => x.value));
  assert.ok(lines.length >= 5 && !lines.some((l) => l.includes("[")), lines.join(" | "));
  // A voice is picked already; free photos go behind the words, after a yes the first time.
  assert.equal(await browser.$('[data-testid="script-voice"]').getAttribute("aria-checked"), "true", "a voice reads it");
  await browser.$('[data-testid="scene-behind-online"]').click();
  await browser.waitUntil(async () => {
    const allow = await browser.$('[data-testid="scene-online-allow"]');
    if (await allow.isExisting()) await allow.click().catch(() => {});
    return (await browser.$$('[data-testid="scene-tile"][data-photo]')).length > 0;
  }, { timeout: 30000, interval: 500, timeoutMsg: "no free photos in the script" });
  await shot("vibe-script");
  // However long the script gets, its button is in sight and not under the message box.
  assert.equal(await browser.execute(() => {
    const b = document.querySelector('[data-testid="vibe-make"]');
    const r = b.getBoundingClientRect();
    return b.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
  }), true, "Make this video is in sight");
  await browser.$('[data-testid="vibe-make"]').click();
  await browser.waitUntil(async () => (await clips()).length > 0, { timeout: 60000, timeoutMsg: "the video was not made" });
  const made = (await project()).timeline.tracks;
  const on = (name) => made.find((t) => t.name === name)?.clips.length ?? 0;
  const seen = JSON.stringify(made.map((t) => [t.name, t.clips.length]));
  assert.ok(on("Photos") > 0, `free photos behind the words: ${seen}`);
  assert.ok(on("Voice-over") >= lines.length, `every line is read aloud: ${seen}`);
  // It starts by itself: a video just made is there to be watched.
  await browser.waitUntil(async () => (await text(".timecode")).match(/0:0[1-9]/), { timeout: 15000, timeoutMsg: "the new video does not play" });
  await browser.$('[data-testid="chat-panel"]').waitForDisplayed();
  await shot("vibe-made");
  // Free photos were allowed for this video; the later tests start with them off, as a new install does.
  await invoke("stock_set", { on: false });
  // It goes on as a chat, even though the last video was edited by hand.
  assert.equal(await browser.execute(() => document.querySelector(".app").dataset.view), "chat");
  await browser.$('[data-testid="to-studio"]').click();
});

test("Arabic switches the whole interface to right-to-left", async () => {
  await browser.$('[data-testid="back"]').click();
  await browser.$("button=العربية").click();
  assert.equal(await browser.execute(() => document.documentElement.dir), "rtl");
  assert.equal(await text("#start-title"), "ماذا نصنع اليوم؟");
  await browser.pause(800);
  await shot("home-arabic");
  await browser.$("button=English").click();
});

test("the first-click test records where people click and scores it", async () => {
  await browser.$(".project-card*=Trip to Muscat").click();
  await browser.waitUntil(async () => (await clips()).length >= 1, { timeout: 15000 });
  await browser.keys(["Control", "Shift", "t"]);
  await browser.$('[data-testid="ct-start"]').click();
  const tasks = [
    ["text", "next-step-go"],
    // A first click on the right job counts too: the tool is one click further.
    ["captions", "job-words"],
    ["make-vertical", "job-edit"],
    ["shorts", "job-edit"],
    ["cut"],
    ["undo"],
    ["export"],
    ["back"],
  ];
  for (let i = 0; i < tasks.length; i++) {
    await browser.$('[data-testid="ct-ask"]').waitForExist();
    // The right place carries words, not only an icon (principle 7).
    const label = await browser.execute((ids) => {
      for (const id of ids) {
        const el = document.querySelector(`[data-testid="${id}"]`);
        if (el && el.getBoundingClientRect().width > 0) return { id, text: el.textContent.trim() };
      }
      return null;
    }, tasks[i]);
    assert.ok(label && label.text.length > 1, `task ${i + 1} has a labelled target: ${JSON.stringify(label)}`);
    // Click there; the clear layer takes the click so nothing changes.
    const wrong = i === 5; // answer one task wrong on purpose
    await browser.execute(
      (id, wrong) => {
        const target = wrong ? document.querySelector(".timecode") : document.querySelector(`[data-testid="${id}"]`);
        const r = target.getBoundingClientRect();
        const layer = document.querySelector('[data-testid="ct-layer"]');
        layer.dispatchEvent(
          new PointerEvent("pointerdown", { bubbles: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 }),
        );
      },
      label.id,
      wrong,
    );
    await browser.waitUntil(async () => {
      const done = await browser.$('[data-testid="click-test-done"]').isExisting();
      const n = await browser.execute(() => document.querySelector('[data-testid="ct-ask"] bdi')?.textContent ?? "");
      return done || !n.startsWith(`${i + 1} /`);
    });
  }
  await browser.$('[data-testid="click-test-done"]').waitForExist();
  assert.match(await text('[data-testid="ct-score"]'), /7 \/ 8/);
  await shot("click-test-done");
  const saved = readdirSync(join(library, "click-tests"));
  assert.equal(saved.length, 1);
  const result = JSON.parse(readFileSync(join(library, "click-tests", saved[0]), "utf8"));
  assert.equal(result.clicks.length, 8);
  assert.equal(result.clicks[5].right, false);
  assert.ok(["make-vertical", "job-edit"].includes(result.clicks[2].target), result.clicks[2].target);
  // Nothing in the video changed during the test: the clicks were only noted.
  assert.equal((await project()).canUndo, false);
  await browser.$('[data-testid="ct-close"]').click();
});

test("Make an ad: product text and photos, questions, a plan, clips, the check and a draft", async () => {
  await browser.$('[data-testid="back"]').click();
  await start("make-ad");
  await browser.$('[data-testid="ad-maker"]').waitForExist();
  const step = () => browser.$('[data-testid="ad-maker"]').getAttribute("data-step");
  const setValue = (sel, value) =>
    browser.execute(
      (sel, value) => {
        const el = document.querySelector(sel);
        const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        Object.getOwnPropertyDescriptor(proto, "value").set.call(el, value);
        el.dispatchEvent(new Event("input", { bubbles: true }));
      },
      sel,
      value,
    );
  const count = async (sel) => (await browser.$$(sel)).length;

  // Product: pasted page text becomes page facts.
  const pasted = "Hydro Bottle 750ml\nSAR 89\n- Keeps drinks cold for 24 hours\n- Leak-proof lid\nA stainless steel bottle that keeps your water cold all day at work.";
  await setValue('[data-testid="ad-paste"]', pasted);
  await browser.$('[data-testid="ad-read-text"]').click();
  await browser.waitUntil(async () => (await count('[data-testid="ad-fact"][data-source="page"]')) >= 3, { timeoutMsg: "the pasted text gave no facts" });
  assert.ok((await text('[data-testid="ad-card"]')).includes("Hydro Bottle 750ml"));
  // Photos are read on this computer (a stand-in here) and marked as photo facts.
  await browser.execute((p) => { window.__qassaPickFiles = () => [p]; }, logo);
  await browser.$('[data-testid="ad-photos"]').click();
  await browser.waitUntil(async () => (await count('[data-testid="ad-fact"][data-source="photo"]')) >= 1, { timeoutMsg: "no photo facts" });
  // Confirm one, remove one, add one of your own.
  const unconfirmedBefore = await count('[data-testid="ad-fact-confirm"]');
  await browser.$('[data-testid="ad-fact-confirm"]').click();
  await browser.waitUntil(async () => (await count('[data-testid="ad-fact-confirm"]')) === unconfirmedBefore - 1);
  const facts = await count('[data-testid="ad-fact"]');
  await browser.$('[data-testid="ad-fact"][data-source="photo"] [data-testid="ad-fact-remove"]').click();
  await browser.waitUntil(async () => (await count('[data-testid="ad-fact"]')) === facts - 1);
  await setValue('[data-testid="ad-new-fact"]', "Fits a car cup holder");
  await browser.$('[data-testid="ad-new-fact"]').click();
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await count('[data-testid="ad-fact"][data-source="user"]')) === 1, { timeoutMsg: "your own fact was not added" });
  await shot("ad-product");

  // Questions: at most five, only what is missing.
  await browser.$('[data-testid="ad-next"]').click();
  await browser.waitUntil(async () => (await step()) === "questions");
  const asked = await browser.execute(() => [...document.querySelectorAll('[data-testid="ad-question"]')].map((q) => q.dataset.question));
  assert.ok(asked.length > 0 && asked.length <= 5, JSON.stringify(asked));
  assert.ok(asked.includes("usedIt") && !asked.includes("name") && !asked.includes("price"), JSON.stringify(asked));
  // Not used yet: the plan stays a first impression.
  await browser.$('[data-question="usedIt"] [data-testid="ad-chip"]:nth-child(2)').click();
  await browser.waitUntil(async () => (await text('[data-question="usedIt"]')).includes("first impression"));
  for (const q of asked.filter((id) => id !== "usedIt")) {
    if (await browser.$(`[data-question="${q}"] [data-testid="ad-other"]`).isExisting() && q === "problem") {
      await setValue(`[data-question="${q}"] [data-testid="ad-other"]`, "warm water at work");
      await browser.$(`[data-question="${q}"] [data-testid="ad-other-ok"]`).click();
    } else {
      await browser.$(`[data-question="${q}"] [data-testid="ad-chip"]`).click();
    }
    await browser.waitUntil(async () => (await count(`[data-question="${q}"] .chip.on`)) > 0 || q === "problem");
  }
  // Made for a brand: the paid partnership reminder shows.
  await browser.$('[data-testid="ad-owner-brand"]').click();
  await browser.$('[data-testid="ad-paid-note"]').waitForExist();
  await shot("ad-questions");

  // Plan: three angles, hooks with "Another hook", a script and shots.
  await browser.$('[data-testid="ad-next"]').click();
  await browser.waitUntil(async () => (await step()) === "plan", { timeoutMsg: "no plan" });
  assert.equal(await count('[data-testid="ad-angle"]'), 3);
  const hooks = await count('[data-testid="ad-hook"]');
  assert.equal(hooks, 5);
  await browser.$('[data-testid="ad-another-hook"]').click();
  await browser.waitUntil(async () => (await count('[data-testid="ad-hook"]')) === hooks + 1, { timeoutMsg: "Another hook added nothing" });
  await browser.$('[data-testid="ad-hook"]').click();
  await browser.$('[data-testid="ad-length-30"]').click();
  assert.ok((await count('[data-testid="ad-beat"]')) >= 3);
  const planText = await text(".ad-page");
  assert.ok(!/\bI've been using\b|\bchanged my life\b/i.test(planText), "first-person results without use");
  await shot("ad-plan");

  // Film: a clip for the first two parts, in order.
  await browser.$('[data-testid="ad-next"]').click();
  await browser.waitUntil(async () => (await step()) === "film");
  const beats = await count('[data-testid="ad-film-beat"]');
  const red = join(work, "red.mp4");
  const blue = join(work, "blue.mp4");
  for (const [i, clip] of [red, blue].entries()) {
    await browser.execute((p) => { window.__qassaPickFiles = () => [p]; }, clip);
    await browser.execute((i) => document.querySelectorAll('[data-testid="ad-add-clip"]')[i].click(), i);
    await browser.waitUntil(async () => (await count('[data-testid="ad-clip"]')) === i + 1);
  }
  await browser.execute(() => delete window.__qassaPickFiles);
  await shot("ad-film");

  // Finish: the check, the paid tag, captions and the versions to export.
  await browser.$('[data-testid="ad-next"]').click();
  await browser.waitUntil(async () => (await step()) === "finish");
  await browser.waitUntil(async () => (await count('[data-testid="ad-issue"], [data-testid="ad-all-clear"]')) > 0, { timeoutMsg: "the Ad check never answered" });
  await browser.$('[data-testid="ad-issue"][data-code="paidTag"]').waitForExist({ timeoutMsg: "no paid tag reminder for brand work" });
  await browser.$('[data-testid="ad-paid-tag"]').click();
  await browser.$('[data-testid="ad-issue"][data-code="paidTag"]').waitForExist({ reverse: true });
  assert.equal(await browser.$('[data-testid="ad-issues"]').getAttribute("data-blocking"), "0");
  assert.equal(await count('[data-testid="ad-caption"]'), 2);
  await browser.waitUntil(async () => (await text('[data-platform="tikTok"] .ad-caption-text')).includes("#ad"), { timeoutMsg: "the brand caption has no #ad" });
  await browser.waitUntil(async () => (await count(".ad-variants li")) === 1);
  await browser.$$('[data-testid="ad-variant-hook"]')[1].click();
  await browser.waitUntil(async () => (await count(".ad-variants li")) === 2, { timeoutMsg: "a second hook did not add a version" });
  assert.match(await text(".ad-variants"), /Hydro.*Hook1_30s_9x16\.mp4/s);
  await shot("ad-finish");

  // The draft: clips in beat order, the hook as a title, a marker per part, one undo.
  await browser.$('[data-testid="ad-draft"]').click();
  await browser.waitUntil(async () => (await clips()).length === 2, { timeout: 15000, timeoutMsg: "the draft has no clips" });
  const tl = (await project()).timeline;
  const used = tl.tracks[0].clips.map((c) => tl.assets[c.asset].path);
  assert.deepEqual(used, [red, blue]);
  assert.equal(tl.titles.length, 1);
  assert.equal(tl.markers.length, beats);
  assert.ok(readdirSync(library).some((f) => f.startsWith("Hydro Bottle")), readdirSync(library).join(", "));
  await shot("ad-draft");
  await invoke("undo", {});
  const undone = (await project()).timeline;
  assert.equal(undone.tracks.flatMap((t) => t.clips).length + (undone.titles?.length ?? 0) + (undone.markers?.length ?? 0), 0, "the draft was more than one undo step");
});

// Script-true captions
test("script-true captions: the script's words, a skipped line found, a new take put in its place", async () => {
  const red = join(work, "red.mp4");
  const blue = join(work, "blue.mp4");
  // The stand-in transcriber hears "word1 word2 word3 um word5 word6" in the red clip.
  const script = "Word1, word2!\nWord3 word5 word6.\nThis line was never said at all.";
  // The teleprompter keeps each take's script beside it.
  const kept = await invoke("script_remember", { path: red, script });
  assert.ok(!kept?.error, kept?.error);
  assert.equal(readFileSync(`${red}.script.txt`, "utf8"), script);
  await browser.$('[data-testid="back"]').click();
  await start("new-video");
  await browser.$('[data-format="vertical"]').click();
  await browser.$(".empty").waitForExist();
  const name = (await text(".project-title")) ?? "My video";
  const imported = await invoke("import_media", { paths: [red] });
  assert.ok(!imported.error, imported.error);
  await browser.$('[data-testid="back"]').click();
  await browser.$(`.project-card*=${name}`).click();
  await browser.waitUntil(async () => (await clips()).length === 1, { timeout: 15000, timeoutMsg: "the take never opened" });
  await tool("captions");
  await browser.$("button=English").click();
  await browser.$('[data-testid="add-captions"]').click();
  await browser.$('[data-testid="add-captions"]').waitForExist({ reverse: true, timeout: 20000, timeoutMsg: "captions never came" });
  await more("captions");
  await browser.$('[data-testid="script-check"]').waitForExist({ timeout: 20000, timeoutMsg: "no Match my script" });
  // The teleprompter's script is filled in already.
  await browser.waitUntil(async () => (await browser.$('[data-testid="script-text"]').getValue()) === script, { timeoutMsg: "the script was not filled in" });
  await browser.$('[data-testid="script-apply"]').click();
  await browser.$('[data-testid="script-problems"]').waitForExist({ timeoutMsg: "no lines to film again" });
  const found = await browser.execute(() => [...document.querySelectorAll('[data-testid="script-line"]')].map((l) => [l.dataset.status, l.innerText.trim()]));
  assert.equal(found.length, 1, JSON.stringify(found));
  assert.equal(found[0][0], "skipped");
  assert.ok(found[0][1].includes("This line was never said at all."));
  const said = (await invoke("caption_lines", {})).map((l) => l.text).join(" ");
  assert.ok(said.startsWith("Word1, word2! Word3"), said);
  assert.ok(said.includes("word6."), said);
  await shot("script-check");
  // Film again: the teleprompter opens with just that line.
  await browser.$('[data-testid="script-refilm"]').click();
  await browser.$('[data-testid="prompter"]').waitForExist();
  assert.equal(await browser.$('[data-testid="prompter-script"]').getValue(), "This line was never said at all.");
  await browser.$('[data-testid="prompter-close"]').click();
  await browser.$('[data-testid="prompter"]').waitForExist({ reverse: true });
  // A new take (here the blue clip) goes in where the line belongs, as one undo step.
  const before = (await project()).timeline;
  const take = before.tracks[0].clips[0].asset;
  const report = await invoke("script_captions", { asset: take, script });
  const skipped = report.lines.find((l) => l.status === "skipped");
  const spliced = await invoke("script_splice", { asset: take, lines: [{ text: skipped.text, from: skipped.from, to: skipped.to }], take: blue });
  assert.ok(!spliced.error, spliced.error);
  const parts = spliced.timeline.tracks[0].clips.map((c) => spliced.timeline.assets[c.asset].path);
  assert.deepEqual(parts, [red, blue, red], JSON.stringify(parts));
  const total = spliced.timeline.tracks[0].clips.reduce((n, c) => n + c.duration, 0) / TICKS;
  assert.ok(Math.abs(total - 6) < 0.2, `4 s take + 2 s new take: ${total}`);
  const newAsset = spliced.timeline.tracks[0].clips[1].asset;
  // The new take gets its own captions (the stand-in hears "word1 word2…", not the line).
  assert.ok(spliced.timeline.transcripts[newAsset]?.words.length > 0, "the new take has no captions");
  assert.equal(spliced.undoLabel, "Re-record lines");
  const undone = await invoke("undo", {});
  assert.equal(undone.timeline.tracks[0].clips.length, 1);
});

// Try two hooks
const setInput = (sel, value) =>
  browser.execute(
    (sel, value) => {
      const el = document.querySelector(sel);
      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, "value").set.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    sel,
    value,
  );
/** The colour of a video's frame at `at` seconds, shrunk to one pixel. */
const pixelAt = (file, at) => [...execFileSync("ffmpeg", ["-v", "error", "-ss", String(at), "-i", file, "-frames:v", "1", "-vf", "scale=1:1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])];

test("try two hooks: two videos that differ only in the opening", async () => {
  const blue = join(work, "blue.mp4");
  const name = await text(".project-title");
  await browser.$("button.primary=Export").click();
  await browser.$('[data-testid="export-pop"]').waitForExist({ timeout: 5000 });
  const files = Number((await browser.$('[data-testid="export-go"]').getText()).match(/\d+/)?.[0] ?? 1);
  await more("export");
  await browser.$('[data-also="hooks"]').click();
  await browser.$('[data-testid="hook-tries"]').waitForExist();
  // Hook A is the video as it is; Hook B has its own words and opens on another clip.
  await setInput('[data-testid="hook-text-1"]', "Wait for the end");
  await browser.execute((p) => { window.__qassaPickFiles = () => [p]; }, blue);
  await browser.$('[data-testid="hook-opening-1"]').click();
  await browser.waitUntil(async () => (await browser.$('[data-testid="hook-opening-1"]').getText()).includes("blue.mp4"));
  await browser.execute(() => delete window.__qassaPickFiles);
  // One more video: Hook A is the video itself, Hook B is the extra one.
  assert.equal(await browser.$('[data-testid="export-go"]').getText(), `Export ${files + 1} files`);
  await shot("hook-tries");
  await browser.$('[data-testid="export-go"]').click();
  // v1.7: the ready-to-post check comes first (unless turned off for this video).
  if (await browser.$('[data-testid="ready-check"]').waitForExist({ timeout: 3000 }).catch(() => false)) await browser.$('[data-testid="ready-export"]').click();
  await browser.$('[data-testid="exported"]').waitForExist({ timeout: 120000 });
  const exports = join(library, "Exports");
  const a = join(exports, `${name} (Hook A).mp4`);
  const b = join(exports, `${name} (Hook B).mp4`);
  assert.ok(existsSync(a) && existsSync(b), readdirSync(exports).join(", "));
  // The openings differ: red against the blue opening clip.
  const [ra, , ba] = pixelAt(a, 0.5);
  const [rb, , bb] = pixelAt(b, 0.5);
  // (A vertical video letterboxes the wide clips, so compare red with blue.)
  assert.ok(ra > ba + 40, `A opens red: ${ra},${ba}`);
  assert.ok(bb > rb + 40, `B opens blue: ${rb},${bb}`);
  // After two seconds they are the same.
  const late = [pixelAt(a, 3), pixelAt(b, 3)];
  assert.ok(late[0].every((v, i) => Math.abs(v - late[1][i]) < 12), JSON.stringify(late));
  const length = (f) => Number(execFileSync("ffprobe", ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", f]).toString());
  assert.ok(Math.abs(length(a) - length(b)) < 0.1);
});

// Post pack folder
test("post pack: a folder with the videos, a caption per app, hashtags and a calendar reminder", async () => {
  const name = await text(".project-title");
  await browser.$('[data-testid="make-post-pack"]').click();
  await browser.$('[data-testid="post-pack"]').waitForExist();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="pack-caption"]')).length === 4, { timeoutMsg: "no captions per platform" });
  // The captions come from what is said (the script's words).
  const tikTok = await browser.$('[data-platform="tikTok"] textarea').getValue();
  assert.ok(tikTok.includes("Word1"), tikTok);
  // Shown first: one caption (the app it was exported for) and the reminder; the rest waits in More options.
  assert.equal(await browser.$('[data-platform="tikTok"] textarea').isDisplayed(), true);
  assert.equal(await browser.$('[data-testid="pack-tags"]').isDisplayed(), false);
  await setInput('[data-testid="pack-when"]', "2030-01-02T18:30");
  await more("postPack");
  await setInput('[data-testid="pack-tags"]', "#Tips #تصوير");
  await browser.execute(() => { window.__qassaNoOpen = true; });
  await shot("post-pack");
  await browser.$('[data-testid="pack-make"]').click();
  await browser.$('[data-testid="pack-done"]').waitForExist({ timeout: 15000, timeoutMsg: "the pack was not made" });
  const folder = join(library, "Exports", `${name} – post pack`);
  const inside = readdirSync(folder);
  for (const f of [`${name} (Hook A).mp4`, `${name} (Hook B).mp4`, "Caption – TikTok.txt", "Caption – Instagram Reels.txt", "Caption – YouTube Shorts.txt", "Caption – YouTube.txt", "Hashtags.txt", "Post reminder.ics"]) {
    assert.ok(inside.includes(f), `${f} in ${inside}`);
  }
  assert.equal(readFileSync(join(folder, "Hashtags.txt"), "utf8"), "#Tips #تصوير");
  assert.ok(readFileSync(join(folder, "Caption – YouTube Shorts.txt"), "utf8").includes("#Shorts"));
  const cal = readFileSync(join(folder, "Post reminder.ics"), "utf8");
  assert.ok(cal.startsWith("BEGIN:VCALENDAR\r\n") && cal.endsWith("END:VCALENDAR\r\n"), cal);
  assert.match(cal, /\r\nDTSTART(;TZID=[^:]+)?:20300102T183000Z?\r\n/);
  assert.match(cal, /\r\nTRIGGER:-PT15M\r\n/);
  assert.match(cal, /\r\nUID:[^\r]+@qassa\.app\r\n/);
  assert.ok(cal.split("\r\n").every((l) => Buffer.byteLength(l) <= 75), "lines folded at 75 octets");
  await browser.$('[data-testid="post-pack"] .ghost').click();
  await browser.$('[data-testid="post-pack"]').waitForExist({ reverse: true });
});

// Make a video from an idea
test("video from an idea: questions, a plan from the person's points, and a text-and-voice draft with no filming", async () => {
  const step = () => browser.$('[data-testid="idea-maker"]').getAttribute("data-step");
  const count = async (sel) => (await browser.$$(sel)).length;
  await browser.$('[data-testid="back"]').click();
  await start("make-from-idea");
  await browser.$('[data-testid="idea-maker"]').waitForExist();
  await setInput('[data-testid="idea-topic"]', "Filming with a phone");
  await browser.$('[data-testid="idea-voice-textOnly"]').click();
  await browser.waitUntil(async () => (await browser.$('[data-testid="idea-voice-textOnly"]').getAttribute("aria-pressed")) === "true");
  await shot("idea-start");

  // Questions: only what is missing, the points in the person's own words.
  await browser.$('[data-testid="idea-next"]').click();
  await browser.waitUntil(async () => (await step()) === "questions");
  const asked = await browser.execute(() => [...document.querySelectorAll('[data-testid="idea-question"]')].map((q) => q.dataset.question));
  assert.ok(asked.length <= 5 && asked.includes("points") && !asked.includes("topic"), JSON.stringify(asked));
  await browser.$('[data-question="goal"] [data-testid="idea-chip"]:nth-child(2)').click();
  await browser.waitUntil(async () => (await count('[data-question="goal"] .chip.on')) === 1);
  for (const q of ["audience", "ending"]) {
    if (!asked.includes(q)) continue;
    await browser.$(`[data-question="${q}"] [data-testid="idea-chip"]`).click();
    await browser.waitUntil(async () => (await count(`[data-question="${q}"] .chip.on`)) === 1);
  }
  await setInput('[data-testid="idea-points"]', "Face the window\nHold the phone with two hands\nClean the lens first");
  await shot("idea-questions");

  // Plan: three angles, 15/30/60 s scripts, five hooks, built from those points.
  await browser.$('[data-testid="idea-next"]').click();
  await browser.waitUntil(async () => (await step()) === "plan", { timeoutMsg: "no plan" });
  assert.equal(await count('[data-testid="idea-angle"]'), 3);
  assert.equal(await count('[data-testid="idea-hook"]'), 5);
  for (const s of [15, 30, 60]) assert.ok(await browser.$(`[data-testid="idea-length-${s}"]`).isExisting(), `${s} s script`);
  await browser.$('[data-testid="idea-length-15"]').click();
  const planText = await text(".ad-page");
  assert.ok(planText.includes("Face the window"), planText);
  assert.ok(!/\bmy followers\b|\bchanged my life\b|\bI tried\b/i.test(planText), "no made-up experience");
  await shot("idea-plan");

  // A part left to fill in stops the draft until it is fixed.
  await setInput('[data-testid="idea-beat"]:last-child textarea', "Follow for [your next tip]");
  await browser.$('[data-testid="idea-next"]').click();
  await browser.waitUntil(async () => (await step()) === "make");
  await browser.$('[data-testid="idea-issue"][data-code="fillIn"]').waitForExist({ timeoutMsg: "a [ ] part was not flagged" });
  assert.equal(await browser.$('[data-testid="idea-draft"]').isEnabled(), false);
  await browser.$('[data-testid="idea-back"]').click();
  await setInput('[data-testid="idea-beat"]:last-child textarea', "Follow for more phone tips");
  await browser.$('[data-testid="idea-next"]').click();
  await browser.waitUntil(
    async () => (await browser.$('[data-testid="idea-issues"]').getAttribute("data-blocking")) === "0" && (await count('[data-testid="idea-issue"][data-code="fillIn"]')) === 0 && !(await text('[data-testid="idea-issues"]')).includes("Checking"),
    { timeoutMsg: "the check still blocks" },
  );

  // No filming: cards on a background, read by a voice on this computer.
  assert.equal(await browser.$('[data-testid="idea-way-text"]').getAttribute("aria-checked"), "true");
  await browser.waitUntil(async () => (await count('[data-testid="idea-tts-voice"]')) > 0, { timeoutMsg: "no voices offered" });
  await browser.$('[data-testid="idea-tts-voice"]').click();
  await browser.$$('[data-testid="idea-bg"]')[1].click();
  const cards = await count('[data-testid="idea-card"]');
  assert.ok(cards >= 3, `${cards} cards`);
  await shot("idea-make");
  await browser.$('[data-testid="idea-draft"]').click();
  await browser.waitUntil(async () => (await browser.$('[data-testid="idea-maker"]').isExisting()) === false, { timeout: 60000, timeoutMsg: "the draft was not made" });
  const snap = await project();
  const tl = snap.timeline;
  const pictures = tl.tracks.find((t) => t.kind === "video" && t.clips.length > 0);
  const voices = tl.tracks.find((t) => t.name === "Voice-over");
  assert.ok(pictures && voices, JSON.stringify(tl.tracks.map((t) => t.name)));
  assert.equal(pictures.clips.length, cards, "a card picture per part");
  assert.ok(pictures.clips.every((c) => tl.assets[c.asset].kind === "image"));
  assert.equal(voices.clips.length, cards, "each card read aloud");
  assert.equal(tl.titles.length, cards);
  assert.ok(tl.titles.every((x) => x.look === "card"), "big words on every card");
  assert.equal(tl.markers.length, cards);
  // Each voice starts with its card.
  assert.deepEqual(voices.clips.map((c) => c.start), pictures.clips.map((c) => c.start));
  assert.equal(snap.undoLabel, "Idea draft");
  assert.ok(readdirSync(library).some((f) => f.startsWith("Filming with a phone")), readdirSync(library).join(", "));
  await shot("idea-draft");
  const undone = await invoke("undo", {});
  assert.equal(undone.timeline.tracks.flatMap((t) => t.clips).length + (undone.timeline.titles?.length ?? 0) + (undone.timeline.markers?.length ?? 0), 0, "the draft was more than one undo step");
});

test("a series: a new episode has the opening, ending, look, captions and the next number", async () => {
  const tl = async () => (await project()).timeline;
  await browser.$('[data-testid="back"]').click();
  // A series is set up and continued from one place: "New episode" on Home.
  await start("new-episode");
  await browser.$('[data-testid="series-add"]').click();
  await setInput('[data-testid="series-name"]', "Kitchen stories");
  await browser.execute((p) => { window.__qassaPickFile = () => p; }, join(work, "red.mp4"));
  await browser.$('[data-testid="series-intro"] [data-part="file"]').click();
  await browser.execute(() => { delete window.__qassaPickFile; });
  await browser.$('[data-testid="series-outro"] [data-part^="outro-"]').waitForExist({ timeoutMsg: "no ending cards" });
  await browser.$('[data-testid="series-outro"] [data-part^="outro-"]').click();
  await more("series");
  await browser.$('[data-series-look="warm"]').click();
  await browser.$('[data-series-captions="vlog"]').click();
  await setInput('[data-testid="series-next"]', "3");
  await shot("series-form");
  await browser.$('[data-testid="series-save"]').click();
  await browser.waitUntil(async () => (await text('[data-testid="series-row"]'))?.includes("Next: Episode 3"), { timeoutMsg: "the series was not saved" });

  // The number goes up by itself; the person can change it.
  await browser.$('[data-testid="series-new-episode"]').click();
  assert.equal(await browser.$('[data-testid="episode-number"]').getValue(), "3");
  assert.equal(await browser.$('[data-testid="episode-title"]').getValue(), "Episode 3");
  await setInput('[data-testid="episode-number"]', "4");
  await browser.waitUntil(async () => (await browser.$('[data-testid="episode-title"]').getValue()) === "Episode 4");
  await shot("series-episode");
  await browser.$('[data-testid="episode-make"]').click();
  await browser.$('[data-testid="series-modal"]').waitForExist({ reverse: true, timeout: 20000 });
  let t = await tl();
  assert.equal(t.episode.number, 4);
  assert.equal(t.episode.look.preset, "warm");
  assert.equal(t.captions.look, "yellow", "the series' caption style");
  const intro = t.tracks[0].clips[0];
  assert.equal(Math.round(intro.duration / TICKS), 4, "the opening clip comes first");
  assert.equal(t.titles[0].text, "Episode 4");
  assert.equal(t.titles[0].start, intro.duration, "the title shows once the opening is over");
  const ending = t.overlays.find((o) => o.id === t.episode.outro);
  assert.ok(ending?.item.startsWith("outro-"), JSON.stringify(t.overlays));
  assert.ok(readdirSync(library).some((f) => f.startsWith("Kitchen stories - Episode 4")), readdirSync(library).join(", "));
  await shot("series-new-episode");

  // Clips added get the series' look and the ending card moves to the new end.
  const imported = await invoke("import_media", { paths: [join(work, "blue.mp4")] });
  assert.ok(!imported.error, imported.error);
  t = await tl();
  assert.equal(t.tracks[0].clips[1].look?.preset, "warm");
  const end = Math.max(...t.tracks.flatMap((tr) => tr.clips.map((c) => c.start + c.duration)));
  const moved = t.overlays.find((o) => o.id === t.episode.outro);
  assert.equal(moved.start + moved.duration, end);

  // Next time it is episode 5; in Arabic the words and digits are Arabic.
  await browser.$('[data-testid="back"]').click();
  await start("new-episode");
  await browser.waitUntil(async () => (await text('[data-testid="series-row"]'))?.includes("Next: Episode 5"), { timeoutMsg: "the count did not go up" });
  await browser.$('[data-testid="series-edit"]').click();
  await more("series");
  await browser.$('[data-series-lang="ar"]').click();
  await browser.$('[data-testid="series-save"]').click();
  await browser.$('[data-testid="series-new-episode"]').waitForExist();
  await browser.$('[data-testid="series-new-episode"]').click();
  assert.equal(await browser.$('[data-testid="episode-title"]').getValue(), "الحلقة ٥");
  await browser.$('[data-testid="episode-make"]').click();
  await browser.$('[data-testid="series-modal"]').waitForExist({ reverse: true, timeout: 20000 });
  t = await tl();
  assert.equal(t.titles[0].text, "الحلقة ٥");
  assert.equal(t.episode.number, 5);
});

// Coming up
test("coming up: the next days to post about for the country, a calendar reminder, and a video idea for one", async () => {
  const moments = () => browser.execute(() => [...document.querySelectorAll('[data-testid="coming-moment"]')].map((m) => m.dataset.moment));
  // A fixed "today", so the list is the same on every run.
  await browser.execute(() => { window.__qassaToday = "2030-01-20"; window.__qassaNoOpen = true; });
  await browser.$('[data-testid="back"]').click();
  await start("home-coming");
  await browser.$('[data-testid="coming-up"]').waitForExist();
  await more("coming");
  await browser.$('[data-testid="coming-region"]').selectByAttribute("value", "kw");
  await browser.waitUntil(async () => (await browser.$('[data-testid="coming-up"]').getAttribute("data-region")) === "kw", { timeoutMsg: "the country did not change" });
  // The last ten nights and Eid (expected, by the moon), Valentine's, then Kuwait's national days.
  assert.deepEqual(await moments(), ["lastTen", "eidFitr", "valentine", "kwNational"]);
  const left = await browser.execute(() => [...document.querySelectorAll('[data-testid="coming-left"]')].map((m) => m.innerText.trim()));
  assert.deepEqual(left, ["In 6 days", "In 16 days", "In 25 days", "In 36 days"]);
  assert.ok(await browser.$('[data-moment="eidFitr"] [data-testid="coming-expected"]').isExisting(), "a Hijri day is not marked expected");
  assert.equal(await browser.$('[data-moment="valentine"] [data-testid="coming-expected"]').isExisting(), false);
  // Without Ramadan and Eid, the next days move up.
  await browser.$('[data-testid="coming-group-islamic"]').click();
  await browser.waitUntil(async () => (await moments())[0] === "valentine", { timeoutMsg: "Ramadan and Eid did not turn off" });
  await browser.$('[data-testid="coming-group-islamic"]').click();
  await browser.waitUntil(async () => (await moments())[0] === "lastTen");
  // The choice is kept for next time.
  const saved = await browser.execute(() => JSON.parse(localStorage.getItem("qassa.coming")));
  assert.equal(saved.region, "kw");
  await shot("coming-up");

  // Remind me: a calendar file for 10 am a week before.
  await browser.$('[data-moment="eidFitr"] [data-testid="coming-remind"]').click();
  await browser.$('[data-testid="coming-reminded"]').waitForExist({ timeoutMsg: "no reminder saved" });
  const cal = readFileSync(join(library, "Reminders", "Eid al-Fitr.ics"), "utf8");
  assert.ok(cal.startsWith("BEGIN:VCALENDAR\r\n") && cal.endsWith("END:VCALENDAR\r\n"), cal);
  assert.match(cal, /\r\nDTSTART(;TZID=[^:]+)?:20300129T100000Z?\r\n/);
  assert.match(cal, /\r\nSUMMARY:Make a video for Eid al-Fitr\r\n/);
  assert.match(cal.replaceAll("\r\n ", ""), /depends on the moon/, "the reminder says the date depends on the moon");

  // In Arabic, the expected date says so.
  await browser.$('[data-testid="coming-close"]').click();
  await browser.$("button=العربية").click();
  await start("home-coming");
  await browser.waitUntil(async () => (await text('[data-moment="eidFitr"] [data-testid="coming-expected"]')) === "متوقع", { timeoutMsg: "no Arabic expected mark" });
  await browser.pause(400);
  await shot("coming-up-arabic");
  await browser.$('[data-testid="coming-close"]').click();
  await browser.$("button=English").click();
  await start("home-coming");

  // Make a video for this: the idea maker, with the day as the idea.
  await browser.$('[data-moment="kwNational"] [data-testid="coming-make"]').click();
  await browser.$('[data-testid="idea-maker"]').waitForExist();
  assert.equal(await browser.$('[data-testid="idea-topic"]').getValue(), "A video for Kuwait National and Liberation Days");
  await shot("coming-idea");
  await browser.$('[data-testid="idea-close"]').click();
  await browser.$('[data-testid="idea-maker"]').waitForExist({ reverse: true });
  // The plain button still starts with an empty idea.
  await start("make-from-idea");
  assert.equal(await browser.$('[data-testid="idea-topic"]').getValue(), "");
  await browser.$('[data-testid="idea-close"]').click();
  await browser.execute(() => { delete window.__qassaToday; });
});

// v1.9 "Your voice": made only after the person says, with a fresh code,
// that they agree; then read a script; then offered wherever text is read aloud.
// To the start screen, from the editor or from Home itself.
async function toHome() {
  const back = await browser.$('[data-testid="back"]');
  if (await back.isExisting()) await back.click();
  await browser.$('[data-testid="home-settings"]').waitForExist({ timeoutMsg: "not on the start screen" });
}
async function makeVoice({ other, otherReader = false }) {
  await home("home-voice");
  await browser.$('[data-testid="your-voice"]').waitForExist({ timeoutMsg: "no Your voice window" });
  await browser.$(`[data-testid="${other ? "voice-make-other" : "voice-make"}"]`).click();
  await browser.$('[data-testid="voice-maker"][data-step="name"]').waitForExist({ timeoutMsg: "the voice maker did not ask for a name" });
  await setInput('[data-testid="voice-speaker"]', other ? "Huda" : "Sara");
  if (other) await setInput('[data-testid="voice-owner"]', "Sara");
  await browser.$('[data-testid="voice-lang-en"]').click();
  await browser.$('[data-testid="voice-consent-start"]').click();
  await browser.$('[data-testid="voice-maker"][data-step="consent"]').waitForExist({ timeoutMsg: "no consent step" });
  const code = (await text('[data-testid="consent-code"]')).replace(/\s/g, "");
  assert.match(code, /^\d{4}$/, "a four-digit code to say");
  const sentence = await text('[data-testid="consent-sentence"]');
  assert.ok(sentence.includes(other ? "Huda" : "Sara"), sentence);
  // Another person's consent names who may use the voice, too.
  if (other) assert.ok(sentence.includes("Sara"), sentence);
  await shot(other ? "voice-consent-other" : "voice-consent");
  // The microphone needs at least two seconds of the sentence.
  await browser.pause(2500);
  await browser.$('[data-testid="consent-done"]').click();
  await browser.$('[data-testid="voice-maker"][data-step="reading"]').waitForExist({ timeout: 15000, timeoutMsg: "the consent was not accepted" });
  if (otherReader) {
    // Someone else reads (the stand-in microphone hums higher): refused, and
    // the consent still holds, so the right person can read again.
    await testSwitch("QASSA_FAKE_MIC_HZ", "440");
    await browser.$('[data-testid="reading-start"]').click();
    await browser.$('[data-testid="reading-meter"]').waitForExist({ timeoutMsg: "the reading is not recording" });
    await browser.pause(1500);
    await browser.$('[data-testid="reading-done"]').click();
    await browser.waitUntil(async () => (await text(".toast-error"))?.includes("doesn't sound like the person who agreed"), {
      timeout: 20000,
      timeoutMsg: "a reading by someone else was not refused",
    });
    await shot("voice-other-reader");
    await testSwitch("QASSA_FAKE_MIC_HZ");
    await browser.$('[data-testid="voice-maker"][data-step="reading"]').waitForExist({ timeoutMsg: "not back at the reading" });
  }
  await browser.$('[data-testid="reading-start"]').click();
  await browser.$('[data-testid="reading-meter"]').waitForExist({ timeoutMsg: "the reading is not recording" });
  await browser.pause(1500);
  await shot("voice-reading");
  await browser.$('[data-testid="reading-done"]').click();
  await browser.$('[data-testid="voice-made"]').waitForExist({ timeout: 20000, timeoutMsg: "the voice was not made" });
  await browser.$('[data-testid="voice-maker-close"]').click();
  await browser.$('[data-testid="voice-list"]').waitForExist();
}

test("your voice: a consent with a code, a reading, then read in my voice, marked as AI", async () => {
  await toHome();
  // The stand-in listener hears the sentence as shown, code and all.
  await makeVoice({ other: false });
  const state = await invoke("voice_profiles", {});
  assert.equal(state.profiles.length, 1);
  assert.equal(state.profiles[0].own, true);
  assert.equal(state.profiles[0].canRead, true);
  assert.equal(state.sync, false, "kept on this computer unless asked");
  await shot("your-voice");
  await browser.$('[data-testid="your-voice-close"]').click();

  // Read in my voice, in the editor: one undo step, marked as made by AI.
  const card = await browser.$(".project-card*=red");
  await card.waitForExist({ timeout: 10000 });
  await card.click();
  await browser.waitUntil(async () => (await clips()).length >= 2, { timeout: 10000 });
  const before = Object.keys((await project()).timeline.aiMade ?? {}).length;
  await browser.keys("t");
  await browser.$('[data-testid="speak-modal"]').waitForExist({ timeoutMsg: "no read-aloud window" });
  await browser.$('[data-testid="speak-mine"] .chip').waitForExist({ timeoutMsg: "read aloud does not offer my voice" });
  await setInput('[data-testid="speak-text"]', "Welcome back to my kitchen");
  await browser.$('[data-testid="speak-mine"] .chip').click();
  assert.ok((await text('[data-testid="speak-licence"]')).includes("AI"));
  await shot("read-in-my-voice");
  await browser.$('[data-testid="speak-add"]').click();
  await browser.$('[data-testid="speak-modal"]').waitForExist({ reverse: true, timeout: 15000, timeoutMsg: "read-aloud window stayed open" });
  const marks = Object.values((await project()).timeline.aiMade ?? {});
  assert.equal(marks.length, before + 1, "the copied voice's clip is marked");
  assert.equal(marks.at(-1).kind, "clonedVoice");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo reading aloud");
  // The ready-to-post check asks for the AI label because of the mark.
  const report = await invoke("post_check", { whereTo: "tiktok" });
  const label = report.items.find((i) => i.code === "aiLabel");
  assert.equal(label.ok, false);
  assert.equal(label.reason, "aiVoice");
  // Undo takes the clip and its mark away together.
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => Object.keys((await project()).timeline.aiMade ?? {}).length === before, { timeoutMsg: "undo left the AI mark" });
});

test("word notes: how to say a word, tried and kept", async () => {
  await toHome();
  await home("home-voice");
  await more("voice");
  await setInput('[data-testid="note-written"]', "Qassa");
  await setInput('[data-testid="note-say"]', "Kassa");
  await browser.$('[data-testid="notes-save"]').click();
  await browser.waitUntil(async () => (await invoke("voice_profiles", {})).notes.length === 1, { timeoutMsg: "the note was not kept" });
  await setInput('[data-testid="notes-try-text"]', "I love qassa, and Qassa's captions");
  await browser.$('[data-testid="notes-try"]').click();
  await browser.waitUntil(async () => (await text('[data-testid="notes-tried"]'))?.includes("I love Kassa"), { timeoutMsg: "the note was not used" });
  await shot("word-notes");
  // Keeping voices on other computers is off until turned on, and can be turned off again.
  await browser.$('[data-testid="voice-sync"]').click();
  await browser.waitUntil(async () => (await invoke("voice_profiles", {})).sync === true);
  await browser.$('[data-testid="voice-sync"]').click();
  await browser.waitUntil(async () => (await invoke("voice_profiles", {})).sync === false);
  await browser.$('[data-testid="your-voice-close"]').click();
});

test("fix one word: say it again, or use my voice, each one undo step", async () => {
  await toHome();
  const card = await browser.$(".project-card*=red");
  await card.waitForExist({ timeout: 10000 });
  await card.click();
  await browser.waitUntil(async () => (await clips()).length >= 2, { timeout: 10000 });
  await tool("text");
  const words = () => browser.$$('[data-testid="text-doc"] .tw');
  await browser.waitUntil(async () => (await words()).length > 2, { timeout: 10000, timeoutMsg: "no words to fix" });
  const press = (i) =>
    browser.execute((i) => document.querySelectorAll('[data-testid="text-doc"] .tw')[i].dispatchEvent(new MouseEvent("mousedown", { bubbles: true })), i);
  const fixes = async () => (await project()).timeline.tracks.find((t) => t.name.startsWith("Word fixes"))?.clips.length ?? 0;

  // Say it again: the microphone (a hum here) takes the word's place.
  await press(1);
  await browser.$('[data-testid="fix-word-open"]').click();
  await browser.$('[data-testid="fix-word"]').waitForExist();
  await setInput('[data-testid="fix-word-text"]', "bread");
  await browser.$('[data-testid="fix-word-say"]').click();
  await browser.pause(900);
  await shot("fix-word");
  await browser.$('[data-testid="fix-word-say"]').click();
  await browser.waitUntil(async () => (await fixes()) === 1, { timeout: 15000, timeoutMsg: "the word was not fixed" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo fixing a word");
  await browser.waitUntil(async () => (await text('[data-testid="text-doc"]'))?.includes("bread"), { timeoutMsg: "the text does not show the new word" });

  // Use my voice: the copy says it, and the patch is marked as AI.
  await press(3);
  await browser.$('[data-testid="fix-word-open"]').click();
  await browser.$('[data-testid="fix-word-mine"]').waitForExist({ timeoutMsg: "no Use my voice" });
  await setInput('[data-testid="fix-word-text"]', "butter");
  await browser.$('[data-testid="fix-word-mine"]').click();
  await browser.waitUntil(async () => (await fixes()) === 2, { timeout: 20000, timeoutMsg: "my voice did not fix the word" });
  assert.ok(Object.values((await project()).timeline.aiMade ?? {}).some((m) => m.kind === "clonedVoice"));

  // One undo each.
  await browser.keys(["Control", "z"]);
  await browser.waitUntil(async () => (await fixes()) === 1, { timeoutMsg: "undo did not take my voice's fix away" });
  await browser.keys(["Control", "z"]);
  await browser.waitUntil(async () => (await fixes()) === 0, { timeoutMsg: "undo did not take the fix away" });
  await tool("text");
});

test("change voice: my reading in another person's consented voice, and deleting a voice", async () => {
  await toHome();
  await makeVoice({ other: true, otherReader: true });
  const state = await invoke("voice_profiles", {});
  const huda = state.profiles.find((p) => !p.own);
  assert.ok(huda?.canChange, JSON.stringify(state.profiles));
  await browser.$('[data-testid="your-voice-close"]').click();

  const card = await browser.$(".project-card*=red");
  await card.waitForExist({ timeout: 10000 });
  await card.click();
  await browser.waitUntil(async () => (await clips()).length >= 2, { timeout: 10000 });
  await (await clips())[0].click();
  await tool("changeVoice");
  await browser.$('[data-testid="change-voice"]').waitForExist({ timeoutMsg: "no Change voice window" });
  // Only the voice someone agreed to share is offered, not my own.
  assert.equal((await browser.$$('[data-testid="change-voice-pick"]')).length, 1);
  await shot("change-voice");
  await browser.$('[data-testid="change-voice-go"]').click();
  await browser.$('[data-testid="change-voice"]').waitForExist({ reverse: true, timeout: 20000, timeoutMsg: "the voice was not changed" });
  const tl = (await project()).timeline;
  assert.ok(Object.values(tl.aiMade ?? {}).some((m) => m.kind === "convertedVoice" && m.voice === huda.name));
  assert.equal(tl.tracks[0].clips[0].volume, 0, "the clip's own sound is off");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo changing the voice");
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => !Object.values((await project()).timeline.aiMade ?? {}).some((m) => m.kind === "convertedVoice"), { timeoutMsg: "undo left the change" });

  // A voice can be deleted for good.
  await browser.$('[data-testid="back"]').click();
  await home("home-voice");
  const row = await browser.$(`[data-voice="${huda.id}"]`);
  await row.$('[data-testid="voice-delete"]').click();
  await row.$('[data-testid="voice-delete-yes"]').click();
  await browser.waitUntil(async () => (await invoke("voice_profiles", {})).profiles.every((p) => p.id !== huda.id), { timeoutMsg: "the voice was not deleted" });
  await browser.$('[data-testid="your-voice-close"]').click();
});

// v1.10 "Your presenter": an optional pack, offered only after the device
// check says this computer can run it; faces that agreed on camera; lips
// matched to new words only on those faces, marked as AI.
test("your presenter: the device check, the size, then set up and remove the pack", async () => {
  await toHome();
  await home("home-presenter");
  await browser.$('[data-testid="your-presenter"]').waitForExist({ timeoutMsg: "no Your presenter window" });
  const pack = () => browser.$('[data-testid="presenter-pack"]');
  await (await pack()).waitForExist({ timeoutMsg: "no pack section" });
  assert.equal(await (await pack()).getAttribute("data-installed"), "0");
  // What this computer can do and how long it takes, before any download.
  const verdict = await text('[data-testid="presenter-verdict"]');
  assert.ok(verdict.includes("can do it") && verdict.includes("min"), verdict);
  assert.equal(await browser.$('[data-testid="presenter-add"]').isEnabled(), false, "no faces before the pack");
  await browser.$('[data-testid="presenter-install"]').click();
  const ask = await text('[data-testid="presenter-install-ask"]');
  assert.match(ask, /downloads .*GB.* uses .*GB/, ask);
  await shot("presenter-pack");
  await browser.$('[data-testid="presenter-install-yes"]').click();
  await browser.$('[data-testid="presenter-progress"]').waitForExist({ timeoutMsg: "no progress while setting up" });
  await browser.waitUntil(async () => (await (await pack()).getAttribute("data-installed")) === "1", { timeout: 20000, timeoutMsg: "the pack was not set up" });
  assert.equal((await invoke("presenter_state", {})).pack.installed, true);
  // Removed from More options, then set up again for the next test.
  await more("presenter");
  await browser.$('[data-testid="presenter-remove"]').click();
  await browser.$('[data-testid="presenter-remove-yes"]').click();
  await browser.waitUntil(async () => (await (await pack()).getAttribute("data-installed")) === "0", { timeoutMsg: "the pack was not removed" });
  assert.equal((await invoke("presenter_state", {})).pack.installed, false);
  await browser.$('[data-testid="presenter-install"]').click();
  await browser.$('[data-testid="presenter-install-yes"]').click();
  await browser.waitUntil(async () => (await (await pack()).getAttribute("data-installed")) === "1", { timeout: 20000, timeoutMsg: "the pack was not set up again" });
  await browser.$('[data-testid="presenter-close"]').click();
});

async function openRed() {
  const card = await browser.$(".project-card*=red");
  await card.waitForExist({ timeout: 10000 });
  await card.click();
  await browser.waitUntil(async () => (await clips()).length >= 2, { timeout: 10000 });
}
async function lipSyncOn(clipId) {
  await browser.$(`[data-clip-id="${clipId}"]`).click();
  await tool("lipSync");
  await browser.$('[data-testid="lip-sync"]').waitForExist({ timeoutMsg: "no Match lips window" });
}
const lipMarks = async () => Object.values((await project()).timeline.aiMade ?? {}).filter((m) => m.kind === "lipSync" || m.kind === "talkingPhoto");

test("match lips: a face that agreed on camera, new words recorded, one undo step marked as AI", async () => {
  await toHome();
  await home("home-presenter");
  await browser.$('[data-testid="presenter-add"]').click();
  await browser.$('[data-testid="face-consent"][data-step="name"]').waitForExist({ timeoutMsg: "no name step" });
  await setInput('[data-testid="presenter-speaker"]', "Sara");
  // Someone else will use the face: the sentence names them. And a face
  // whose mouth never moves (a photo held up) is refused.
  await more("face-owner");
  await setInput('[data-testid="presenter-owner"]', "Huda");
  await browser.$('[data-testid="presenter-lang-en"]').click();
  await browser.$('[data-testid="presenter-consent-start"]').click();
  await browser.$('[data-testid="face-consent"][data-step="consent"]').waitForExist({ timeoutMsg: "no consent step" });
  const forHuda = await text('[data-testid="presenter-sentence"]');
  assert.ok(forHuda.includes("Sara") && forHuda.includes("Huda"), forHuda);
  await testSwitch("QASSA_FAKE_TAKE", "still");
  await browser.$('[data-testid="presenter-said-it"]').click();
  await browser.waitUntil(async () => (await text('[data-testid="face-consent-problem"]'))?.includes("hardly moved"), {
    timeout: 20000,
    timeoutMsg: "a face that never moved was not refused",
  });
  await shot("presenter-still-face");
  await testSwitch("QASSA_FAKE_TAKE");
  assert.equal((await invoke("presenter_state", {})).people.length, 0, "nobody was added");
  await setInput('[data-testid="presenter-owner"]', "");
  await browser.$('[data-testid="presenter-lang-en"]').click();
  await browser.$('[data-testid="presenter-consent-start"]').click();
  await browser.$('[data-testid="face-consent"][data-step="consent"]').waitForExist({ timeoutMsg: "no consent step" });
  const code = (await text('[data-testid="presenter-code"]')).replace(/\s/g, "");
  assert.match(code, /^\d{4}$/, "a four-digit code to say");
  const sentence = await text('[data-testid="presenter-sentence"]');
  assert.ok(sentence.includes("Sara") && sentence.includes("lips"), sentence);
  await shot("presenter-consent");
  await browser.$('[data-testid="presenter-said-it"]').click();
  await browser.$('[data-testid="presenter-added"]').waitForExist({ timeout: 20000, timeoutMsg: "the face was not added" });
  await browser.$('[data-testid="face-consent-close"]').click();
  await browser.waitUntil(async () => (await browser.$$("[data-person]")).length === 1, { timeoutMsg: "the face is not listed" });
  await shot("your-presenter");
  await browser.$('[data-testid="presenter-close"]').click();

  // The red clip is Sara (the stand-in take is red): her lips follow a recording.
  await openRed();
  const red = (await project()).timeline.tracks[0].clips[0];
  const blue = (await project()).timeline.tracks[0].clips[1];
  const before = (await lipMarks()).length;
  await lipSyncOn(red.id);
  await browser.$('[data-testid="lip-sync-source-record"]').click();
  // The AI tag waits behind More options (on by default, nothing to touch).
  await more("lip-sync");
  assert.equal(await browser.$('[data-testid="lip-sync-tag"]').isSelected(), true, "the AI tag is on by default");
  await browser.$('[data-testid="lip-sync-record"]').click();
  await browser.pause(1500);
  await shot("match-lips");
  await browser.$('[data-testid="lip-sync-go"]').click();
  await browser.$('[data-testid="lip-sync"]').waitForExist({ reverse: true, timeout: 30000, timeoutMsg: "the lips were not matched" });
  const tl = (await project()).timeline;
  const marks = await lipMarks();
  assert.equal(marks.length, before + 1, "the moved picture is marked");
  assert.equal(marks.at(-1).kind, "lipSync");
  assert.equal(marks.at(-1).voice, "Sara");
  const lips = tl.tracks.find((t) => t.name === "Lip sync");
  assert.ok(lips?.clips.length === 1, JSON.stringify(tl.tracks.map((t) => t.name)));
  assert.ok(JSON.stringify(tl).includes("Made with AI"), "the AI tag is on the video");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo matching lips");
  const report = await invoke("post_check", { whereTo: "tiktok" });
  const label = report.items.find((i) => i.code === "aiLabel");
  assert.equal(label.ok, false);
  assert.equal(label.reason, "aiFace");
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => (await lipMarks()).length === before, { timeoutMsg: "undo left the AI mark" });
  assert.ok(!(await project()).timeline.tracks.some((t) => t.name === "Lip sync" && t.clips.length), "undo took the picture away");

  // The blue clip is someone else: refused, nothing changes.
  await lipSyncOn(blue.id);
  await browser.$('[data-testid="lip-sync-source-record"]').click();
  await browser.$('[data-testid="lip-sync-record"]').click();
  await browser.pause(1000);
  await browser.$('[data-testid="lip-sync-go"]').click();
  await browser.waitUntil(async () => (await text(".toast-error"))?.includes("isn't the person"), { timeout: 20000, timeoutMsg: "another face was not refused" });
  await shot("match-lips-refused");
  assert.equal((await lipMarks()).length, before);
  await browser.$('[data-testid="lip-sync"] .modal-row .ghost').click();
  await browser.$('[data-testid="lip-sync"]').waitForExist({ reverse: true });
});

test("talking photo: off until turned on, then a photo of a face that agreed talks", async () => {
  const photo = join(work, "red-face.png");
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=red:size=360x640", "-frames:v", "1", photo]);
  await toHome();
  await openRed();
  const imported = await invoke("import_media", { paths: [photo] });
  assert.ok(!imported.error, imported.error);
  // Imported behind the editor's back: open the project again to see it.
  await browser.$('[data-testid="back"]').click();
  await openRed();
  const tl = (await project()).timeline;
  const still = tl.tracks.flatMap((t) => t.clips).find((c) => tl.assets[c.asset]?.kind === "image");
  assert.ok(still, "the photo is on the timeline");
  await browser.waitUntil(async () => browser.$(`[data-clip-id="${still.id}"]`).isExisting(), { timeoutMsg: "no photo clip" });
  // Off by default: the window says so and offers nothing.
  await lipSyncOn(still.id);
  assert.ok((await text('[data-testid="lip-sync"]')).includes("Talking photos are off"));
  await browser.$('[data-testid="lip-sync-source-record"]').click();
  assert.equal(await browser.$('[data-testid="lip-sync-record"]').isEnabled(), false);
  await browser.$('[data-testid="lip-sync"] .modal-row .ghost').click();

  // Turned on in Your presenter's More options (this stand-in card is strong enough).
  await browser.$('[data-testid="back"]').click();
  await home("home-presenter");
  await more("presenter");
  await browser.$('[data-testid="presenter-photo"]').click();
  await browser.waitUntil(async () => (await invoke("presenter_state", {})).photo === true, { timeoutMsg: "talking photos did not turn on" });
  await shot("presenter-photo");
  await browser.$('[data-testid="presenter-close"]').click();

  await openRed();
  const before = (await lipMarks()).length;
  await lipSyncOn(still.id);
  await browser.$('[data-testid="lip-sync-source-record"]').click();
  await browser.$('[data-testid="lip-sync-record"]').click();
  await browser.pause(1200);
  await browser.$('[data-testid="lip-sync-go"]').click();
  await browser.$('[data-testid="lip-sync"]').waitForExist({ reverse: true, timeout: 30000, timeoutMsg: "the photo did not talk" });
  const marks = await lipMarks();
  assert.equal(marks.length, before + 1);
  assert.equal(marks.at(-1).kind, "talkingPhoto");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo making a talking photo");
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => (await lipMarks()).length === before, { timeoutMsg: "undo left the talking photo" });
  // Off again, so later runs start from the default.
  await browser.$('[data-testid="back"]').click();
  await home("home-presenter");
  await more("presenter");
  await browser.$('[data-testid="presenter-photo"]').click();
  await browser.waitUntil(async () => (await invoke("presenter_state", {})).photo === false);
  await browser.$('[data-testid="presenter-close"]').click();
});

test("pro tools: blend and mask, turning, the sound mix, pro colour with scopes and a .cube grade, slip, roll and play backwards", async () => {
  await toHome();
  await openRed();
  const made = await invoke("create_project", { format: "landscape", name: "Pro tools" });
  assert.ok(!made?.error, made?.error);
  const red = join(work, "red.mp4");
  const blue = join(work, "blue.mp4");
  assert.ok(!(await invoke("import_media", { paths: [red, blue] })).error);
  assert.ok(!(await invoke("add_on_top", { path: blue, at: 0 })).error);
  // Opened again from the start screen, the way a person would come back to it.
  await browser.$('[data-testid="back"]').click();
  const card = await browser.$(".project-card*=Pro tools");
  await card.waitForExist({ timeout: 10000 });
  await card.click();
  await browser.waitUntil(async () => (await clips()).length >= 3, { timeout: 10000, timeoutMsg: "the Pro tools video did not open" });
  const all = async () => (await project()).timeline.tracks.flatMap((t) => t.clips);
  const onTop = (await project()).timeline.tracks.find((t) => t.name === "On top").clips[0];
  const centre = () =>
    browser.execute(() => {
      const c = document.querySelector(".preview-canvas");
      return Array.from(c.getContext("2d").getImageData(Math.floor(c.width / 2), Math.floor(c.height / 2), 1, 1).data);
    });
  await browser.keys("Home");
  if (await browser.$('[data-testid="tip"]').isExisting()) await browser.$('[data-testid="tip"] .ghost').click();

  // Blend: the blue box over red, made full frame, then mixed by Screen into magenta.
  await browser.$(`[data-clip-id="${onTop.id}"]`).click();
  await browser.$('[data-testid="layout"]').click();
  await browser.$('[data-testid="full-frame"]').click();
  await browser.waitUntil(async () => !(await all()).find((c) => c.id === onTop.id).layout, { timeoutMsg: "the box did not fill the frame" });
  await browser.keys("Escape");
  await browser.$(`[data-clip-id="${onTop.id}"]`).click();
  await browser.$('[data-testid="layout"]').click();
  await more("blend");
  await browser.$('[data-testid="blend-pop"]').waitForExist({ timeoutMsg: "Blend did not open" });
  await browser.$('[data-blend="screen"]').click();
  await browser.waitUntil(async () => (await all()).find((c) => c.id === onTop.id).layer?.blend === "screen", { timeoutMsg: "no Screen blend" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo blend and mask");
  await browser.waitUntil(async () => {
    const [r, , b] = await centre();
    return r > 180 && b > 180;
  }, { timeout: 10000, timeoutMsg: "red and blue never screened into magenta" });
  // An oval mask, turned inside out: the middle shows the red below again.
  await browser.$('[data-blend="normal"]').click();
  await browser.$('[data-mask="ellipse"]').click();
  await browser.waitUntil(async () => (await all()).find((c) => c.id === onTop.id).layer?.mask?.shape === "ellipse", { timeoutMsg: "no oval mask" });
  await browser.$('[data-testid="mask-invert"]').click();
  await browser.waitUntil(async () => (await all()).find((c) => c.id === onTop.id).layer?.mask?.invert === true, { timeoutMsg: "the mask did not turn inside out" });
  await browser.waitUntil(async () => {
    const [r, , b] = await centre();
    return r > 180 && b < 80;
  }, { timeout: 10000, timeoutMsg: "the middle did not show the red below" });
  await shot("pro-blend-mask");
  await browser.$('[data-testid="blend-remove"]').click();
  await browser.waitUntil(async () => !(await all()).find((c) => c.id === onTop.id).layer, { timeoutMsg: "blend not removed" });
  await browser.keys("Escape");

  // Motion by hand: turn the picture at the playhead, and the way it travels to the next moment.
  await browser.$('[data-testid="motion"]').click();
  await browser.$('[data-testid="motion-pop"]').waitForExist();
  await more("motion");
  await browser.$('[data-field="rotate"]').click();
  await browser.keys(["ArrowRight", "ArrowRight", "ArrowRight"]);
  await browser.$('[data-field="scale"]').click();
  await browser.waitUntil(async () => ((await all()).find((c) => c.id === onTop.id).motion?.keys ?? []).some((k) => Math.abs(k.rotate ?? 0) > 0), { timeoutMsg: "the picture did not turn" });
  await browser.$('[data-ease="linear"]').click();
  await browser.waitUntil(async () => ((await all()).find((c) => c.id === onTop.id).motion?.keys ?? []).some((k) => k.ease === "linear"), { timeoutMsg: "no steady travel" });
  await browser.$('[data-testid="motion-clear"]').click();
  await browser.keys("Escape");

  // The sound mix: a fade in, the far left, more bass, all behind Volume's More options.
  const redClip = (await project()).timeline.tracks.find((t) => t.kind === "video" && t.name !== "On top").clips[0];
  await browser.$(`[data-clip-id="${redClip.id}"]`).click();
  await browser.$('[data-testid="volume"]').click();
  await more("sound-mix");
  for (const [f, keys] of [["fadeIn", ["ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight"]], ["pan", ["ArrowLeft", "ArrowLeft"]], ["bass", ["ArrowRight", "ArrowRight"]]]) {
    await browser.$(`[data-mix="${f}"]`).scrollIntoView({ block: "center" });
    await browser.$(`[data-mix="${f}"]`).click();
    await browser.keys(keys);
    // Each key press is kept as it lets go.
    await browser.pause(150);
  }
  await browser.waitUntil(async () => {
    const snd = (await all()).find((c) => c.id === redClip.id).sound;
    return snd && snd.fadeIn > 0 && snd.pan < 0 && snd.bass > 0;
  }, { timeoutMsg: "the mix was not kept" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo sound mix");
  await shot("pro-sound-mix");
  await browser.$('[data-testid="sound-reset"]').click();
  await browser.waitUntil(async () => !(await all()).find((c) => c.id === redClip.id).sound, { timeoutMsg: "the mix was not reset" });
  await browser.keys("Escape");

  // Pro colour: tint and shadows, the scopes, and a .cube grade copied in with Qassa's files.
  await browser.$(`[data-clip-id="${redClip.id}"]`).click();
  await tool("look");
  await browser.$('[data-testid="look-pop"]').waitForExist();
  await more("look");
  await more("look-pro");
  await browser.$('[data-testid="scopes-verdict"]').waitForExist({ timeout: 10000, timeoutMsg: "the scopes never measured the frame" });
  await browser.$('[data-slider="shadows"]').scrollIntoView({ block: "center" });
  await browser.$('[data-slider="shadows"]').click();
  await browser.keys(["ArrowRight", "ArrowRight"]);
  await browser.$('[data-slider="tint"]').click();
  await browser.waitUntil(async () => Math.abs((await all()).find((c) => c.id === redClip.id).look?.shadows ?? 0) > 0, { timeoutMsg: "shadows not kept" });
  const cube = join(work, "swap.cube");
  let text3 = "TITLE \"swap\"\nLUT_3D_SIZE 2\n";
  for (const b of [0, 1]) for (const g of [0, 1]) for (const r of [0, 1]) text3 += `${b} ${g} ${r}\n`;
  writeFileSync(cube, text3);
  const kept = await invoke("import_lut", { path: cube });
  assert.ok(typeof kept === "string" && kept.endsWith("swap.cube"), JSON.stringify(kept));
  const bad = join(work, "bad.cube");
  writeFileSync(bad, "LUT_1D_SIZE 2\n0 0 0\n1 1 1\n");
  const refused = await invoke("import_lut", { path: bad }).then((r) => r?.error ?? "", (e) => String(e));
  assert.match(refused, /1D LUT/);
  await browser.keys("Escape");
  assert.ok(!(await invoke("execute", { command: { command: "setLook", clips: [redClip.id], look: { light: 0, contrast: 0, colour: 0, warmth: 0, fade: 0, lut: kept } } })).error);
  await browser.$('[data-testid="back"]').click();
  await card.waitForExist({ timeout: 10000 });
  await browser.$(".project-card*=Pro tools").click();
  await browser.waitUntil(async () => (await clips()).length >= 3, { timeout: 10000 });
  await browser.keys("Home");
  // Red below shows blue through the grade (red and blue swapped), with the box hidden.
  assert.ok(!(await invoke("execute", { command: { command: "delete", clips: [onTop.id], ripple: false } })).error);
  // Room for slip and roll: the red clip ends a second before its file does, the blue one follows straight on.
  const mainTrack = (await project()).timeline.tracks.find((t) => t.kind === "video" && t.clips.some((c) => c.id === redClip.id));
  const blueClip = mainTrack.clips.find((c) => c.id !== redClip.id);
  assert.ok(!(await invoke("execute", { command: { command: "trim", clip: redClip.id, edge: "end", to: 3 * TICKS } })).error);
  assert.ok(!(await invoke("execute", { command: { command: "move", clip: blueClip.id, track: mainTrack.id, start: 3 * TICKS } })).error);
  await browser.$('[data-testid="back"]').click();
  await browser.$(".project-card*=Pro tools").click();
  await browser.waitUntil(async () => (await clips()).length >= 2, { timeout: 10000 });
  await browser.keys("Home");
  await browser.waitUntil(async () => {
    const [r, , b] = await centre();
    return b > 180 && r < 80;
  }, { timeout: 10000, timeoutMsg: "the .cube grade did not colour the picture" });
  await browser.$(`[data-clip-id="${redClip.id}"]`).click();
  await tool("look");
  await browser.$('[data-testid="look-lut"]').waitForExist({ timeoutMsg: "the grade's name is not shown" });
  await shot("pro-colour");
  await browser.$('[data-testid="look-lut-remove"]').click();
  await browser.waitUntil(async () => !(await all()).find((c) => c.id === redClip.id).look?.lut, { timeoutMsg: "grade not removed" });
  await browser.keys("Escape");

  // Slip and roll with the keyboard, one frame each.
  const first = async () => (await all()).find((c) => c.id === redClip.id);
  await browser.$(`[data-clip-id="${redClip.id}"]`).click();
  const before = await first();
  // Roll the cut after the red clip a frame later: red is longer, the next one shorter, nothing moves.
  await browser.keys(["Alt", "Shift", "ArrowRight"]);
  await browser.keys(["Alt", "Shift"]);
  await browser.waitUntil(async () => (await first()).duration > before.duration, { timeoutMsg: "the cut did not roll" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo roll cut");
  // Slip shows a later frame in the same place.
  await browser.keys(["Alt", "ArrowRight"]);
  await browser.keys(["Alt"]);
  await browser.waitUntil(async () => (await first()).sourceIn > before.sourceIn, { timeoutMsg: "the clip did not slip" });
  assert.equal((await first()).start, before.start);

  // Play backwards: a copy that plays from the end takes the clip's place.
  await browser.$('[data-testid="speed"]').click();
  await browser.$('[data-testid="reverse"]').click();
  await browser.waitUntil(async () => !(await all()).some((c) => c.id === redClip.id), { timeout: 30000, timeoutMsg: "no backwards copy" });
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo play backwards");
  await browser.keys("Escape");
});

test("seven pro tools by hand and by asking: speed curve, 3D, colour steps, particles, following, groups and plugins", async () => {
  // (Run alone, the app may still be opening its first video.)
  await browser.waitUntil(async () => (await browser.$('[data-testid="back"]').isExisting()) || (await browser.$('[data-testid="home-settings"]').isExisting()), { timeout: 20000 });
  await toHome();
  // A white square moving left to right over grey, with a tone.
  const moving = join(work, "moving.mp4");
  execFileSync("ffmpeg", [
    "-y", "-loglevel", "error",
    "-f", "lavfi", "-i", "color=c=0x404040:size=640x360:rate=30:duration=4",
    "-f", "lavfi", "-i", "color=c=white:size=48x48:rate=30:duration=4",
    "-f", "lavfi", "-i", "sine=f=440:duration=4",
    "-filter_complex", "[0][1]overlay=x='80+t*100':y=156[v]",
    "-map", "[v]", "-map", "2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", moving,
  ]);
  await openRed();
  const made = await invoke("create_project", { format: "landscape", name: "Seven tools" });
  assert.ok(!made?.error, made?.error);
  assert.ok(!(await invoke("import_media", { paths: [moving] })).error);
  assert.ok(!(await invoke("add_on_top", { path: join(work, "blue.mp4"), at: 0 })).error);
  await toHome();
  const card = await browser.$(".project-card*=Seven tools");
  await card.waitForExist({ timeout: 10000 });
  await card.click();
  await browser.waitUntil(async () => (await clips()).length >= 2, { timeout: 10000, timeoutMsg: "the Seven tools video did not open" });
  const all = async () => (await project()).timeline.tracks.flatMap((t) => t.clips);
  const main = (await project()).timeline.tracks.find((t) => t.kind === "video" && t.name !== "On top").clips[0];
  const top = (await project()).timeline.tracks.find((t) => t.name === "On top").clips[0];
  const undoText = () => browser.$('[data-testid="undo"]').getText();
  await browser.keys("Home");
  if (await browser.$('[data-testid="tip"]').isExisting()) await browser.$('[data-testid="tip"] .ghost').click();

  // 1. A speed curve: slow in the middle, drawn as a line.
  await browser.$(`[data-clip-id="${main.id}"]`).click();
  await browser.$('[data-testid="speed"]').click();
  await more("speed-curve");
  await browser.$('[data-ramp="slowMiddle"]').click();
  await browser.waitUntil(async () => !!(await all()).find((c) => c.id === main.id)?.ramp, { timeoutMsg: "no speed curve" });
  await browser.$('[data-testid="ramp-graph"]').waitForExist({ timeoutMsg: "the curve is not drawn" });
  assert.equal(await undoText(), "Undo speed curve");
  await shot("pro-speed-curve");
  await browser.$('[data-testid="ramp-off"]').click();
  await browser.waitUntil(async () => !(await all()).find((c) => c.id === main.id)?.ramp, { timeoutMsg: "the curve stayed" });
  await browser.keys("Escape");

  // 2. A 3D card move.
  await browser.$(`[data-clip-id="${main.id}"]`).click();
  await browser.$('[data-testid="motion"]').click();
  await more("motion-3d");
  await browser.$('[data-move3d="swing"]').click();
  await browser.waitUntil(async () => ((await all()).find((c) => c.id === main.id)?.motion?.keys ?? []).some((k) => Math.abs(k.tiltY ?? 0) > 1), { timeoutMsg: "no 3D turn" });
  await shot("pro-3d");
  await more("motion");
  await browser.$('[data-testid="motion-clear"]').scrollIntoView({ block: "center" });
  await browser.$('[data-testid="motion-clear"]').click();
  await browser.waitUntil(async () => !(await all()).find((c) => c.id === main.id)?.motion, { timeoutMsg: "the 3D move stayed" });
  await browser.keys("Escape");

  // 3. Colour steps: the sky only, then turned off and removed.
  await browser.$(`[data-clip-id="${main.id}"]`).click();
  await tool("look");
  await more("look");
  await more("look-steps");
  await browser.$('[data-step-add="sky"]').click();
  await browser.waitUntil(async () => ((await all()).find((c) => c.id === main.id)?.look?.nodes ?? []).length === 1, { timeoutMsg: "no colour step" });
  await browser.$('[data-step-add="shadows"]').click();
  await browser.waitUntil(async () => ((await all()).find((c) => c.id === main.id)?.look?.nodes ?? []).length === 2, { timeoutMsg: "no second step" });
  await shot("pro-colour-steps");
  await browser.$('[data-step-toggle="0"]').click();
  await browser.waitUntil(async () => !!(await all()).find((c) => c.id === main.id)?.look?.nodes?.[0]?.off, { timeoutMsg: "the step did not turn off" });
  await browser.$('[data-step-remove="1"]').scrollIntoView({ block: "center" });
  await browser.$('[data-step-remove="1"]').click();
  await browser.waitUntil(async () => ((await all()).find((c) => c.id === main.id)?.look?.nodes ?? []).length === 1, { timeoutMsg: "step 2 not removed" });
  await more("look-steps");
  await browser.$('[data-step-remove="0"]').scrollIntoView({ block: "center" });
  await browser.$('[data-step-remove="0"]').click();
  await browser.waitUntil(async () => !((await all()).find((c) => c.id === main.id)?.look?.nodes ?? []).length, { timeoutMsg: "steps not removed" });
  await browser.keys("Escape");

  // 4. Particles from the playhead, then changed and removed (under Effects).
  await tool("effects");
  await browser.$('[data-testid="particles"]').click();
  await browser.$('[data-particles="confetti"]').click();
  await browser.waitUntil(async () => ((await project()).timeline.particles ?? []).length === 1, { timeoutMsg: "no particles" });
  assert.equal(await undoText(), "Undo particles");
  await browser.$('[data-particles="snow"]').click();
  await browser.waitUntil(async () => (await project()).timeline.particles?.[0]?.kind === "snow", { timeoutMsg: "the particles did not change" });
  await shot("pro-particles");
  await browser.$('[data-testid="particles-remove"]').click();
  await browser.waitUntil(async () => !((await project()).timeline.particles ?? []).length, { timeoutMsg: "particles stayed" });
  await browser.keys("Escape");

  // 5. Plugins: Old TV on the picture, Echo on the sound.
  await browser.$(`[data-clip-id="${main.id}"]`).click();
  await tool("effects");
  await browser.$('[data-testid="plugins"]').click();
  await browser.$('[data-plugin-add="qassa.scanlines"]').click();
  await browser.waitUntil(async () => ((await all()).find((c) => c.id === main.id)?.plugins ?? []).some((u) => u.id === "qassa.scanlines"), { timeoutMsg: "no Old TV" });
  await browser.$('[data-plugin-add="qassa.echo"]').click();
  await browser.waitUntil(async () => ((await all()).find((c) => c.id === main.id)?.plugins ?? []).length === 2, { timeoutMsg: "no Echo" });
  await shot("pro-plugins");
  await browser.$('[data-plugin-remove="1"]').click();
  await browser.$('[data-plugin-remove="0"]').click();
  await browser.waitUntil(async () => !((await all()).find((c) => c.id === main.id)?.plugins ?? []).length, { timeoutMsg: "plugins stayed" });
  await browser.keys("Escape");

  // 6. Group the two clips into one, then open it back out.
  await browser.$(`[data-clip-id="${main.id}"]`).click();
  await browser.waitUntil(async () => (await browser.$$(".clip.selected").length) === 1 && (await browser.$(`[data-clip-id="${main.id}"]`).getAttribute("class")).includes("selected"), { timeoutMsg: "the main clip was not picked" });
  // Shift-click adds the clip on top to the pick.
  await browser.execute((id) => {
    const el = document.querySelector(`[data-clip-id="${id}"]`);
    const r = el.getBoundingClientRect();
    const at = { bubbles: true, shiftKey: true, button: 0, pointerType: "mouse", clientX: r.left + 5, clientY: r.top + 5 };
    el.dispatchEvent(new PointerEvent("pointerdown", at));
    window.dispatchEvent(new PointerEvent("pointerup", at));
  }, top.id);
  await browser.waitUntil(async () => (await browser.$$(".clip.selected").length) === 2, { timeoutMsg: "both clips were not picked" });
  await tool("effects");
  await browser.$('[data-testid="group"]').click();
  await browser.waitUntil(async () => Object.keys((await project()).timeline.groups ?? {}).length === 1 && (await all()).length === 1, { timeoutMsg: "the clips did not group" });
  assert.equal(await undoText(), "Undo group");
  await shot("pro-group");
  await browser.$('[data-testid="ungroup"]').click();
  await browser.waitUntil(async () => (await all()).length === 2, { timeoutMsg: "the group did not open" });
  await browser.keys("Escape");

  // 7. A title that follows the moving square.
  await invoke("execute", { command: { command: "addTitle", title: { id: "follow1", text: "Look", start: Math.round(0.2 * TICKS), duration: 3 * TICKS, look: "note" } } });
  await tool("titles");
  const pin = await browser.$('[data-row-pin]');
  await pin.waitForExist({ timeoutMsg: "no follow choice on the title" });
  await pin.selectByAttribute("value", "moving");
  await browser.waitUntil(async () => ((await project()).timeline.titles ?? []).find((x) => x.id === "follow1")?.pin?.keys?.length > 5, { timeout: 20000, timeoutMsg: "the title did not follow" });
  const keys = (await project()).timeline.titles.find((x) => x.id === "follow1").pin.keys;
  assert.ok(keys[keys.length - 1].x > keys[0].x + 0.2, `it moved right with the square: ${keys[0].x} -> ${keys[keys.length - 1].x}`);
  await shot("pro-pin");
  await (await browser.$('[data-row-pin]')).selectByAttribute("value", "still");
  await browser.waitUntil(async () => !((await project()).timeline.titles ?? []).find((x) => x.id === "follow1")?.pin, { timeoutMsg: "the title did not stop following" });
  await browser.keys("Escape");

  // The same tools by asking, in Action mode: each one runs, is checked, and undoes together.
  const before = JSON.stringify((await project()).timeline);
  await browser.keys("Home");
  await browser.$('[data-testid="ask-qassa"]').click();
  await browser.$('[data-testid="chat-panel"]').waitForDisplayed({ timeoutMsg: "no chat panel" });
  await browser.$('[data-testid="mode-action"]').click();
  await browser.$('[data-testid="chat-input"]').setValue("add slow motion in the middle, make the sky bluer, add confetti, add an echo and make the title follow the moving square");
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await browser.$$('.chat-turn:last-child [data-testid="chat-undo-all"]')).length === 1, { timeout: 60000, timeoutMsg: "the asked steps did not finish" });
  const asked = [];
  for (const st of await browser.$$('.chat-turn:last-child [data-testid="chat-step"]')) {
    asked.push(await st.getAttribute("data-tool"));
    assert.equal(await st.getAttribute("data-status"), "done", `${await st.getAttribute("data-tool")}: ${await st.getText()}`);
  }
  assert.deepEqual([...asked].sort(), ["colourStep", "particles", "pin", "plugin", "speedCurve"]);
  for (const c of await browser.$$('.chat-turn:last-child [data-testid="chat-check"]')) assert.equal(await c.getAttribute("data-ok"), "true");
  const tl = (await project()).timeline;
  assert.ok(tl.tracks.flatMap((t) => t.clips).some((c) => c.ramp), "speed curve");
  assert.ok((tl.particles ?? []).some((x) => x.kind === "confetti"), "confetti");
  assert.ok(tl.titles.find((x) => x.id === "follow1").pin, "the title follows");
  await shot("pro-asked");
  await browser.$('.chat-turn:last-child [data-testid="chat-undo-all"]').click();
  await browser.waitUntil(async () => JSON.stringify((await project()).timeline) === before, { timeoutMsg: "Undo all did not put everything back" });
  await browser.keys("Escape");
});

// ---- No filming ----

const nfStep = () => browser.$('[data-testid="no-filming"]').getAttribute("data-step");
async function nfMake() {
  await browser.waitUntil(async () => browser.$('[data-testid="nf-make"]').isEnabled(), { timeout: 20000, timeoutMsg: "Make it stays off" });
  // A toast left from an earlier test is not this one's failure.
  const toasts = () => browser.execute(() => [...document.querySelectorAll(".toast-error")].map((t) => t.textContent).join("|"));
  const before = await toasts();
  const fresh = async () => {
    const now = await toasts();
    return now && now !== before ? now : "";
  };
  await browser.$('[data-testid="nf-make"]').click();
  await browser
    .waitUntil(async () => !(await browser.$('[data-testid="no-filming"]').isExisting()) || Boolean(await fresh()), { timeout: 90000, timeoutMsg: "the scenes were not made" })
    .catch(async (e) => {
      await shot("nf-fail");
      console.log("# NF", await text('[data-testid="no-filming"]'), await browser.$('[data-testid="nf-make"]').isEnabled());
      throw e;
    });
  const failed = await fresh();
  assert.ok(!failed, failed);
}

test("no filming: a photo story from two photos, faces kept in view, music on the beat", async () => {
  const photo = (name, src) => {
    const path = join(work, `${name}.jpg`);
    execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", src, "-frames:v", "1", path]);
    return path;
  };
  const a = photo("trip-1", "testsrc2=size=800x600");
  const b = photo("trip-2", "color=c=0x3366aa:size=600x800");
  await toHome();
  await start("make-no-filming");
  await browser.$('[data-testid="no-filming"]').waitForExist();
  assert.equal(await nfStep(), "have");
  // Only choices that work today: no dead buttons.
  assert.deepEqual(await browser.execute(() => [...document.querySelectorAll('[data-testid^="nf-have-"]')].map((b) => b.dataset.testid)), ["nf-have-idea", "nf-have-photos", "nf-have-numbers", "nf-have-screen", "nf-have-pdf", "nf-have-product", "nf-have-audio", "nf-have-whiteboard", "nf-have-stage3d"]);
  // Six in view; the rest wait under More ways.
  assert.equal(await browser.$('[data-testid="more-nf-more-ways"]').getProperty("open"), false);
  await browser.pause(300);
  await shot("no-filming-have");
  await browser.$('[data-testid="nf-have-photos"]').click();
  await browser.waitUntil(async () => (await nfStep()) === "make");
  await browser.execute((p) => { window.__qassaPickFiles = () => p; }, [a, b]);
  await browser.$('[data-testid="nf-add-photos"]').click();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="nf-photo"]')).length === 2, { timeoutMsg: "the photos were not added" });
  await browser.execute(() => { delete window.__qassaPickFiles; });
  assert.equal((await browser.$$('[data-testid="nf-look"]')).length, 3, "three looks to pick from");
  await browser.pause(600);
  await shot("no-filming-photos");
  await nfMake();
  const tl = (await project()).timeline;
  const main = tl.tracks.find((t) => t.kind === "video" && t.clips.length > 0);
  assert.ok(main, JSON.stringify(tl.tracks.map((t) => t.name)));
  assert.equal(main.clips.length, 2, "a scene per photo");
  assert.deepEqual(main.clips.map((c) => tl.assets[c.asset].path), [a, b]);
  assert.ok(main.clips.every((c) => c.framing && c.motion?.keys.length === 2), "photos fill the frame and move");
  assert.ok(tl.tracks.some((t) => t.kind === "audio" && t.clips.length > 0), "music under it");
});

test("no filming: words that move, read by a computer voice, in Arabic", async () => {
  await toHome();
  await browser.$("button=العربية").click();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-idea"]').click();
  await browser.waitUntil(async () => (await nfStep()) === "make");
  await browser.$('[data-testid="nf-kind-kinetic"]').click();
  await setInput('[data-testid="nf-text"]', "صوِّر قرب النافذة.\nأمسِك الهاتف بيدين.");
  await browser.waitUntil(async () => (await browser.$$('[data-testid="nf-tts-voice"]')).length > 0, { timeoutMsg: "no computer voice offered" });
  assert.equal(await browser.$('[data-testid="nf-tts-voice"]').getAttribute("aria-checked"), "true", "a computer voice is picked first");
  await browser.pause(400);
  await shot("no-filming-words-ar");
  await nfMake();
  const tl = (await project()).timeline;
  const voices = tl.tracks.find((t) => t.name === "Voice-over");
  const pictures = tl.tracks.find((t) => t.kind === "video" && t.clips.length > 0);
  assert.ok(voices && pictures, JSON.stringify(tl.tracks.map((t) => t.name)));
  assert.equal(voices.clips.length, 2, "each line read aloud");
  assert.equal(pictures.clips.length, 2, "a scene per line");
  // The lines are the captions, word for word with their marks, timed to the voice.
  const words = Object.values(tl.transcripts ?? {}).flatMap((t) => t.words.map((w) => w.text));
  assert.ok(words.includes("صوِّر") && words.includes("أمسِك"), words.join(" "));
  assert.equal(tl.captions.place, "middle");
  assert.ok(voices.clips.every((c) => tl.assets[c.asset].path.includes("voice")), "named as a computer voice for the AI label");
  await browser.$('[data-testid="back"]').click();
  await browser.$("button=English").click();
});

test("no filming: scenes added to a filmed video at the playhead, on top, one undo step", async () => {
  await toHome();
  await start("new-video");
  await browser.$('[data-format="vertical"]').click();
  await browser.$(".empty").waitForExist();
  const imported = await invoke("import_media", { paths: [join(work, "red.mp4")] });
  assert.ok(!imported.error, imported.error);
  const filmed = imported.timeline.tracks.flatMap((t) => t.clips).length;
  await browser.$('[data-testid="back"]').click();
  await browser.$(`.project-card[title="${imported.projectPath}"]`).click();
  await browser.waitUntil(async () => (await clips()).length === 1, { timeout: 15000, timeoutMsg: "the filmed video never opened" });
  await browser.$('[data-testid="rail"]').waitForExist();
  await tool("add-scenes");
  await browser.$('[data-testid="no-filming"][data-broll="yes"]').waitForExist({ timeoutMsg: "no B-roll window" });
  await browser.$('[data-testid="nf-have-idea"]').click();
  await browser.$('[data-testid="nf-kind-list"]').click();
  await setInput('[data-testid="nf-text"]', "Two tips\nFace the window\nHold it steady");
  await browser.$('[data-testid="nf-no-voice"]').click();
  assert.equal(await browser.$('[data-testid="nf-over-top"]').getAttribute("aria-checked"), "true", "on top by default");
  await browser.pause(400);
  await shot("no-filming-broll");
  await nfMake();
  const snap = await project();
  const tl = snap.timeline;
  const top = tl.tracks.find((t) => t.name === "On top");
  assert.ok(top, JSON.stringify(tl.tracks.map((t) => t.name)));
  assert.equal(top.clips.length, 3, "a heading and two numbered cards");
  assert.equal(top.clips[0].start, 0, "at the playhead");
  assert.deepEqual(tl.titles.map((t) => t.text), ["Two tips", "1. Face the window", "2. Hold it steady"]);
  assert.equal(tl.settings.height, 1920);
  assert.equal(snap.undoLabel, "Add scenes");
  const undone = await invoke("undo", {});
  assert.equal(undone.timeline.tracks.flatMap((t) => t.clips).length, filmed, "the filmed video is as it was");
});

/** A small PDF, one page per text (Helvetica), written by hand. */
function makePdf(name, texts) {
  const objects = ["<< /Type /Catalog /Pages 2 0 R >>", "", "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"];
  const kids = [];
  for (const t of texts) {
    const stream = `BT /F1 36 Tf 72 400 Td (${t}) Tj ET`;
    objects.push(`<< /Length ${stream.length} >>\nstream\n${stream}\nendstream`);
    const content = objects.length;
    objects.push(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 792 612] /Resources << /Font << /F1 3 0 R >> >> /Contents ${content} 0 R >>`);
    kids.push(`${objects.length} 0 R`);
  }
  objects[1] = `<< /Type /Pages /Kids [${kids.join(" ")}] /Count ${kids.length} >>`;
  let out = "%PDF-1.4\n";
  const offsets = [];
  objects.forEach((o, i) => {
    offsets.push(out.length);
    out += `${i + 1} 0 obj\n${o}\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n` + offsets.map((o) => `${String(o).padStart(10, "0")} 00000 n \n`).join("");
  out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  const path = join(work, name);
  writeFileSync(path, out, "latin1");
  return path;
}

test("no filming: a PDF becomes a scene per page, read aloud, pages picked under More options", async () => {
  const pdf = makePdf("talk-slides.pdf", ["Why light matters", "Face the window", "Hold it steady"]);
  await toHome();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-pdf"]').click();
  await browser.waitUntil(async () => (await nfStep()) === "make");
  await browser.execute((p) => { window.__qassaPickFiles = () => p; }, [pdf]);
  await browser.$('[data-testid="nf-open-pdf"]').click();
  await browser.waitUntil(async () => (await text('[data-testid="nf-pdf-pages"]'))?.includes("3"), { timeout: 20000, timeoutMsg: "the PDF was not read" });
  await browser.execute(() => { delete window.__qassaPickFiles; });
  // Pages 1 and 3 only.
  await more("no-filming");
  await setInput('[data-testid="nf-pdf-range"]', "1, 3");
  await browser.waitUntil(async () => (await text('[data-testid="nf-pdf-pages"]'))?.includes("2"), { timeoutMsg: "the page range was not taken" });
  assert.equal((await browser.$$('[data-testid="nf-look"]')).length, 3);
  await browser.pause(600);
  await shot("nf-pdf");
  await nfMake();
  const tl = (await project()).timeline;
  const main = tl.tracks.find((t) => t.kind === "video" && t.clips.length > 0);
  assert.ok(main, JSON.stringify(tl.tracks.map((t) => t.name)));
  assert.equal(main.clips.length, 2, "a scene per page picked");
  assert.ok(main.clips.every((c) => c.motion?.keys.length === 2), "each page zooms slowly");
  const voices = tl.tracks.find((t) => t.name === "Voice-over");
  assert.equal(voices?.clips.length, 2, "each page read aloud");
});

test("no filming: my screen, recorded (a prepared file stands in), framed with a title", async () => {
  const rec = join(work, "screen-take.mp4");
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30:duration=3", "-f", "lavfi", "-i", "sine=duration=3",
    "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", rec]);
  await toHome();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-screen"]').click();
  await browser.waitUntil(async () => (await nfStep()) === "make");
  await browser.execute((p) => { window.__qassaScreenRecording = () => p; }, rec);
  await browser.$('[data-testid="nf-record-screen"]').click();
  await browser.$('[data-testid="nf-countdown"]').waitForExist({ timeoutMsg: "no 3-2-1 countdown" });
  await shot("nf-screen-countdown");
  await browser.$('[data-testid="nf-stop-screen"]').waitForExist({ timeout: 6000, timeoutMsg: "no Stop button" });
  await browser.$('[data-testid="nf-stop-screen"]').click();
  await browser.$('[data-testid="nf-screen-take"]').waitForExist({ timeout: 10000, timeoutMsg: "the recording was not taken" });
  await browser.execute(() => { delete window.__qassaScreenRecording; });
  await setInput('[data-testid="nf-screen-title"]', "How to export");
  assert.equal(await browser.$('[data-testid="nf-look"][data-look="screenFramed"]').getAttribute("aria-checked"), "true", "framed first");
  await browser.pause(400);
  await shot("nf-screen");
  await nfMake();
  const tl = (await project()).timeline;
  const screen = tl.tracks.find((t) => t.name === "Screen");
  assert.ok(screen, JSON.stringify(tl.tracks.map((t) => t.name)));
  assert.equal(screen.clips.length, 1);
  assert.equal(tl.assets[screen.clips[0].asset].path, rec);
  assert.ok(screen.clips[0].layout, "in its box on the background");
  assert.deepEqual(tl.titles.map((t) => t.text), ["How to export"]);
});

test("free stock: off until turned on, then a picture for my words, with its credit in the ready-to-post check", async () => {
  await toHome();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-idea"]').click();
  assert.equal(await browser.$('[data-testid="nf-stock"]').isExisting(), false, "no online search while it is off");
  await browser.$('[data-testid="nf-close"]').click();
  await home("home-stock");
  await browser.$('[data-testid="stock-settings"]').waitForExist();
  assert.equal(await browser.$('[data-testid="stock-on"]').isSelected(), false, "off at first");
  await browser.$('[data-testid="stock-on"]').click();
  await browser.waitUntil(async () => browser.$('[data-testid="stock-on"]').isSelected());
  await shot("stock-settings");
  await browser.$('[data-testid="stock-done"]').click();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-idea"]').click();
  await browser.$('[data-testid="nf-kind-kinetic"]').click();
  await setInput('[data-testid="nf-text"]', "Take photos near the window at sunset");
  await browser.$('[data-testid="nf-no-voice"]').click();
  await browser.$('[data-testid="nf-stock"]').waitForExist({ timeoutMsg: "no Find pictures for my words" });
  assert.equal(await browser.$('[data-testid="nf-stock-query"]').getValue(), "photos window sunset");
  await browser.$('[data-testid="nf-stock-search"]').click();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="nf-stock-item"]')).length === 3, { timeoutMsg: "no pictures found" });
  await browser.$('[data-testid="nf-stock-item"]').click();
  await browser.waitUntil(async () => (await browser.$('[data-testid="nf-stock-item"]').getAttribute("aria-pressed")) === "true", { timeoutMsg: "the picture was not picked" });
  await browser.pause(600);
  await shot("nf-stock");
  await nfMake();
  const tl = (await project()).timeline;
  const credits = Object.values(tl.credits ?? {});
  assert.equal(credits.length, 1, JSON.stringify(tl.credits));
  assert.equal(credits[0].licence, "CC BY-SA 4.0");
  // The ready-to-post check lists the credit and warns about share-alike.
  await browser.$("button.primary=Export").click();
  await browser.$('[data-testid="export-pop"]').waitForExist({ timeout: 5000 });
  await browser.$('[data-testid="export-go"]').click();
  await browser.$('[data-testid="ready-check"]').waitForExist({ timeout: 10000, timeoutMsg: "no ready-to-post check" });
  await browser.$('[data-testid="ready-credit"]').waitForExist({ timeout: 30000, timeoutMsg: "no credit listed" });
  const credit = await text('[data-testid="ready-credit"]');
  assert.ok(credit.includes("Test Maker 1") && credit.includes("CC BY-SA 4.0") && credit.includes("https://commons.wikimedia.org/") && credit.includes("https://creativecommons.org/licenses/by-sa/4.0/"), credit);
  assert.equal(await browser.$('[data-testid="ready-item"][data-code="shareAlike"]').getAttribute("data-ok"), "no");
  await browser.pause(300);
  await shot("nf-stock-ready-check");
  await browser.$('[data-testid="ready-check"] .panel-head button').click();
  // Arabic screens, for the record.
  await toHome();
  await browser.$("button=العربية").click();
  await start("make-no-filming");
  await browser.pause(300);
  await shot("nf-have-ar");
  await browser.$('[data-testid="nf-have-pdf"]').click();
  await browser.pause(300);
  await shot("nf-pdf-ar");
  await browser.$('[data-testid="nf-back"]').click();
  await browser.$('[data-testid="nf-have-screen"]').click();
  await browser.pause(300);
  await shot("nf-screen-ar");
  await browser.$('[data-testid="nf-back"]').click();
  await browser.$('[data-testid="nf-have-idea"]').click();
  await browser.$('[data-testid="nf-kind-kinetic"]').click();
  await setInput('[data-testid="nf-text"]', "صوِّر قرب النافذة عند الغروب");
  await browser.$('[data-testid="nf-stock-search"]').waitForExist();
  await browser.$('[data-testid="nf-stock-search"]').click();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="nf-stock-item"]')).length === 3);
  await browser.pause(500);
  await shot("nf-stock-ar");
  await browser.$('[data-testid="nf-close"]').click();
  await home("home-stock");
  await browser.$('[data-testid="stock-settings"]').waitForExist();
  await browser.pause(300);
  await shot("stock-settings-ar");
  await browser.$('[data-testid="stock-on"]').click();
  await browser.waitUntil(async () => !(await browser.$('[data-testid="stock-on"]').isSelected()));
  await browser.$('[data-testid="stock-done"]').click();
  await browser.$("button=English").click();
});

const videoSeconds = (path) => Number(execFileSync("ffprobe", ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", path]).toString().trim());

test("no filming: numbers become a chart that draws itself, with its source and a moving icon", async () => {
  await toHome();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-numbers"]').click();
  await browser.waitUntil(async () => (await nfStep()) === "make");
  await setInput('[data-testid="nf-numbers"]', "Visitors this year\nRiyadh, 1,200\nJeddah, 950\nDammam, 400");
  await browser.waitUntil(async () => (await text('[data-testid="nf-chart-rows"]'))?.includes("3"), { timeoutMsg: "the rows were not read" });
  await setInput('[data-testid="nf-source"]', "Our ticket office, 2025");
  assert.equal(await browser.$('[data-testid="nf-chart-bars"]').getAttribute("aria-checked"), "true", "bars first");
  assert.equal((await browser.$$('[data-testid="nf-look"] svg')).length, 3, "each look shows the chart itself");
  // A moving icon on the scene, found by a word.
  await more("no-filming");
  await setInput('[data-testid="icon-search"]', "heart");
  await browser.$('[data-testid="icon-tile"][data-icon="heart"]').click();
  assert.equal(await browser.$('[data-testid="icon-motion-draw"]').getAttribute("aria-checked"), "true", "draws itself on by default");
  await browser.pause(400);
  await shot("nf-numbers");
  await nfMake();
  const tl = (await project()).timeline;
  const main = tl.tracks.find((t) => t.kind === "video" && t.clips.length > 0);
  assert.ok(main, JSON.stringify(tl.tracks.map((t) => t.name)));
  assert.equal(main.clips.length, 1, "one chart scene");
  const chart = tl.assets[main.clips[0].asset];
  assert.match(chart.path, /drawing-.*\.mp4$/);
  assert.equal(chart.kind, "video");
  const length = main.clips[0].duration / TICKS;
  assert.ok(Math.abs(videoSeconds(chart.path) - length) < 0.2, `the drawing lasts its scene (${videoSeconds(chart.path)} vs ${length})`);
  const icons = (tl.stickers ?? []).filter((s) => s.emoji === "icon-heart");
  assert.equal(icons.length, 1, JSON.stringify(tl.stickers));
  assert.equal(icons[0].animate, "draw");
  assert.ok(/^#[0-9a-f]{6}$/.test(icons[0].colour), icons[0].colour);
  // In Arabic: big numbers, one scene each, counted up in Arabic digits.
  await toHome();
  await browser.$("button=العربية").click();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-numbers"]').click();
  await browser.$('[data-testid="nf-chart-big"]').click();
  await setInput('[data-testid="nf-numbers"]', "المتابعون، ١٢٠٠٠\nالمشاهدات، ٤٥٠٠٠");
  await setInput('[data-testid="nf-source"]', "إحصاءات الحساب");
  await more("no-filming");
  await browser.$('[data-testid="nf-chart-digits-arabic"]').click();
  await browser.pause(400);
  await shot("nf-numbers-ar");
  await nfMake();
  const ar = (await project()).timeline;
  const arMain = ar.tracks.find((t) => t.kind === "video" && t.clips.length > 0);
  assert.equal(arMain?.clips.length, 2, "a big number per row");
  await browser.$('[data-testid="back"]').click();
  await browser.$("button=English").click();
});

test("no filming: a picture drawn line by line on a board", async () => {
  const picture = join(work, "board-picture.png");
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=white:size=640x480",
    "-vf", "drawbox=x=120:y=100:w=200:h=200:color=black:t=8,drawbox=x=380:y=220:w=140:h=160:color=0x3366aa:t=fill", "-frames:v", "1", picture]);
  await toHome();
  await start("make-no-filming");
  await more("nf-more-ways");
  await browser.$('[data-testid="nf-have-whiteboard"]').click();
  await browser.waitUntil(async () => (await nfStep()) === "make");
  await browser.execute((p) => { window.__qassaPickFiles = () => [p]; }, picture);
  await browser.$('[data-testid="nf-pick-board"]').click();
  await browser.waitUntil(async () => /\d/.test((await text('[data-testid="nf-board-lines"]')) ?? ""), { timeout: 20000, timeoutMsg: "the picture was not turned into lines" });
  await browser.execute(() => { delete window.__qassaPickFiles; });
  await browser.$('[data-testid="nf-board-preview"]').waitForExist({ timeoutMsg: "no drawing preview" });
  await browser.pause(1500);
  await shot("nf-whiteboard");
  await nfMake();
  const tl = (await project()).timeline;
  const main = tl.tracks.find((t) => t.kind === "video" && t.clips.length > 0);
  assert.ok(main, JSON.stringify(tl.tracks.map((t) => t.name)));
  assert.equal(main.clips.length, 1);
  const drawn = tl.assets[main.clips[0].asset];
  assert.match(drawn.path, /drawing-.*\.mp4$/);
  // Drawn bit by bit: at first only the pen is on the board, later more lines, and the lines stay once the pen has gone.
  const frame = (at) => execFileSync("ffmpeg", ["-v", "error", "-ss", String(at), "-i", drawn.path, "-frames:v", "1", "-vf", "scale=270:480,format=gray", "-f", "rawvideo", "-"]);
  const dark = (buf) => [...buf].filter((v) => v < 160).length;
  const seconds = videoSeconds(drawn.path);
  assert.ok(dark(frame(0)) < dark(frame(seconds * 0.7)), "lines appear as it plays");
  assert.ok(dark(frame(seconds - 0.2)) > 300, "the lines stay at the end");
  // Arabic screens, for the record.
  await toHome();
  await browser.$("button=العربية").click();
  await start("make-no-filming");
  await more("nf-more-ways");
  await browser.pause(300);
  await shot("nf-have-ar-w3");
  await browser.$('[data-testid="nf-have-whiteboard"]').click();
  await browser.execute((p) => { window.__qassaPickFiles = () => [p]; }, picture);
  await browser.$('[data-testid="nf-pick-board"]').click();
  await browser.waitUntil(async () => /\d/.test((await text('[data-testid="nf-board-lines"]')) ?? ""), { timeout: 20000 });
  await browser.execute(() => { delete window.__qassaPickFiles; });
  await setInput('[data-testid="nf-board-words"]', "هذه فكرتنا في رسمة واحدة");
  await browser.pause(1500);
  await shot("nf-whiteboard-ar");
  await browser.$('[data-testid="nf-close"]').click();
  await browser.$("button=English").click();
});

// ---- Make new things (the optional AI pack) ----

const aiMarks = (tl, kind) => Object.entries(tl.aiMade ?? {}).filter(([, m]) => m.kind === kind).map(([id]) => id);

test("make new things: off until downloaded, with its size first, then set up", async () => {
  await toHome();
  await home("home-ai");
  await browser.$('[data-testid="make-packs"]').waitForExist({ timeoutMsg: "no Make new things section" });
  await browser.waitUntil(async () => (await browser.$$('[data-testid="make-part"]')).length === 4, { timeoutMsg: "the four parts are not offered" });
  const rows = () => browser.execute(() => [...document.querySelectorAll('[data-testid="make-part"]')].map((r) => `${r.dataset.kind}:${r.dataset.installed}`));
  assert.deepEqual(await rows(), ["picture:no", "clip:no", "depth:no", "music:no"], "nothing set up until asked");
  // The size and the time come before the download.
  assert.equal((await browser.$$('[data-testid="make-size"]')).length, 4);
  assert.match(await text('[data-testid="make-part"][data-kind="depth"] [data-testid="make-size"]'), /MB download · about 1 min/);
  await browser.$('[data-testid="make-packs"]').scrollIntoView();
  await browser.pause(300);
  await shot("make-packs");
  // No room on the disk: said before anything downloads, in plain words.
  await testSwitch("QASSA_FAKE_DISK_FULL", "1");
  await browser.$('[data-testid="make-part"][data-kind="depth"] [data-testid="make-get"]').click();
  const toast = () => browser.execute(() => [...document.querySelectorAll(".toast-error")].map((t) => t.textContent).join("|"));
  await browser.waitUntil(async () => /not enough free space/.test(await toast()), { timeoutMsg: "no word about the disk" });
  assert.doesNotMatch(await toast(), /make:/, "never a raw code");
  assert.equal(await browser.$('[data-testid="make-part"][data-kind="depth"]').getAttribute("data-installed"), "no");
  await testSwitch("QASSA_FAKE_DISK_FULL");
  await browser.waitUntil(async () => !(await toast()), { timeout: 8000, timeoutMsg: "the note stays" });
  for (const kind of ["picture", "clip", "depth", "music"]) {
    await browser.$(`[data-testid="make-part"][data-kind="${kind}"] [data-testid="make-get"]`).click();
    await browser.waitUntil(async () => (await browser.$(`[data-testid="make-part"][data-kind="${kind}"]`).getAttribute("data-installed")) === "yes", { timeout: 30000, timeoutMsg: `${kind} was not set up` });
  }
  const state = await invoke("make_state", {});
  assert.ok(state.parts.every((p) => p.installed && p.licence), JSON.stringify(state.parts.map((p) => [p.kind, p.installed, p.licence])));
  assert.deepEqual(state.parts.map((p) => p.licence), ["Apache-2.0", "Apache-2.0", "Apache-2.0", "MIT"]);
  await browser.pause(300);
  await shot("make-packs-ready");
  await browser.$('[data-testid="ai-done"]').click();
});

test("make new things: a scene's background made from words, marked as made with AI", async () => {
  await toHome();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-idea"]').click();
  await browser.$('[data-testid="nf-kind-kinetic"]').click();
  await setInput('[data-testid="nf-text"]', "Morning light over a quiet sea");
  await browser.$('[data-testid="nf-no-voice"]').click();
  await browser.$('[data-testid="nf-made-picker"]').waitForExist({ timeoutMsg: "no Make a picture for this scene" });
  assert.ok((await browser.$('[data-testid="nf-make-words"]').getValue()).includes("sea"), "the scene's words are asked for");
  await browser.$('[data-testid="nf-make-go"]').click();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="nf-made-item"]')).length === 1, { timeout: 30000, timeoutMsg: "no picture made" });
  await browser.pause(600);
  await shot("nf-made-picture");
  await nfMake();
  const tl = (await project()).timeline;
  const made = aiMarks(tl, "madePicture");
  assert.equal(made.length, 1, JSON.stringify(tl.aiMade));
  assert.match(tl.assets[made[0]].path, /\.png$/);
  const main = tl.tracks.find((t) => t.kind === "video" && t.clips.length > 0);
  assert.ok(main.clips.every((c) => c.asset === made[0]), "the made picture is behind the words");
  // The same file brought in again (an import) keeps its mark, in the import's own step.
  const again = await invoke("import_media", { paths: [tl.assets[made[0]].path] });
  assert.ok(!again.error, again.error);
  assert.equal(aiMarks(again.timeline, "madePicture").length, 2, JSON.stringify(again.timeline.aiMade));
  await browser.$('[data-testid="undo"]').click();
  await browser.waitUntil(async () => aiMarks((await project()).timeline, "madePicture").length === 1, { timeoutMsg: "the import was not undone" });
  const credit = tl.credits[made[0]];
  assert.ok(credit && credit.licence === "Apache-2.0" && /Z-Image-Turbo/.test(credit.title) && credit.site === "Made with AI on this computer", JSON.stringify(credit));
  // The ready-to-post check asks for the AI label.
  await browser.$("button.primary=Export").click();
  await browser.$('[data-testid="export-pop"]').waitForExist({ timeout: 5000 });
  await browser.$('[data-testid="export-go"]').click();
  await browser.$('[data-testid="ready-check"]').waitForExist({ timeout: 10000, timeoutMsg: "no ready-to-post check" });
  await browser.waitUntil(async () => /made with AI/.test((await text('[data-testid="ready-check"]')) ?? ""), { timeout: 30000, timeoutMsg: "the AI label is not asked for" });
  await browser.pause(300);
  await shot("nf-made-ready-check");
  await browser.$('[data-testid="ready-check"] .panel-head button').click();
});

test("make new things: music from words goes on the Music track, marked as AI-made", async () => {
  // In the editor, on the video just made.
  await tool("music");
  await browser.$('[data-testid="music-words"]').waitForExist({ timeoutMsg: "no Music from words" });
  await setInput('[data-testid="music-words-input"]', "warm, for a calm morning");
  await browser.$('[data-testid="music-words-warm"]').click();
  await browser.$('[data-testid="music-words-add"]').click();
  const music = async () => (await project()).timeline.tracks.find((t) => t.name === "Music");
  await browser.waitUntil(async () => (await music())?.clips.length === 1, { timeout: 30000, timeoutMsg: "no music made" });
  const tl = (await project()).timeline;
  const asset = (await music()).clips[0].asset;
  assert.deepEqual(aiMarks(tl, "madeMusic"), [asset]);
  assert.match(tl.assets[asset].path, /qassa-music-words-.*\.wav$/);
  assert.equal(tl.credits[asset].licence, "MIT");
  assert.equal(await browser.$('[data-testid="undo"]').getText(), "Undo music");
  await browser.pause(300);
  await shot("music-words");
  await tool("music");
});

test("make new things: a real photo moves in depth, as a clip marked as moved by AI", async () => {
  const photo = join(work, "depth-photo.jpg");
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=900x600", "-frames:v", "1", photo]);
  await toHome();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-photos"]').click();
  await browser.waitUntil(async () => (await nfStep()) === "make");
  await browser.execute((p) => { window.__qassaPickFiles = () => p; }, [photo]);
  await browser.$('[data-testid="nf-add-photos"]').click();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="nf-photo"]')).length === 1, { timeoutMsg: "the photo was not added" });
  await browser.execute(() => { delete window.__qassaPickFiles; });
  await more("no-filming");
  await browser.$('[data-testid="nf-music"]').click();
  await browser.$('[data-testid="nf-depth"]').click();
  await browser.$('[data-testid="nf-depth-pan"]').click();
  await browser.execute(() => document.querySelector('[data-testid="nf-depth"]')?.scrollIntoView({ block: "center" }));
  await browser.pause(300);
  await shot("nf-depth");
  await nfMake();
  const tl = (await project()).timeline;
  const moved = aiMarks(tl, "depthMotion");
  assert.equal(moved.length, 1, JSON.stringify(tl.aiMade));
  const path = tl.assets[moved[0]].path;
  assert.match(path, /\.mp4$/);
  const main = tl.tracks.find((t) => t.kind === "video" && t.clips.length > 0);
  assert.equal(main.clips.length, 1);
  assert.equal(main.clips[0].asset, moved[0], "the moved copy plays in the scene");
  assert.ok(videoSeconds(path) >= main.clips[0].duration / TICKS - 0.05, `it lasts the whole scene: ${videoSeconds(path)}`);
  // It really moves: the first and last frames differ.
  const frame = (at) => execFileSync("ffmpeg", ["-v", "error", "-ss", String(at), "-i", path, "-frames:v", "1", "-vf", "scale=64:-2,format=gray", "-f", "rawvideo", "-"]);
  const [f0, f1] = [frame(0), frame(Math.max(0, videoSeconds(path) - 0.1))];
  assert.ok([...f0].filter((v, i) => Math.abs(v - f1[i]) > 12).length > 50, "the camera moves");
  assert.equal(tl.credits[moved[0]].licence, "Apache-2.0");
});

test("make new things: an ad never makes the product, only the place or the mood", async () => {
  await toHome();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-ad"]').click();
  await browser.$('[data-testid="nf-have-idea"]').click();
  await browser.waitUntil(async () => (await nfStep()) === "make");
  await setInput('[data-testid="nf-product"]', "Najm Coffee: cardamom coffee beans, roasted every week");
  await browser.$('[data-testid="nf-made-picker"]').waitForExist({ timeoutMsg: "no Make a picture in an ad" });
  assert.equal(await browser.$('[data-testid="nf-make-words"]').getValue(), "", "an ad starts with no words, so the product is never asked for");
  for (const words of ["a bag of Najm coffee on a table", "the product in morning light", "علبة على الطاولة"]) {
    await setInput('[data-testid="nf-make-words"]', words);
    await browser.$('[data-testid="nf-make-go"]').click();
    await browser.$('[data-testid="nf-make-refused"]').waitForExist({ timeoutMsg: `"${words}" was not refused` });
  }
  assert.equal((await browser.$$('[data-testid="nf-made-item"]')).length, 0, "nothing made");
  // The app's side refuses it too, whatever the screen sends.
  const r = await invoke("make_picture", { words: "najm coffee beans", style: "photo", ad: "Najm Coffee", width: 512, height: 512, seed: null }).catch((e) => ({ error: String(e?.message ?? e) }));
  assert.match(String(r?.error), /make:product/);
  await browser.pause(300);
  await shot("nf-make-refused");
  // A place or a mood is made, and kept as a background.
  await setInput('[data-testid="nf-make-words"]', "a calm kitchen counter in morning light");
  await browser.$('[data-testid="nf-make-refused"]').waitForExist({ reverse: true });
  await browser.$('[data-testid="nf-make-go"]').click();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="nf-made-item"]')).length === 1, { timeout: 30000, timeoutMsg: "no background made" });
  await browser.pause(400);
  await shot("nf-make-ad-background");
  await browser.$('[data-testid="nf-close"]').click();
});

test("make new things: the screens in Arabic", async () => {
  await toHome();
  await browser.$("button=العربية").click();
  await home("home-ai");
  await browser.$('[data-testid="make-packs"]').waitForExist();
  await browser.$('[data-testid="make-packs"]').scrollIntoView();
  await browser.pause(300);
  await shot("make-packs-ar");
  await browser.$('[data-testid="ai-done"]').click();
  await start("make-no-filming");
  await browser.$('[data-testid="nf-have-idea"]').click();
  await browser.$('[data-testid="nf-kind-kinetic"]').click();
  await setInput('[data-testid="nf-text"]', "شروق هادئ فوق البحر");
  await browser.$('[data-testid="nf-make-go"]').waitForExist();
  await browser.$('[data-testid="nf-make-go"]').click();
  await browser.waitUntil(async () => (await browser.$$('[data-testid="nf-made-item"]')).length === 1, { timeout: 30000 });
  await browser.$('[data-testid="nf-made-picker"]').scrollIntoView();
  await browser.pause(500);
  await shot("nf-made-picture-ar");
  await browser.$('[data-testid="nf-back"]').click();
  await browser.$('[data-testid="nf-have-photos"]').click();
  await more("no-filming");
  await browser.execute(() => document.querySelector('[data-testid="nf-depth"]')?.scrollIntoView({ block: "center" }));
  await browser.pause(300);
  await shot("nf-depth-ar");
  await browser.$('[data-testid="nf-close"]').click();
  await browser.$("button=English").click();
});

test("moving icons: found by a word in the editor and added as a sticker that draws itself on", async () => {
  await toHome();
  await start("new-video");
  await browser.$('[data-format="vertical"]').click();
  await browser.$(".empty").waitForExist();
  const imported = await invoke("import_media", { paths: [join(work, "red.mp4")] });
  assert.ok(!imported.error, imported.error);
  await browser.$('[data-testid="back"]').click();
  await browser.$(`.project-card[title="${imported.projectPath}"]`).click();
  await browser.waitUntil(async () => (await clips()).length === 1, { timeout: 15000, timeoutMsg: "the video never opened" });
  await tool("titles");
  await browser.$('[data-testid="sticker-picker"]').waitForExist();
  await browser.$('[data-testid="sticker-tab-icons"]').click();
  await setInput('[data-testid="icon-search"]', "صاروخ");
  await browser.$('[data-testid="icon-tile"][data-icon="rocket"]').waitForExist({ timeoutMsg: "no rocket for an Arabic word" });
  await browser.pause(300);
  await shot("editor-icons");
  await browser.$('[data-testid="icon-tile"][data-icon="rocket"]').click();
  await browser.waitUntil(async () => ((await project()).timeline.stickers ?? []).some((s) => s.emoji === "icon-rocket"), { timeoutMsg: "the icon was not added" });
  const s = (await project()).timeline.stickers.find((x) => x.emoji === "icon-rocket");
  assert.equal(s.animate, "draw");
});

test("no filming: a talking character opens the 3D panel, from Home and from the editor", async () => {
  // From Home: a new video in the chosen shape, straight into the 3D panel.
  await toHome();
  await start("make-no-filming");
  await more("nf-more-ways");
  await browser.$('[data-testid="nf-have-stage3d"]').click();
  await browser.$('[data-testid="stage-panel"]').waitForExist({ timeout: 15000, timeoutMsg: "Home's answer did not open the 3D panel" });
  const fresh = await project();
  assert.equal(fresh.timeline.settings.height > fresh.timeline.settings.width, true, "a vertical video by default");
  await shot("nf-stage3d-home");
  // From the editor: the same answer in the scenes chooser opens the panel on this video.
  const imported = await invoke("import_media", { paths: [join(work, "red.mp4")] });
  assert.ok(!imported.error, imported.error);
  await browser.$('[data-testid="back"]').click();
  await browser.$(`.project-card[title="${imported.projectPath}"]`).click();
  await browser.waitUntil(async () => (await clips()).length === 1, { timeout: 15000, timeoutMsg: "the video never opened" });
  assert.equal(await browser.$('[data-testid="stage-panel"]').isExisting(), false, "an opened project starts without the panel");
  await tool("add-scenes");
  await more("nf-more-ways");
  await browser.$('[data-testid="nf-have-stage3d"]').click();
  await browser.$('[data-testid="stage-panel"]').waitForExist({ timeoutMsg: "the editor's answer did not open the 3D panel" });
  assert.equal((await clips()).length, 1, "the video is unchanged");
});

test("a project from a newer Qassa opens read-only and is never saved over", async () => {
  await toHome();
  const file = join(library, "From a newer Qassa.qassa");
  const newer = JSON.stringify({ formatVersion: 99, aiMade: {} });
  writeFileSync(file, newer);
  const snap = await invoke("open_project", { path: file });
  assert.ok(!snap.error, snap.error);
  assert.equal(snap.readOnly, true);
  // Autosave and closing leave the file as it was; saving says why it can't.
  assert.ok(!(await invoke("autosave", {})).error);
  // A refusal comes back as an object with an error, which WebDriver raises.
  const refused = await invoke("save_project", { path: file }).then((r) => r?.error ?? "", (e) => String(e));
  assert.match(refused, /newer version of Qassa/);
  assert.ok(!(await invoke("close_project", {})).error);
  assert.equal(readFileSync(file, "utf8"), newer, "the file was not written over");
  rmSync(file);
});
