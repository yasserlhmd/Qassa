import { invoke } from "@tauri-apps/api/core";
import type { AudioSetup, Brand, BrandProfiles, Palette, CaptionStyle, Command, Id, Library, Look, Snapshot, Time } from "./types";
import type { ClipReport, Credit, FigureKind, FigureLook, PluginInfo, PostReport, Stage, StageStyle } from "./types";
import type { Moment } from "./shortsMath";
import type { Outline } from "./outlineMath";
import type { ChatPlan } from "./chatRun";
import type { Strength, StyleApplied, StyleCard, StyleLine, StyleRecipe } from "./styleMath";
import type { Series } from "./seriesMath";
import type { PresenterState, WordsSource } from "./presenterMath";
import type { VoiceState, WordNote } from "./voiceMath";

/** Engine frames: width and height as u32 little-endian, then RGBA. */
function toImage(buf: ArrayBuffer): ImageData {
  const view = new DataView(buf);
  const w = view.getUint32(0, true);
  const h = view.getUint32(4, true);
  return new ImageData(new Uint8ClampedArray(buf, 8, w * h * 4), w, h);
}

export const WAVE_PER_SECOND = 50;

export interface FontInfo {
  id: string;
  family: string;
  name: { en: string; ar: string };
  style: string;
  /** Has Arabic letters (else English letters only). */
  arabic: boolean;
  builtIn: boolean;
  downloaded: boolean;
}
export interface FontProgress { id: string; progress: number }
export interface CaptionLine { asset: string; first: number; count: number; start: Time; end: Time; text: string }
export interface CaptionsProgress { stage: "download" | "listen"; progress: number }
export interface TextWord { asset: string; index: number; text: string; start: Time; end: Time; filler: boolean }
export interface CutEffect { count: number; saved: Time }
export type Span = [Time, Time];
export interface Cleanup {
  pauses: CutEffect;
  fillers: CutEffect;
  takes: CutEffect;
  /** Where each clean-up would cut, in timeline time. */
  pausesAt: Span[];
  fillersAt: Span[];
  takesAt: Span[];
}
export interface CaptionsDone { error: string | null; cancelled: boolean; words: number }

/** A voice that can read text aloud; missing = bytes still to download. */
export interface TtsVoice { id: string; name: string; language: string; female: boolean; bytes: number; licence: string; free: boolean; missing: number }
export interface PostKitView {
  title: string;
  description: string;
  chapters: { at: Time; title: string }[];
  hashtags: string[];
  /** "rules" or "ai". */
  by: string;
  chapterText: string;
  hashtagText: string;
  fullText: string;
}
export interface SearchHit { start: Time; end: Time; asset: string; before: string; said: string; after: string }
export interface FoundVideo { name: string; path: string; hits: SearchHit[] }
export type CoverShape = "wide" | "tall" | "square";
export interface CoverMoment { at: Time; score: number; face: [number, number] | null }
export interface PostKitDone { kit: PostKitView | null; error: string | null; cancelled: boolean }
export interface ThinkState { ready: boolean; available: boolean; bytes: number; own?: boolean }
export interface ShortsProgress {
  stage: "download" | "think";
  progress: number;
  /** The graphics card doing the work; null or absent on the processor. */
  device?: string | null;
}
export interface ShortsDone { moments: Moment[]; smart: boolean; error: string | null; cancelled: boolean }
export interface Thumbs { interval: number; frames: ImageData[] }

/** Header: count u32, interval i64 (ticks), width u32, height u32, all LE. */
export function toThumbs(buf: ArrayBuffer): Thumbs {
  const view = new DataView(buf);
  const count = view.getUint32(0, true);
  const interval = Number(view.getBigInt64(4, true));
  const w = view.getUint32(12, true);
  const h = view.getUint32(16, true);
  const size = w * h * 4;
  const frames: ImageData[] = [];
  for (let i = 0; i < count && size > 0; i++)
    frames.push(new ImageData(new Uint8ClampedArray(buf, 20 + i * size, size), w, h));
  return { interval, frames };
}

export type VideoFormat = "vertical" | "landscape" | "square";

export interface ProjectSummary {
  path: string; name: string; modified: number;
  duration: Time; width: number; height: number; clips: number;
}

/** Built-in sync: one device in "Your devices". */
export interface SyncDevice { id: string; name: string; platform: string; me: boolean; online: boolean; lastSync: number | null; problem: string | null }
export interface SyncInvite { code: string; qr: string; secondsLeft: number }
export interface SyncView {
  ready: boolean; enabled: boolean; localOnly: boolean; network: string;
  devices: SyncDevice[]; syncing: boolean; got: number; toGet: number; invite: SyncInvite | null;
}
/** What arrived from another device. */
export interface SyncApplied { changed: string[]; conflicts: string[]; waiting: string[] }
export interface SyncJoinRequest { id: string; name: string; platform: string }

/** What the 3D panel offers (stage_catalogue). */
export interface StageNamed { id: string; en: string; ar: string }
export interface StageCatalogue {
  scenes: (StageNamed & { useEn: string; useAr: string })[];
  figures: (StageNamed & { look: FigureLook })[];
  places: StageNamed[];
  props: StageNamed[];
  styles: StageStyle[];
  skins: string[]; hairs: string[]; cloths: string[];
  blender: string | null;
}
export interface StageUnderstood { stage: Stage; unknown: string[]; changed: boolean }

