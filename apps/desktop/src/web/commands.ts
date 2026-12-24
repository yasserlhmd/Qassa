// The desktop app's commands, answered in the browser. Editing, drawing
// and the sound mix are the Rust engine itself (engine.ts); files, saving,
// playing and exporting use the browser's own tools. Anything not here
// is a desktop feature: the screens get a clear "in the desktop app" error.

import { emit, type Handler } from "./bridge";
import { engine, type Engine } from "./engine";
import * as media from "./media";
import * as player from "./player";
import * as store from "./store";
import { download, exportVideo } from "./exporter";
import { pickFiles } from "./dialog";
import { timelineEnd } from "../types";
import { WebSession } from "./pkg/qassa_web.js";

type Snap = { timeline: Timeline; projectPath: string | null; dirty: boolean };
type Timeline = { settings: { width: number; height: number }; assets: Record<string, { path: string; duration: number }>; tracks: { clips: unknown[] }[]; captions?: unknown; brand?: unknown };

const S = media.TICKS;
const EXPORTS = "/browser/exports/";
const THUMBS = "/browser/thumbs";

const snap = (e: Engine) => e.snapshot() as Snap;
const ticks = (v: unknown) => Math.round(Number(v ?? 0));

/** Opens every file a project uses, so the engine can draw it. */
async function openMedia(e: Engine, timeline: Timeline): Promise<void> {
  await Promise.all(Object.values(timeline.assets ?? {}).map((a) => media.open(e, a.path).catch(() => false)));
}

function nameFromPath(path: string): string {
  return media.nameOf(path).replace(/\.qassa$/i, "");
}

async function save(e: Engine): Promise<Snap> {
  const s = snap(e);
  const path = s.projectPath;
  if (!path || !s.dirty) return s;
  await store.putProject({ path, name: nameFromPath(path), modified: Date.now() / 1000, json: e.session.timelineJson() });
  return JSON.parse(e.session.savedAs(path)) as Snap;
}

