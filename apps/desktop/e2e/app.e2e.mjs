// End-to-end test: launches the real Sard app through tauri-driver
// (WebKitWebDriver) and edits a project the way a person would.
//
// Needs a debug build with the UI embedded:
//   pnpm tauri build --debug --no-bundle
// plus tauri-driver and WebKitWebDriver on PATH, ffmpeg, and a display
// (CI uses xvfb-run). Run with: pnpm e2e
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { remote } from "webdriverio";

const root = resolve(import.meta.dirname, "../../..");
const app = process.env.SARD_APP ?? join(root, "target/debug/sard-desktop");
const work = mkdtempSync(join(tmpdir(), "sard-e2e-"));
const TICKS = 705_600_000;

function makeClip(name, color, seconds) {
  const path = join(work, `${name}.mp4`);
  execFileSync("ffmpeg", [
    "-y", "-loglevel", "error",
    "-f", "lavfi", "-i", `color=c=${color}:size=360x640:rate=30:duration=${seconds}`,
    "-f", "lavfi", "-i", `sine=duration=${seconds}`,
    "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", path,
  ]);
  return path;
}

let driver;
let browser;

before(async () => {
  const red = makeClip("red", "red", 4);
  const blue = makeClip("blue", "blue", 2);
  // A fresh data folder, so no recovery file from earlier runs shows up.
  const env = { ...process.env, XDG_DATA_HOME: join(work, "data"), XDG_CONFIG_HOME: join(work, "config") };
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
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then(done, (e) => done({ error: String(e) })),
    cmd,
    args,
  );
const project = () => invoke("get_project", {});
const durations = async () =>
  (await project()).timeline.tracks[0].clips.map((c) => Math.round((c.duration / TICKS) * 10) / 10);

test("imported files appear on the timeline and in the preview", async () => {
  await browser.waitUntil(async () => (await clips()).length === 2, { timeout: 15000 });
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
});

test("split, ripple delete, undo and redo with the keyboard", async () => {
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

  await browser.keys(["Control", "z"]);
  await browser.waitUntil(async () => (await clips()).length === 3);
  await browser.keys(["Control", "Shift", "z"]);
  await browser.waitUntil(async () => (await clips()).length === 2);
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

test("export writes an MP4 of the edited timeline", async () => {
  const out = join(work, "out.mp4");
  const res = await invoke("export_video", { path: out });
  assert.equal(res?.error, undefined);
  await browser.$(".toast-ok").waitForExist({ timeout: 60000 });
  const probe = execFileSync("ffprobe", [
    "-v", "error", "-show_entries", "format=duration:stream=codec_name", "-of", "json", out,
  ]).toString();
  const info = JSON.parse(probe);
  assert.ok(Math.abs(Number(info.format.duration) - 4) < 0.15, `duration ${info.format.duration}`);
  assert.deepEqual(info.streams.map((s) => s.codec_name).sort(), ["aac", "h264"]);
});

test("save writes a project file that opens again", async () => {
  const file = join(work, "test.sard");
  const saved = await invoke("save_project", { path: file });
  assert.equal(saved.projectPath, file);
  assert.equal(saved.dirty, false);
  const json = JSON.parse(readFileSync(file, "utf8"));
  assert.equal(json.formatVersion, 1);
  assert.equal(json.tracks[0].clips.length, 2);

  await invoke("new_project", {});
  await invoke("open_project", { path: file });
  // These calls bypass the UI, so reload it to show the opened project.
  await browser.refresh();
  await browser.waitUntil(async () => (await clips()).length === 2, { timeout: 10000 });
});