export const api = {
  // 3D scenes
  stageCatalogue: () => invoke<StageCatalogue>("stage_catalogue"),
  stageReadyScene: (readyId: string, id: string, at: Time, seconds: number) => invoke<Stage>("stage_ready_scene", { readyId, id, at, seconds }),
  stageUnderstand: (text: string, stage: Stage | null, id: string, at: Time, seconds: number) =>
    invoke<StageUnderstood>("stage_understand", { text, stage, id, at, seconds }),
  stageFromPhoto: (path: string, kind: FigureKind, seconds: number | null) => invoke<FigureLook>("stage_from_photo", { path, kind, seconds }),
  stageCheckModel: (path: string) => invoke<void>("stage_check_model", { path }),
  stageOpenInBlender: (id: string, at: Time) => invoke<string>("stage_open_in_blender", { id, at }),
  // Updates (only where Qassa updates itself)
  updateCheck: () => invoke<{ version: string; current: string; notes: string | null } | null>("update_check"),
  updateInstall: () => invoke<void>("update_install"),
  // Copy a style
  stylePresets: (lang: string) => invoke<StyleCard[]>("style_presets", { lang }),
  styleDescribe: (recipe: StyleRecipe, lang: string) => invoke<StyleLine[]>("style_describe", { recipe, lang }),
  styleStudy: (path: string, lang: string) => invoke<StyleCard>("style_study", { path, lang }),
  styleStop: () => invoke<void>("style_stop"),
  styleApply: (recipe: StyleRecipe, strength: Strength, parts: string[]) =>
    invoke<{ snap: Snapshot; applied: StyleApplied }>("style_apply", { recipe, strength, parts }),
  styleSave: (recipe: StyleRecipe, path: string) => invoke<string>("style_save", { recipe, path }),
  styleOpen: (path: string, lang: string) => invoke<StyleCard>("style_open", { path, lang }),
  syncStatus: () => invoke<SyncView | null>("sync_status"),
  syncInvite: () => invoke<SyncInvite>("sync_invite"),
  syncCancelInvite: () => invoke<void>("sync_cancel_invite"),
  syncAnswer: (allow: boolean) => invoke<void>("sync_answer", { allow }),
  /** Joins the devices of whoever shows this code; returns that device's name. */
  /** Reaches the device showing `code`; returns its name. Joins nothing until syncJoinFinish(true). */
  syncJoin: (code: string) => invoke<string>("sync_join", { code }),
  syncJoinFinish: (join: boolean) => invoke<string>("sync_join_finish", { join }),
  syncNow: () => invoke<void>("sync_now"),
  syncRemove: (id: string) => invoke<void>("sync_remove", { id }),
  syncRename: (name: string) => invoke<void>("sync_rename", { name }),
  syncSetLocalOnly: (localOnly: boolean) => invoke<void>("sync_set_local_only", { localOnly }),
  /** Tells sync which project is open here, so changes from elsewhere wait. */
  syncProject: (opened: string | null, closed: string | null) => invoke<SyncApplied>("sync_project", { opened, closed }),
  syncOpenElsewhere: (path: string) => invoke<string | null>("sync_open_elsewhere", { path }),
  syncSetPref: (key: string, value: unknown) => invoke<void>("sync_set_pref", { key, value }),
  syncPrefs: () => invoke<Record<string, unknown>>("sync_prefs"),
  getProject: () => invoke<Snapshot>("get_project"),
  importMedia: (paths: string[]) => invoke<Snapshot>("import_media", { paths }),
  /** Picked files copied into Qassa's folder on a phone (see pick.ts). */
  localFiles: (paths: string[]) => invoke<string[]>("local_files", { paths }),
  execute: (command: Command) => invoke<Snapshot>("execute", { command }),
  newId: (prefix: string) => invoke<string>("new_id", { prefix }),
  undo: () => invoke<Snapshot>("undo"),
  redo: () => invoke<Snapshot>("redo"),
  play: (time: Time) => invoke<void>("play", { time: Math.round(time) }),
  pause: () => invoke<void>("pause"),
  syncAudio: () => invoke<void>("sync_audio"),
  exportVideo: (path: string) => invoke<void>("export_video", { path }),
  exportMany: (path: string, plan: ExportPlan) => invoke<void>("export_many", { path, plan }),
  cancelExport: () => invoke<void>("cancel_export"),
  newProject: () => invoke<Snapshot>("new_project"),
  /** Where these words were said, in every video in the library. */
  searchLibrary: (query: string) => invoke<FoundVideo[]>("search_library", { query }),
  openProject: (path: string) => invoke<Snapshot>("open_project", { path }),
  saveProject: (path: string) => invoke<Snapshot>("save_project", { path }),
  autosave: () => invoke<Snapshot>("autosave"),
  listProjects: () => invoke<ProjectSummary[]>("list_projects"),
  /** Starts saving a teleprompter recording ("webm" or "mp4"); gives the id its pieces go with. */
  recordingStart: (ext: string) => invoke<string>("recording_start", { ext }),
  /** Adds the next piece of a recording to its file (send them one after another, in order). */
  recordingAppend: (id: string, bytes: Uint8Array) => invoke<void>("recording_append", bytes, { headers: { id } }),
  /** Ends a recording; gives where it was saved ("Recording N.<ext>" in the library). */
  recordingFinish: (id: string) => invoke<string>("recording_finish", { id }),
  /** Throws an unfinished recording away. */
  recordingCancel: (id: string) => invoke<void>("recording_cancel", { id }),
  /** Where the crash log is, or null when nothing has crashed. */
  crashLog: () => invoke<string | null>("crash_log"),
  createProject: (format: VideoFormat, name: string, captions?: CaptionStyle) =>
    invoke<Snapshot>("create_project", { format, name, captions: captions ?? null }),
  /** The frame at `time` in each look, as small pictures. */
  async lookPreviews(time: Time, size: number, clips: Id[], looks: (Look | null)[]): Promise<ImageData[]> {
    const buf = await invoke<ArrayBuffer>("look_previews", { time: Math.round(time), size, clips, looks });
    const v = new DataView(buf);
    const [n, w, h] = [v.getUint32(0, true), v.getUint32(4, true), v.getUint32(8, true)];
    return Array.from({ length: n }, (_, i) => new ImageData(new Uint8ClampedArray(buf, 12 + i * w * h * 4, w * h * 4), w, h));
  },
  autoLook: (clip: Id) => invoke<Look>("auto_look", { clip }),
  /** Saves a look's colours as a .cube file in the Exports folder; its path. */
  saveLookCube: (look: Look) => invoke<string>("save_look_cube", { look }),
  /** Checks a .cube grade and keeps a copy with Qassa's files; the copy's path. */
  importLut: (path: string) => invoke<string>("import_lut", { path }),
  /** Puts a copy of the clip that plays backwards in its place. */
  reverseClip: (clip: Id) => invoke<Snapshot>("reverse_clip", { clip }),
  /** Pins a title or sticker to what moves under it: the face, a point (parts of the frame), or what moves most. */
  pinTo: (id: Id, point: [number, number] | null, face = false) => invoke<Snapshot>("pin_to", { id, point, face }),
  groupClips: (clips: Id[], name?: string) => invoke<Snapshot>("group_clips", { clips, name: name ?? null }),
  ungroup: (clip: Id) => invoke<Snapshot>("ungroup", { clip }),
  listPlugins: () => invoke<PluginInfo[]>("list_plugins"),
  installPlugin: (path: string) => invoke<PluginInfo>("install_plugin", { path }),
  uninstallPlugin: (id: string) => invoke<void>("uninstall_plugin", { id }),
  matteState: () => invoke<{ ready: boolean; bytes: number; pending: boolean }>("matte_state"),
  prepareBackground: () => invoke<void>("prepare_background"),
  cancelBackground: () => invoke<void>("cancel_background"),
  steadyPending: () => invoke<boolean>("steady_pending"),
  prepareSteady: () => invoke<void>("prepare_steady"),
  cancelSteady: () => invoke<void>("cancel_steady"),
  getBrand: () => invoke<Brand | null>("get_brand"),
  saveBrand: (brand: Brand, apply: boolean) => invoke<Snapshot>("save_brand", { brand, apply }),
  // Brand profiles and colours from a picture
  brandProfiles: () => invoke<BrandProfiles>("brand_profiles"),
  brandProfileSave: (id: string, name: string, brand: Brand, apply: boolean) =>
    invoke<[BrandProfiles, Snapshot]>("brand_profile_save", { id, name, brand, apply }),
  brandProfileUse: (id: string, apply: boolean) => invoke<[BrandProfiles, Snapshot]>("brand_profile_use", { id, apply }),
  brandProfileDelete: (id: string) => invoke<BrandProfiles>("brand_profile_delete", { id }),
  brandPalettes: (path: string) => invoke<Palette[]>("brand_palettes", { path }),
  seriesList: () => invoke<{ list: Series[] }>("series_list").then((s) => s.list),
  seriesSave: (series: Series) => invoke<{ list: Series[] }>("series_save", { series }).then((s) => s.list),
  seriesDelete: (id: string) => invoke<{ list: Series[] }>("series_delete", { id }).then((s) => s.list),
  /** Makes and opens episode `number` of a series; an empty title is "Episode N". */
  seriesNewEpisode: (id: string, number: number, title: string) => invoke<Snapshot>("series_new_episode", { id, number, title }),
  /** The frame of a new video, once its clips say which way they were filmed. */
  setShape: (snap: Snapshot, shape: VideoFormat) => {
    const [width, height] = shape === "landscape" ? [1920, 1080] : shape === "square" ? [1080, 1080] : [1080, 1920];
    return invoke<Snapshot>("execute", { command: { command: "reframe", settings: { ...snap.timeline.settings, width, height }, framing: [] } });
  },
  renameProject: (name: string) => invoke<Snapshot>("rename_project", { name }),
  closeProject: () => invoke<Snapshot>("close_project"),
  exportPath: () => invoke<string>("export_path"),
  saveCaptions: (format: "srt" | "vtt") => invoke<string>("save_captions", { format }),
  async projectThumbnail(path: string, maxWidth: number, maxHeight: number): Promise<ImageData> {
    return toImage(await invoke<ArrayBuffer>("project_thumbnail", { path, maxWidth, maxHeight }));
  },
  /** Evenly spaced pictures along a media file. */
  async mediaThumbnails(path: string, duration: Time, height: number): Promise<Thumbs> {
    const buf = await invoke<ArrayBuffer>("media_thumbnails", { path, duration: Math.round(duration), height });
    return toThumbs(buf);
  },
  /** Loudness peaks, WAVE_PER_SECOND per second, 0 to 255. */
  deviceProfile(again = false): Promise<DeviceView> {
    return invoke("device_profile", { again });
  },
  deviceReset(): Promise<DeviceView> {
    return invoke("device_reset");
  },
  async mediaWaveform(path: string, audio?: AudioSetup): Promise<Uint8Array> {
    return new Uint8Array(await invoke<ArrayBuffer>("media_waveform", { path, track: audio?.track ?? 0, ears: audio?.ears ?? "both" }));
  },
  /** Timeline time being heard now, or null when no sound is playing. */
  playbackClock: () => invoke<number | null>("playback_clock"),
  musicPreview: (mood: string, seed: number) => invoke<ArrayBuffer>("music_preview", { mood, seed }),
  sfxPreview: (effect: string) => invoke<ArrayBuffer>("sfx_preview", { effect }),
  /** One effect at a moment, or (no effect) a whoosh on every cut and a pop on every title. */
  addSoundEffects: (effect?: string, at?: Time) => invoke<{ snap: Snapshot; placed: number }>("add_sound_effects", { effect: effect ?? null, at: at ?? null }),
  addMusic: (mood: string, seed: number) => invoke<Snapshot>("add_music", { mood, seed }),
  /** The starter library: shapes, cards, stickers, sounds and more. */
  library: () => invoke<Library>("library"),
  /** A text file from the library (an SVG or a template), by its path in the library. */
  librarySound: (file: string) => invoke<ArrayBuffer>("library_sound", { file }),
  libraryFile: (file: string) => invoke<string>("library_file", { file }),
  /** Fonts people can pick for their words, Arabic ones first. */
  fontsList: () => invoke<FontInfo[]>("fonts_list"),
  /** Downloads a font (progress as "font-download" events). */
  fontDownload: (id: string) => invoke<FontInfo>("font_download", { id }),
  /** A downloaded (or built-in) font's bold file, to show its name in it. */
  fontFile: (id: string) => invoke<ArrayBuffer>("font_file", { id }),
  /** Puts a library sound on the "Sound effects" track at `at`. */
  addLibrarySound: (file: string, at: Time) => invoke<Snapshot>("add_library_sound", { file, at }),
  aiModels: () => invoke<AiModelsState>("ai_models"),
  aiUse: (id: string) => invoke<AiModelsState>("ai_use", { id }),
  aiDelete: (id: string) => invoke<AiModelsState>("ai_delete", { id }),
  aiServiceTest: (form: ServiceForm) => invoke<void>("ai_service_test", { form }),
  aiServiceSave: (form: ServiceForm) => invoke<AiModelsState>("ai_service_save", { form }),
  aiServiceForget: () => invoke<AiModelsState>("ai_service_forget"),
  captionsModel: () => invoke<{ ready: boolean; bytes: number }>("captions_model"),
  /** Starts in the background; see CaptionsProgress / CaptionsDone events. */
  addCaptions: (language: string | null) => invoke<void>("add_captions", { language }),
  cancelCaptions: () => invoke<void>("cancel_captions"),
  /** Starts in the background; see "translate-progress" / "translate-done". */
  translateCaptions: (to: string) => invoke<void>("translate_captions", { to }),
  cancelTranslate: () => invoke<void>("cancel_translate"),
  /** Smart: written in the background (see "postkit-progress" / "postkit-done") and this gives null. */
  postKit: (smart: boolean) => invoke<PostKitView | null>("post_kit", { smart }),
  cancelPostKit: () => invoke<void>("cancel_post_kit"),
  coverMoments: () => invoke<CoverMoment[]>("cover_moments"),
  coverPreview: (at: Time, text: string, shape: CoverShape, top: boolean) => invoke<ArrayBuffer>("cover_preview", { at, text, shape, top }),
  /** Saves the cover in Exports; gives its path. */
  saveCover: (at: Time, text: string, shape: CoverShape, top: boolean) => invoke<string>("save_cover", { at, text, shape, top }),
  ttsVoices: () => invoke<TtsVoice[]>("tts_voices"),
  /** Starts in the background; see "tts-progress" / "tts-done". With `at` it goes on the timeline. */
  ttsSpeak: (text: string, voice: string, speed: number, at: Time | null) => invoke<void>("tts_speak", { text, voice, speed, at }),
  ttsCancel: () => invoke<void>("tts_cancel"),
  ttsPreview: () => invoke<ArrayBuffer>("tts_preview"),
  captionLines: () => invoke<CaptionLine[]>("caption_lines"),
  importSubtitles: (path: string) => invoke<Snapshot>("import_subtitles", { path }),
  addOnTop: (path: string, at: Time) => invoke<Snapshot>("add_on_top", { path, at }),
  exportHandoff: (format: "fcpxml" | "otio" | "mlt") => invoke<string>("export_handoff", { format }),
  editCaptionLine: (asset: string, first: number, count: number, text: string) =>
    invoke<Snapshot>("edit_caption_line", { asset, first, count, text }),
  transcriptWords: () => invoke<TextWord[]>("transcript_words"),
  cleanupSummary: () => invoke<Cleanup>("cleanup_summary"),
  removePauses: () => invoke<Snapshot>("remove_pauses"),
  removeFillers: () => invoke<Snapshot>("remove_fillers"),
  removeTakes: () => invoke<Snapshot>("remove_takes"),
  freezeFrame: (at: Time, seconds?: number) => invoke<Snapshot>("freeze_frame", { at, seconds }),
  voiceStart: () => invoke<void>("voice_start"),
  voiceLevel: () => invoke<{ peak: number; seconds: number; error: string | null }>("voice_level"),
  voiceStop: (at: Time) => invoke<Snapshot>("voice_stop", { at }),
  voiceCancel: () => invoke<void>("voice_cancel"),
  makeSlideshow: (clips: Id[], seconds: number) => invoke<Snapshot>("make_slideshow", { clips, seconds }),
  switchCameras: (wide: Id | null) => invoke<{ snap: Snapshot; cameras: number; shots: number; unsure: boolean }>("switch_cameras", { wide }),
  cutToBeats: () => invoke<{ snap: Snapshot; bpm: number; clips: number }>("cut_to_beats"),
  /** Cuts words, named by file and word number, out of the video. */
  cutWords: (words: [string, number][]) => invoke<Snapshot>("cut_words", { words }),
  /** Starts in the background; see "reframe-progress" / "reframe-done" events. */
  makeVertical: () => invoke<void>("make_vertical"),
  chatPlan: (request: string) => invoke<ChatPlan>("chat_plan", { request }),
  chatDiagnose: (symptom: string) => invoke<{ topics: string[]; by: string }>("chat_diagnose", { symptom }),
  shortsModel: () => invoke<ThinkState>("shorts_model"),
  /** Starts in the background; see ShortsProgress / ShortsDone events. */
  findShorts: (smart: boolean) => invoke<void>("find_shorts", { smart }),
  cancelShorts: () => invoke<void>("cancel_shorts"),
  /** Opens a new project made from the moment (pauses removed). */
  makeShort: (moment: Moment) => invoke<Snapshot>("make_short", { moment }),
  storyOutline: () => invoke<Outline>("story_outline"),
  /** Saves a first-click test result; returns where. */
  saveClickTest: (json: string) => invoke<string>("save_click_test", { json }),
  cancelVertical: () => invoke<void>("cancel_vertical"),
  /** Cleans voices set to be cleaned, in the background; ends with "voice-done". */
  prepareVoice: () => invoke<void>("prepare_voice"),
  voicePending: () => invoke<boolean>("voice_pending"),
  hasRecovery: () => invoke<boolean>("has_recovery"),
  restoreRecovery: () => invoke<Snapshot>("restore_recovery"),
  discardRecovery: () => invoke<void>("discard_recovery"),
  /** Returns the composited frame; header is width, height as u32 LE. */
  async renderFrame(time: Time, maxWidth: number, maxHeight: number): Promise<ImageData> {
    const buf = await invoke<ArrayBuffer>("render_frame", {
      time: Math.round(time), maxWidth, maxHeight,
    });
    return toImage(buf);
  },
};