async function unusedPath(name: string): Promise<string> {
  const base = (name.replace(/[/\\:*?"<>|]/g, " ").trim() || "My video").slice(0, 120);
  const taken = new Set((await store.listProjects()).map((p) => p.path));
  for (let n = 1; ; n++) {
    const path = `/browser/projects/${n === 1 ? base : `${base} ${n}`}.qassa`;
    if (!taken.has(path)) return path;
  }
}

const SIZES: Record<string, [number, number]> = { vertical: [1080, 1920], landscape: [1920, 1080], square: [1080, 1080] };

/** Picks out a frame header from engine bytes as the desktop sends them. */
const buffer = (b: Uint8Array) => b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength);

/** Files Qassa writes itself (music, card backgrounds). */
const MADE = "/browser/made/";

/** An engine picture (width, height, RGBA) as a PNG file. */
async function pngOf(bytes: Uint8Array): Promise<Blob> {
  const head = new DataView(bytes.buffer, bytes.byteOffset, 8);
  const canvas = document.createElement("canvas");
  canvas.width = head.getUint32(0, true);
  canvas.height = head.getUint32(4, true);
  const pixels = new Uint8ClampedArray(buffer(bytes) as ArrayBuffer, 8);
  canvas.getContext("2d")!.putImageData(new ImageData(pixels, canvas.width, canvas.height), 0, 0);
  return new Promise((done, fail) => canvas.toBlob((b) => (b ? done(b) : fail(new Error("no picture"))), "image/png"));
}

/** The video's length in seconds. */
const lengthOf = (tl: Timeline) => timelineEnd(tl as unknown as Parameters<typeof timelineEnd>[0]) / S;

let exporting = false;
let cancelled = false;
const exported = new Map<string, Blob>();

async function runExport(e: Engine, path: string, size: number | null): Promise<void> {
  if (exporting) throw new Error("An export is already running.");
  exporting = true;
  cancelled = false;
  player.stop();
  media.setPlaying(false);
  // The screens wait for the call to return before they listen for the end.
  window.setTimeout(async () => {
    let last = -1;
    try {
      const blob = await exportVideo(e, size, (p) => {
        if (p - last >= 0.005 || p >= 1) {
          last = p;
          emit("export-progress", p);
        }
        return !cancelled;
      });
      exported.set(path, blob);
      download(blob, media.nameOf(path));
      emit("export-done", { path, files: [path], error: null, cancelled: false, place: null });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      emit("export-done", { path, files: [], error: msg === "cancelled" ? null : msg, cancelled: msg === "cancelled", place: null });
    } finally {
      exporting = false;
    }
  }, 0);
}

/** What this browser can do, in the shape of the desktop's device screen. */
function deviceView() {
  const cores = navigator.hardwareConcurrency || 4;
  const memoryGb = (navigator as { deviceMemory?: number }).deviceMemory ?? 4;
  return {
    profile: {
      madeAt: Date.now() / 1000, tier: "light", encoder: "webcodecs", encodersTried: [["webcodecs", typeof VideoEncoder !== "undefined"]], failed: [],
      speed: { encodeFps: 0, decodeFps: 0 },
      facts: { os: "Browser", cpu: navigator.userAgent, cores, memoryGb, freeDiskGb: null, onBattery: null, gpus: [], nouveau: false },
    },
    tier: "light",
    verdicts: [],
    tips: ["This is the browser preview. Heavy AI (copied voices, the presenter, 3D characters, the AI pack) is in the desktop app."],
    weak: 0,
  };
}

const notHere = (what: string) => () => {
  throw new Error(`${what} is in the desktop app. The browser preview does not have it yet.`);
};

export const handlers: Record<string, Handler> = {
  // --- The project ---
  async get_project() {
    return snap(await engine());
  },
  async new_project() {
    const e = await engine();
    player.stop();
    return JSON.parse(e.session.empty());
  },
  async create_project({ format, name, captions }) {
    const e = await engine();
    player.stop();
    const size = SIZES[String(format)];
    if (!size) throw new Error(`unknown format ${format}`);
    const empty = JSON.parse(e.session.empty()).timeline as Timeline;
    empty.settings = { ...empty.settings, width: size[0], height: size[1] };
    if (captions) empty.captions = captions;
    const brand = await store.getValue("brand");
    if (brand) empty.brand = brand;
    const path = await unusedPath(String(name ?? ""));
    e.session.start(JSON.stringify(empty), path);
    await store.putProject({ path, name: nameFromPath(path), modified: Date.now() / 1000, json: e.session.timelineJson() });
    return JSON.parse(e.session.savedAs(path));
  },
  async open_project({ path }) {
    const e = await engine();
    const p = await store.getProject(String(path));
    if (!p) throw new Error("This video is not in this browser any more.");
    player.stop();
    const s = JSON.parse(e.session.load(p.json, p.path)) as Snap;
    await openMedia(e, s.timeline);
    return snap(e);
  },
  async list_projects() {
    const all = await store.listProjects();
    return all.map((p) => {
      let duration = 0, width = 1080, height = 1920, clips = 0;
      try {
        const tl = JSON.parse(p.json);
        width = tl.settings?.width ?? width;
        height = tl.settings?.height ?? height;
        for (const t of tl.tracks ?? []) {
          clips += t.clips?.length ?? 0;
          for (const c of t.clips ?? []) duration = Math.max(duration, (c.start ?? 0) + (c.duration ?? 0));
        }
      } catch {
        /* a damaged project still shows */
      }
      return { path: p.path, name: p.name, modified: Math.floor(p.modified * 1000), duration, width, height, clips };
    });
  },
  async rename_project({ name }) {
    const e = await engine();
    const s = snap(e);
    if (!s.projectPath) throw new Error("no project");
    const old = s.projectPath;
    const path = await unusedPath(String(name ?? ""));
    await store.putProject({ path, name: nameFromPath(path), modified: Date.now() / 1000, json: e.session.timelineJson() });
    await store.deleteProject(old);
    return JSON.parse(e.session.savedAs(path));
  },
  async close_project() {
    const e = await engine();
    player.stop();
    media.setPlaying(false);
    await save(e);
    return JSON.parse(e.session.empty());
  },
  async save_project() {
    return save(await engine());
  },
  async autosave() {
    return save(await engine());
  },
  has_recovery: () => false,
  restore_recovery: notHere("Recovery"),
  discard_recovery: () => null,
  async project_thumbnail({ path, maxWidth, maxHeight }) {
    const p = await store.getProject(String(path));
    if (!p) throw new Error("missing");
    // The open video draws its own picture (half a second in, when its first
    // title is up), kept for later. A second engine for the others would
    // double the memory: without a kept picture they get a plain card.
    const kept = THUMBS + p.path;
    const e = await engine();
    if (snap(e).projectPath === p.path && player.clock() === null && !exporting) {
      const picture = await e.render(S / 2, Number(maxWidth) || 160, Number(maxHeight) || 160).catch(() => null);
      if (picture) {
        await media.keepBlob(kept, new Blob([picture as Uint8Array<ArrayBuffer>]));
        return buffer(picture);
      }
    }
    const old = await media.fileFor(kept);
    if (old) return old.arrayBuffer();
    const tl = JSON.parse(p.json);
    const w = Number(maxWidth) || 160;
    const h = Math.round((w * (tl.settings?.height ?? 1920)) / (tl.settings?.width ?? 1080));
    const out = new Uint8Array(8 + w * h * 4);
    const v = new DataView(out.buffer);
    v.setUint32(0, w, true);
    v.setUint32(4, Math.min(h, Number(maxHeight) || h), true);
    out.fill(40, 8);
    for (let i = 8 + 3; i < out.length; i += 4) out[i] = 255;
    return out.buffer.slice(0, 8 + w * Math.min(h, Number(maxHeight) || h) * 4);
  },

  // --- Editing (the engine) ---
  async import_media({ paths }) {
    const e = await engine();
    const list = (paths as string[]) ?? [];
    const ok: string[] = [];
    for (const p of list) if (await media.open(e, p).catch(() => false)) ok.push(p);
    if (ok.length === 0) throw new Error("This browser could not open that file. MP4 (H.264), WebM, MP3, WAV, PNG and JPEG work everywhere.");
    return JSON.parse(e.session.import(JSON.stringify(ok)));
  },
  local_files: ({ paths }) => paths,
  async execute({ command }) {
    return JSON.parse((await engine()).session.execute(JSON.stringify(command)));
  },
  async execute_all({ label, commands, revision }) {
    const e = await engine();
    return JSON.parse(e.session.executeAll(String(label), JSON.stringify(commands ?? []), revision == null ? undefined : Number(revision)));
  },
  // --- The chat and videos from an idea: the engine's word rules ---
  async chat_plan({ request }) {
    return JSON.parse((await engine()).session.chatPlan(String(request ?? "")));
  },
  async chat_diagnose({ symptom }) {
    await engine();
    return JSON.parse(WebSession.chatDiagnose(String(symptom ?? "")));
  },
  /** No language model here: common points, or the chat asks for them. */
  async idea_points_for({ topic, arabic }) {
    await engine();
    return { points: JSON.parse(WebSession.commonPoints(String(topic).slice(0, 300), !!arabic)), byAi: false };
  },
  async idea_questions_for({ brief, lang }) {
    await engine();
    return JSON.parse(WebSession.ideaQuestions(JSON.stringify(brief), String(lang)));
  },
  async idea_answer_for({ brief, id, value }) {
    await engine();
    return JSON.parse(WebSession.ideaAnswer(JSON.stringify(brief), String(id), String(value)));
  },
  async idea_plan_for({ brief, lang }) {
    await engine();
    return JSON.parse(WebSession.ideaPlan(JSON.stringify(brief), String(lang)));
  },
  async idea_check_for({ brief, script }) {
    await engine();
    return JSON.parse(WebSession.ideaCheck(JSON.stringify(brief), JSON.stringify(script)));
  },
  /** No voices here yet: the cards are timed to be read. */
  idea_read_cards: ({ video }) => (video as { cards: unknown[] }).cards.map(() => null),
  async idea_text_video({ video }) {
    const e = await engine();
    const { cards, background } = video as { cards: { picture?: { path: string } | null }[]; background?: number };
    const { width, height } = snap(e).timeline.settings;
    const stamp = Date.now();
    const backdrops: string[] = [];
    for (const [i, card] of cards.entries()) {
      const path = `${MADE}card-${stamp}-${i + 1}.png`;
      // Soft light has no fine detail: half the size looks the same.
      await media.keepBlob(path, await pngOf(WebSession.cardPicture(width >> 1, height >> 1, Number(background ?? 0), i)));
      if (!(await media.open(e, path))) throw new Error("This browser could not draw the background.");
      backdrops.push(path);
      if (card.picture) await media.open(e, card.picture.path).catch(() => false);
    }
    return JSON.parse(e.session.ideaTextVideo(JSON.stringify(video), JSON.stringify(backdrops)));
  },
  async add_music({ mood, seed }) {
    const e = await engine();
    const seconds = lengthOf(snap(e).timeline);
    if (seconds < 1) throw new Error("Add a video first, so the music knows how long to be.");
    const path = `${MADE}qassa-music-${mood}-${seed}-${Math.round(seconds * 1000)}.wav`;
    if (!(await media.fileFor(path))) {
      await media.keepBlob(path, new Blob([buffer(WebSession.musicWav(String(mood), seconds, Number(seed ?? 1))) as ArrayBuffer], { type: "audio/wav" }));
    }
    if (!(await media.open(e, path))) throw new Error("This browser could not open the music.");
    return JSON.parse(e.session.addMusic(path));
  },
  async make_vertical() {
    const e = await engine();
    e.session.makeVertical();
    // The screens listen for the end after the call returns.
    window.setTimeout(() => emit("reframe-done", { error: null, cancelled: false }), 0);
    return null;
  },
  cancel_vertical: () => null,
  async post_check({ whereTo }) {
    const e = await engine();
    emit("post-check-progress", 0);
    const out = JSON.parse(await e.drawn(() => e.session.postCheck(String(whereTo))));
    emit("post-check-progress", 1);
    return out;
  },
  async clip_check({ assets }) {
    const e = await engine();
    const all = snap(e).timeline.assets ?? {};
    const ids = (assets as string[] | undefined)?.length ? (assets as string[]) : Object.keys(all);
    const reports: unknown[] = [];
    for (const id of ids) {
      if (!all[id] || media.kindOf(all[id].path) !== "video") continue;
      reports.push(...JSON.parse(await e.checked(all[id].path, () => e.session.clipCheck(JSON.stringify([id])))));
    }
    return reports;
  },
  safe_area({ whereTo, width, height }) {
    return JSON.parse(WebSession.safeArea(String(whereTo), Number(width), Number(height)));
  },
  async new_id({ prefix }) {
    return (await engine()).session.newId(String(prefix));
  },
  async undo() {
    return JSON.parse((await engine()).session.undo());
  },
  async redo() {
    return JSON.parse((await engine()).session.redo());
  },
  async render_frame({ time, maxWidth, maxHeight }) {
    const e = await engine();
    return buffer(await e.render(ticks(time), Number(maxWidth), Number(maxHeight)));
  },
  async look_previews({ time, size, clips, looks }) {
    const e = await engine();
    return buffer(await e.drawn(() => e.session.lookPreviews(ticks(time), Number(size), JSON.stringify(clips), JSON.stringify(looks))));
  },
  async auto_look({ clip }) {
    const e = await engine();
    return JSON.parse(await e.drawn(() => e.session.autoLook(String(clip))));
  },
  async media_thumbnails({ path, duration, height }) {
    const e = await engine();
    await media.open(e, String(path));
    return buffer(await e.thumbnails(String(path), ticks(duration), Number(height)));
  },
  async media_waveform({ path }) {
    const e = await engine();
    await media.open(e, String(path));
    return buffer(e.waveform(String(path)));
  },

  // --- Playing ---
  async play({ time }) {
    const e = await engine();
    media.setPlaying(true);
    player.play(e, ticks(time));
    return null;
  },
  pause() {
    player.stop();
    media.setPlaying(false);
    return null;
  },
  async sync_audio() {
    player.follow(await engine());
    return null;
  },
  playback_clock: () => player.clock(),

  // --- Export ---
  async export_path() {
    const s = snap(await engine());
    return `${EXPORTS}${s.projectPath ? nameFromPath(s.projectPath) : "My video"}.mp4`;
  },
  async export_video({ path }) {
    await runExport(await engine(), String(path), null);
    return null;
  },
  async export_many({ path, plan }) {
    const p = plan as { video: boolean; size: number | null; shapes: string[] };
    if (!p.video) throw new Error("In the browser preview, export makes the video (MP4). The other files are in the desktop app.");
    await runExport(await engine(), String(path), p.size ?? null);
    return null;
  },
  cancel_export() {
    cancelled = true;
    return null;
  },
  steady_pending: () => false,
  voice_pending: () => false,
  matte_state: () => ({ ready: false, bytes: 0, pending: false }),

  // --- Settings the screens ask for at start ---
  sync_status: () => null,
  sync_project: () => ({ changed: [], conflicts: [], waiting: [] }),
  sync_prefs: () => ({}),
  sync_set_pref: () => null,
  sync_open_elsewhere: () => null,
  update_check: () => null,
  crash_log: () => null,
  device_profile: () => deviceView(),
  device_reset: () => deviceView(),
  async get_brand() {
    return (await store.getValue("brand")) ?? null;
  },
  async save_brand({ brand, apply }) {
    await store.setValue("brand", brand);
    const e = await engine();
    if (apply && snap(e).projectPath) {
      const tl = JSON.parse(e.session.timelineJson());
      void tl;
    }
    return snap(e);
  },
  brand_profiles: () => ({ active: null, profiles: [] }),
  series_list: () => ({ list: [] }),
  stock_state: () => ({ on: false, pexels: false, pixabay: false }),
  ai_models: () => ({ models: [], memoryGb: null, tier: "light", folder: null, service: null, ownChosen: false }),
  captions_model: () => ({ ready: false, bytes: 0 }),
  shorts_model: () => ({ ready: false, available: false, bytes: 0 }),
  tts_voices: () => [],
  voice_profiles: notHere("Your voice"),
  presenter_state: notHere("Your presenter"),

  // --- Plugins: files, links, the window ---
  async "plugin:dialog|open"({ options }) {
    const o = (options ?? {}) as { multiple?: boolean; filters?: { extensions: string[] }[] };
    const paths = await pickFiles(o.filters ?? [], !!o.multiple);
    if (paths.length === 0) return null;
    return o.multiple ? paths : paths[0];
  },
  "plugin:dialog|save"({ options }) {
    const o = (options ?? {}) as { defaultPath?: string };
    return `${EXPORTS}${media.nameOf(o.defaultPath ?? "Qassa file")}`;
  },
  "plugin:dialog|message"({ message }) {
    window.alert(String(message ?? ""));
    return "Ok";
  },
  "plugin:dialog|ask"({ message }) {
    return window.confirm(String(message ?? ""));
  },
  "plugin:dialog|confirm"({ message }) {
    return window.confirm(String(message ?? ""));
  },
  "plugin:opener|open_url"({ url }) {
    window.open(String(url), "_blank", "noopener");
    return null;
  },
  "plugin:opener|open_path"({ path }) {
    const blob = exported.get(String(path));
    if (blob) download(blob, media.nameOf(String(path)));
    return null;
  },
  "plugin:opener|reveal_item_in_dir"({ path }) {
    const p = String(path);
    const blob = exported.get(p);
    if (blob) download(blob, media.nameOf(p));
    return null;
  },
  "plugin:window|set_title"({ value }) {
    document.title = String(value ?? "Qassa");
    return null;
  },
  "plugin:barcode-scanner|scan": notHere("Scanning a code"),
};

const seen = new Set<string>();
/** A command the browser does not answer yet (logged once, for whoever builds next). */
export function missing(cmd: string): void {
  if (cmd.startsWith("plugin:window|") || cmd.startsWith("plugin:webview|")) return;
  if (!seen.has(cmd)) {
    seen.add(cmd);
    console.info(`[Qassa web] not in the browser yet: ${cmd}`);
  }
}

void S;
