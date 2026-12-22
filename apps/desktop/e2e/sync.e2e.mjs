// End-to-end test for "Your devices": the real Qassa app pairs with a
// second, headless device (crates/qassa-sync/examples/peer.rs) over the
// loopback test network, then projects travel both ways and the app warns
// when a video is open on the other device.
//
// Needs the same debug app build as app.e2e.mjs, plus the peer example:
//   cargo build -p qassa-sync --example peer
import { spawn, execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { remote } from "webdriverio";

const root = resolve(import.meta.dirname, "../../..");
const app = process.env.QASSA_APP ?? join(root, "target/debug/qassa-desktop");
const peerBin = process.env.QASSA_PEER ?? join(root, "target/debug/examples/peer");
const work = mkdtempSync(join(tmpdir(), "qassa-sync-e2e-"));
const library = join(work, "library");
const book = join(work, "book");
const other = join(work, "laptop");
mkdirSync(book);

let driver;
let browser;
let peer;
let peerOut = "";

before(async () => {
  const clip = join(work, "red.mp4");
  execFileSync("ffmpeg", [
    "-y", "-loglevel", "error",
    "-f", "lavfi", "-i", "color=c=red:size=360x640:rate=30:duration=2",
    "-f", "lavfi", "-i", "sine=duration=2",
    "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", clip,
  ]);
  const env = {
    ...process.env,
    XDG_DATA_HOME: join(work, "data"),
    XDG_CONFIG_HOME: join(work, "config"),
    XDG_CACHE_HOME: join(work, "cache"),
    QASSA_PROJECTS_DIR: library,
    QASSA_SYNC_NETWORK: "test",
    QASSA_SYNC_TEST_BOOK: book,
    QASSA_FAKE_SPEECH: "1",
    QASSA_FAKE_THINK: "1",
  };
  driver = spawn("tauri-driver", [], { env, stdio: ["ignore", "ignore", "inherit"] });
  await new Promise((r) => setTimeout(r, 1500));
  browser = await remote({
    hostname: "127.0.0.1",
    port: 4444,
    logLevel: "error",
    capabilities: {
      browserName: "wry",
      "wdio:enforceWebDriverClassic": true,
      "tauri:options": { application: app, args: [clip] },
    },
  });
});

after(async () => {
  peer?.kill();
  await browser?.deleteSession().catch(() => {});
  driver?.kill();
});

const $id = (id) => browser.$(`[data-testid="${id}"]`);
const text = (sel) => browser.execute((sel) => document.querySelector(sel)?.innerText ?? null, sel);
const waitFor = (fn, msg, timeout = 30000) => browser.waitUntil(fn, { timeout, interval: 300, timeoutMsg: msg });

function startPeer(args) {
  peer = spawn(peerBin, [other, "Laptop", ...args], {
    env: { ...process.env, QASSA_SYNC_TEST_BOOK: book, RUST_LOG: "warn" },
    stdio: ["ignore", "pipe", "inherit"],
  });
  peer.stdout.on("data", (d) => (peerOut += d.toString()));
}

test("a code from someone else's device asks first, and Cancel joins nothing", async () => {
  // The clip opens as a saved project; go back to Home.
  await waitFor(async () => existsSync(join(library, "red.qassa")), "the project was never saved");
  await $id("to-studio").click();
  await $id("back").click();
  await $id("home-settings").click();
  await $id("home-sync").click();
  await (await $id("your-devices")).waitForExist({ timeout: 10000 });
  // A device that is not the person's shows a code (it says yes to anyone).
  const strangerDir = join(work, "stranger");
  let strangerOut = "";
  const stranger = spawn(peerBin, [strangerDir, "Stranger", "invite", "--seconds", "120"], {
    env: { ...process.env, QASSA_SYNC_TEST_BOOK: book, RUST_LOG: "warn" },
    stdio: ["ignore", "pipe", "inherit"],
  });
  stranger.stdout.on("data", (d) => (strangerOut += d.toString()));
  try {
    await waitFor(async () => /CODE [\d ]{11}/.test(strangerOut), `the stranger never showed a code: ${strangerOut}`);
    const strangerCode = /CODE ([\d ]{11})/.exec(strangerOut)[1];
    await $id("sync-have-code").click();
    await $id("sync-code-input").setValue(strangerCode);
    await $id("sync-join").click();
    // Before anything is copied: "Join Stranger?" and what would be copied.
    const confirm = await $id("sync-confirm");
    await confirm.waitForExist({ timeout: 60000 });
    assert.match(await text('[data-testid="sync-confirm"]'), /Join Stranger\?/);
    assert.match(await text('[data-testid="sync-confirm"]'), /videos will be copied to Stranger/);
    await $id("sync-confirm-no").click();
    await (await $id("sync-add")).waitForExist({ timeout: 10000 });
    assert.equal(await $id("sync-devices").isExisting(), false, "not paired with anyone");
    await browser.pause(3000);
    assert.ok(!existsSync(join(strangerDir, "projects", "red.qassa")), "nothing reached the stranger");
  } finally {
    stranger.kill();
  }
});

test("a second device joins with the code after the person allows it", async () => {
  await (await $id("your-devices")).waitForExist({ timeout: 10000 });
  await $id("sync-add").click();
  const code = await $id("sync-code");
  await code.waitForExist({ timeout: 30000 });
  const shown = (await text('[data-testid="sync-code"]')).replace(/\D/g, "");
  assert.equal(shown.length, 9, `a 9-digit code, got ${shown}`);

  startPeer(["join", shown, "--open", "Beach.qassa", "--seconds", "300"]);
  // The app asks before letting the laptop in.
  const ask = await $id("sync-ask");
  await ask.waitForExist({ timeout: 60000 });
  assert.match(await text('[data-testid="sync-ask"]'), /Laptop/);
  await $id("sync-allow").click();
  await waitFor(async () => peerOut.includes("JOINED"), `the peer never joined: ${peerOut}`);
  await waitFor(
    async () => ((await text('[data-testid="sync-devices"]')) ?? "").includes("Laptop"),
    "the laptop never showed in the device list",
  );
});

test("the project reaches the laptop, and a laptop project reaches the app", async () => {
  const peerProjects = join(other, "projects");
  await waitFor(async () => existsSync(join(peerProjects, "red.qassa")), "red.qassa never reached the laptop", 60000);
  // Someone makes a new video on the laptop.
  copyFileSync(join(peerProjects, "red.qassa"), join(peerProjects, "Beach.qassa"));
  await waitFor(async () => readdirSync(library).includes("Beach.qassa"), "Beach.qassa never reached the app", 60000);
  await $id("sync-done").click();
  const card = await browser.$(".project-card*=Beach");
  await card.waitForExist({ timeout: 30000 });
});

test("opening a video that is open on the laptop warns first", async () => {
  // Presence travels with the next sync round.
  await $id("home-settings").click();
  await $id("home-sync").click();
  await $id("sync-now").click();
  await $id("sync-done").click();
  await (await $id("your-devices")).waitForExist({ reverse: true, timeout: 5000 });
  await browser.pause(3000);
  await browser.$(".project-card*=Beach").click();
  const warn = await $id("sync-open-elsewhere");
  await warn.waitForExist({ timeout: 20000 });
  assert.match(await text('[data-testid="sync-open-elsewhere"]'), /Laptop/);
  await $id("sync-open-anyway").click();
  await waitFor(async () => (await browser.$$(".clip")).length === 1, "the video never opened");
});