export interface ExportDone { path: string; files?: string[]; error: string | null; cancelled: boolean; /** Where the phone's gallery shows it ("Movies/Qassa/Trip.mp4" on Android). */ place?: string | null }
export interface ExportPlan {
  video: boolean; size: number | null; shapes: string[]; audio: boolean; gif: boolean; cover: boolean; captions: boolean; targetMb: number | null; at: Time;
  // Try two hooks: two or more make one video per hook, "(Hook A)", "(Hook B)"…
  hooks?: { text: string; opening: string | null; letter?: string }[];
}

export interface AiModelRow { id: string; job: string; bytes: number; size: string; suggested: boolean; ready: boolean; partial: number; chosen: boolean }
export type Tier = "basic" | "light" | "standard" | "strong" | "workstation";
export type Level = "fast" | "slower" | "lighter" | "notHere";
export interface Verdict { feature: string; level: Level; model: string | null; minutesPer10: number | null }
export interface DeviceGpu { name: string; vendor: string; discrete: boolean; memoryGb: number | null }
export interface DeviceProfile {
  madeAt: number; tier: Tier | null; encoder: string; encodersTried: [string, boolean][]; failed: string[];
  speed: { encodeFps: number; decodeFps: number };
  facts: { os: string; cpu: string; cores: number; memoryGb: number; freeDiskGb: number | null; onBattery: boolean | null; gpus: DeviceGpu[]; nouveau: boolean };
}
export interface DeviceView { profile: DeviceProfile; tier: Tier; verdicts: Verdict[]; tips: string[]; weak: number }
export interface ServiceState { baseUrl: string; model: string; hasKey: boolean; local: boolean }
export interface AiModelsState {
  models: AiModelRow[]; memoryGb: number | null; tier: Tier; folder: string | null;
  service: ServiceState | null; ownChosen: boolean;
}
/** `key` undefined keeps the saved key; "" removes it. */
export interface ServiceForm { baseUrl: string; model: string; key?: string }

// Ad maker
import type { AdBrief, AdHook, AdIssue, AdLang, AdPlan, AdQuestion, AdScript, AdVariant, Angle, CheckContext, Draft, PhotoFacts, Placement, ProductCard, Shape } from "./adsMath";
export interface AdSeeProgress { stage: "download" | "see"; progress: number }
export const adsApi = {
  /** The product page's HTML (only that one link). */
  fetchPage: (url: string) => invoke<string>("ads_fetch_page", { url }),
  readPage: (html: string, url: string | null) => invoke<ProductCard>("ads_read_page", { html, url }),
  readText: (text: string) => invoke<ProductCard>("ads_read_text", { text }),
  /** What product photos show, read on this computer (see "ads-see-progress"). */
  readPhotos: (photos: string[], arabic: boolean, job: number) => invoke<PhotoFacts>("ads_read_photos", { photos, arabic, job }),
  /** Stops reading `job`, even one that has not started yet. */
  stopPhotos: (job: number) => invoke<void>("ads_stop_photos", { job }),
  /** Whether reading photos downloads the model first, and about how big it is. */
  visionModel: () => invoke<{ ready: boolean; bytes: number }>("ads_vision_model"),
  /** Fails like `draft` would on a clip that can't be used, without changing anything. */
  checkDraft: (draft: Draft) => invoke<void>("ads_check_draft", { draft }),
  questions: (card: ProductCard, brief: AdBrief, lang: AdLang) => invoke<AdQuestion[]>("ads_questions", { card, brief, lang }),
  answer: (card: ProductCard, brief: AdBrief, id: string, value: string) => invoke<{ card: ProductCard; brief: AdBrief }>("ads_answer", { card, brief, id, value }),
  plan: (card: ProductCard, brief: AdBrief, lang: AdLang) => invoke<AdPlan>("ads_plan", { card, brief, lang }),
  moreHooks: (card: ProductCard, brief: AdBrief, angle: Angle, lang: AdLang, seed: number) => invoke<AdHook[]>("ads_more_hooks", { card, brief, angle, lang, seed }),
  check: (card: ProductCard, brief: AdBrief, script: AdScript, hooks: AdHook[], ctx: CheckContext) => invoke<AdIssue[]>("ads_check", { card, brief, script, hooks, ctx }),
  variants: (product: string, angle: Angle, hooks: AdHook[], lengths: number[], shapes: Shape[]) => invoke<AdVariant[]>("ads_variants", { product, angle, hooks, lengths, shapes }),
  caption: (card: ProductCard, brief: AdBrief, platform: Placement, lang: AdLang) => invoke<string>("ads_caption", { card, brief, platform, lang }),
  /** Puts the draft on the open project's timeline, as one undo step. */
  draft: (draft: Draft) => invoke<Snapshot>("ads_draft", { draft }),
};

// v1.7: clip check (after import) and ready-to-post check (before export).
export const checksApi = {
  /** What is worth fixing in these video files (all of them when empty); progress as "clip-check-progress". */
  clipCheck: (assets: Id[]) => invoke<ClipReport[]>("clip_check", { assets }),
  /** The checklist before export; `whereTo` is tiktok, reels, shorts, youtube or any. Progress as "post-check-progress". */
  postCheck: (whereTo: string) => invoke<PostReport>("post_check", { whereTo }),
  /** The part of a tall frame no app button covers (left, top, width, height as parts), or null. */
  safeArea: (whereTo: string, width: number, height: number) => invoke<[number, number, number, number] | null>("safe_area", { whereTo, width, height }),
  /** Several commands as one undo step. */
  executeAll: (label: string, commands: Command[], revision?: number) => invoke<Snapshot>("execute_all", { label, commands, revision: revision ?? null }),
};

// Script-true captions
export interface ScriptTake { asset: Id; path: string; script: string | null; hasWords: boolean }
export type LineStatus = "good" | "unclear" | "skipped";
export interface ScriptLine { index: number; text: string; status: LineStatus; said: number; words: number; from: Time; to: Time }
export const scriptApi = {
  /** Keeps the script a teleprompter take was read from, beside the take. */
  remember: (path: string, script: string) => invoke<void>("script_remember", { path, script }),
  /** Files with speech on the timeline, with the script each was read from when known. */
  takes: () => invoke<ScriptTake[]>("script_takes"),
  /** The script's words on the captions (one undo step), and how each line went. */
  captions: (asset: Id, script: string) => invoke<{ snap: Snapshot; lines: ScriptLine[]; changed: number }>("script_captions", { asset, script }),
  /** A new take of these lines, put in where they belong (one undo step). */
  splice: (asset: Id, lines: { text: string; from: Time; to: Time }[], take: string) => invoke<Snapshot>("script_splice", { asset, lines, take }),
};

// Post pack folder
export type PackPlatform = "tikTok" | "reels" | "shorts" | "youTube";
export interface PackCaption { platform: PackPlatform; text: string }
export interface PackPlan {
  files: string[]; title: string; captions: PackCaption[]; hashtags: string[];
  reminder: { at: number; minutesBefore: number; tzid: string | null; offsetMinutes: number | null } | null;
  lang: string;
}
export const packApi = {
  /** A caption per platform, a YouTube title and hashtags for the open video. */
  texts: () => invoke<{ title: string; hashtags: string[]; captions: PackCaption[] }>("post_pack_texts"),
  /** Makes the folder beside the exported files; gives where and what is in it. */
  make: (plan: PackPlan) => invoke<{ folder: string; files: string[] }>("post_pack", { plan }),
};

// Make a video from an idea
import type { IdeaBrief, IdeaCard, IdeaPlan } from "./ideaMath";
/** A card read aloud: its file and, for a copied voice, its AI mark (passed back as it came). */
export interface IdeaReadCard { path: string; mark: { kind: "clonedVoice" | "convertedVoice"; voice: string } | null }
export interface IdeaTextVideo { cards: IdeaCard[]; voice: string | null; speed: number; background: number; lang: AdLang }

export const ideaApi = {
  questions: (brief: IdeaBrief, lang: AdLang) => invoke<AdQuestion[]>("idea_questions_for", { brief, lang }),
  answer: (brief: IdeaBrief, id: string, value: string) => invoke<IdeaBrief>("idea_answer_for", { brief, id, value }),
  /** Points suggested by the AI on this device (or the person's own service), else common ones for an everyday subject; none for others. */
  points: (topic: string, arabic: boolean) => invoke<{ points: string[]; byAi: boolean }>("idea_points_for", { topic, arabic }),
  plan: (brief: IdeaBrief, lang: AdLang) => invoke<IdeaPlan>("idea_plan_for", { brief, lang }),
  check: (brief: IdeaBrief, script: AdScript) => invoke<AdIssue[]>("idea_check_for", { brief, script }),
  /** A text-and-voice draft on the open project, one undo step ("idea-voice-read" while reading). */
  /** Reads the cards aloud before a project is made (Stop: ttsCancel). */
  readCards: (video: IdeaTextVideo) => invoke<(IdeaReadCard | null)[]>("idea_read_cards", { video }),
  textVideo: (video: IdeaTextVideo, voices: (IdeaReadCard | null)[]) => invoke<Snapshot>("idea_text_video", { video, voices }),
};

// Coming up
export const comingApi = {
  /** Saves a calendar reminder for a moment; gives the file's path. */
  remind: (reminder: { name: string; title: string; description: string; at: number; tzid: string | null; offsetMinutes: number | null }) =>
    invoke<string>("moment_reminder", { reminder }),
};

/** v1.9 Your voice: copied voices (with consent), word notes, changing a
 * reading into another consented voice, and fixing one word. */
export const voiceApi = {
  state: () => invoke<VoiceState>("voice_profiles"),
  remove: (id: string) => invoke<VoiceState>("voice_delete", { id }),
  saveNotes: (notes: WordNote[]) => invoke<VoiceState>("voice_notes_save", { notes }),
  tryNotes: (text: string) => invoke<string>("voice_notes_try", { text }),
  saveSync: (on: boolean) => invoke<VoiceState>("voice_sync_save", { on }),
  /** Starts the microphone and gives the sentence to read, with its code. */
  consentStart: (speaker: string, owner: string | null, lang: string) =>
    invoke<{ code: string; spaced: string; sentence: string }>("voice_consent_start", { speaker, owner, lang }),
  /** `missing`: words that must be said (names, "agree"...) and were not heard. */
  consentCheck: () => invoke<{ ok: boolean; heard: string; codeHeard: boolean; missing: string[] }>("voice_consent_check"),
  readingStart: () => invoke<void>("voice_reading_start"),
  /** Makes the voice in the background; see "voice-progress" / "voice-made". */
  make: (script: string) => invoke<void>("voice_make", { script }),
  cancel: () => invoke<void>("voice_maker_cancel"),
  /** In the background; see "voice-progress" / "voice-changed". */
  changeClip: (clip: string, profile: string) => invoke<void>("voice_change_clip", { clip, profile }),
  /** After api.voiceStart(): puts what was said in the word's place. */
  fixRecord: (asset: string, index: number, count: number, text: string) => invoke<Snapshot>("fix_word_record", { asset, index, count, text }),
  /** In the background; see "voice-progress" / "voice-fixed". */
  fixVoice: (asset: string, index: number, count: number, text: string, profile: string) =>
    invoke<void>("fix_word_voice", { asset, index, count, text, profile }),
};

export interface VoiceDone {
  error: string | null;
  cancelled: boolean;
  profile: string | null;
}

// v1.10 "Your presenter": lips moved to new words, for a person who agreed on camera.
export const presenterApi = {
  state: () => invoke<PresenterState>("presenter_state"),
  /** In the background; see "presenter-progress" / "presenter-installed". */
  install: () => invoke<void>("presenter_install"),
  cancel: () => invoke<void>("presenter_cancel"),
  remove: () => invoke<PresenterState>("presenter_remove"),
  savePhoto: (on: boolean) => invoke<PresenterState>("presenter_photo_save", { on }),
  removePerson: (id: string) => invoke<PresenterState>("presenter_delete", { id }),
  /** `owner`: who will use the face, when that is not the person on camera. */
  consentStart: (speaker: string, owner: string | null, lang: string) =>
    invoke<{ code: string; spaced: string; sentence: string }>("presenter_consent_start", { speaker, owner, lang }),
  /** Starts saving the camera take; pieces go with api.recordingAppend. */
  takeStart: (ext: string) => invoke<string>("presenter_take_start", { ext }),
  consentCheck: (take: string | null) =>
    invoke<{ ok: boolean; heard: string; codeHeard: boolean; missing: string[]; face: string | null; person: string | null }>("presenter_consent_check", { take }),
  /** In the background; see "presenter-progress" / "presenter-done". */
  lipSync: (clip: string, person: string, source: WordsSource, tag: string | null) => invoke<void>("presenter_lip_sync", { clip, person, source, tag }),
};

// No filming: scenes made from words, photos, audio or a product.
import type { Background, ScenePlan } from "./sceneMath";
export interface PhotoFace { width: number; height: number; face: [number, number] | null }
export const sceneApi = {
  /** Each photo's shape and biggest face (null for a file that isn't a picture). */
  faces: (paths: string[]) => invoke<(PhotoFace | null)[]>("scene_faces", { paths }),
  /** A small picture of a scene's background. */
  async preview(background: Background, focus: [number, number] | null, width: number, height: number): Promise<ImageData> {
    return toImage(await invoke<ArrayBuffer>("scene_preview", { background, focus, width, height }));
  },
  /** Puts the plan on the open project's timeline, one undo step ("Add scenes"). */
  /** Puts the plan on the open video; given `newVideo`, makes that video
   * with the plan in it (only once it worked) and opens it. */
  /** A video's length and real size, read from the file. */
  video: (path: string) => invoke<{ seconds: number; width: number; height: number }>("scene_video", { path }),
  place: (plan: ScenePlan, newVideo?: { format: VideoFormat; name: string }) => invoke<Snapshot>("scene_place", { plan, newVideo: newVideo ?? null }),
};

/** A picture's lines (in parts of the picture) and its size. */
export interface LineArt { strokes: [number, number][][]; width: number; height: number }
/** A drawing on a board, as drawing_board_video reads it. */
export interface BoardVideo {
  strokes: { points: [number, number][]; start: number; end: number }[]; seconds: number; back: string; ink: string; width?: number;
  box: { x: number; y: number; w: number; h: number }; pen: boolean; photo: string | null;
}
/** Drawn scenes, made on this computer. */
export const drawApi = {
  /** Chart frames (SVGs, 30 a second) as a silent video `seconds` long; its path. */
  svgVideo: (frames: string[], width: number, height: number, seconds: number) => invoke<string>("drawing_svg_video", { frames, width, height, seconds }),
  /** A picture turned into lines; `detail` 0 (main shapes) to 1 (fine lines). */
  lines: (path: string, detail: number) => invoke<LineArt>("drawing_lines", { path, detail }),
  /** The lines drawn on a board as a silent video; its path. */
  boardVideo: (board: BoardVideo, width: number, height: number) => invoke<string>("drawing_board_video", { board, width, height }),
  /** A spreadsheet saved as CSV (or TSV): its text. */
  readTable: (path: string) => invoke<string>("drawing_read_table", { path }),
  /** Stops the drawing being made; it fails with "scenes:stopped" and leaves no file. */
  stop: () => invoke<void>("drawing_stop"),
  /** Takes away drawn videos that were never placed. */
  forget: (paths: string[]) => invoke<void>("drawing_forget", { paths }),
};

/** A PDF read on this computer: its pages, the words on each, each page's width over height. */
export interface PdfDoc { pages: number; texts: string[]; shapes: number[] }
export const pdfApi = {
  read: (path: string) => invoke<PdfDoc>("pdf_read", { path }),
  /** The pages asked for (counted from 1) drawn as pictures; their paths. */
  pages: (path: string, pages: number[]) => invoke<string[]>("pdf_pages", { path, pages }),
};

/** Free stock (off until turned on): whether it is on and which own keys are saved. */
export interface StockState { on: boolean; pexels: boolean; pixabay: boolean }
export interface StockItem { id: string; kind: "photo" | "video"; thumb: string; file: string; width: number; height: number; seconds: number; credit: Credit }
export const stockApi = {
  state: () => invoke<StockState>("stock_state"),
  set: (on: boolean) => invoke<StockState>("stock_set", { on }),
  /** The person's own key for "pexels" or "pixabay" (empty forgets it). */
  setKey: (site: "pexels" | "pixabay", key: string) => invoke<StockState>("stock_set_key", { site, key }),
  search: (query: string, kind: "photo" | "video") => invoke<StockItem[]>("stock_search", { query, kind }),
  /** The small picture of a result found (by its id), as a blob address to show. */
  async preview(id: string): Promise<string> {
    const bytes = await invoke<ArrayBuffer>("stock_preview", { id });
    return URL.createObjectURL(new Blob([bytes]));
  },
  /** Downloads a result found (by its id, once); gives its path on this
   * computer with the credit kept when it was found. */
  fetch: (id: string) => invoke<{ path: string; credit: Credit; seconds: number }>("stock_fetch", { id }),
};

import type { DepthMove, Made, MakeKind, MakeState, MusicMood, PictureStyle } from "./makeMath";

/** "Make new things": the optional AI pack, set up from the AI models screen. */
export const makeApi = {
  state: () => invoke<MakeState>("make_state"),
  /** Sets a part up in the background ("make-progress", then "make-installed"). */
  install: (kind: MakeKind) => invoke<void>("make_install", { kind }),
  /** Stops a set-up or something being made. */
  cancel: () => invoke<void>("make_cancel"),
  remove: (kind: MakeKind) => invoke<MakeState>("make_remove", { kind }),
  /** A picture for a scene from its words; `ad` (what is sold) makes a background only. */
  picture: (words: string, style: PictureStyle, ad: string | null, width: number, height: number) =>
    invoke<Made>("make_picture", { words, style, ad, width, height, seed: null }),
  /** A short clip (about two seconds) from words. */
  clip: (words: string, style: PictureStyle, ad: string | null, width: number, height: number) =>
    invoke<Made>("make_clip", { words, style, ad, width, height, seed: null }),
  /** A real photo moved in depth, `seconds` long, at `width` x `height`;
   * `gentle` for a product shot in an ad (it barely moves, so the real product is never bent). */
  depth: (path: string, motion: DepthMove, seconds: number, width: number, height: number, focus: [number, number] | null, gentle = false) =>
    invoke<Made>("make_depth", { path, motion, seconds, width, height, focus, gentle }),
  /** Music from words, put on the Music track (one undo step). */
  music: (words: string, mood: MusicMood, seconds: number | null) => invoke<Snapshot>("make_music", { words, mood, seconds }),
};
