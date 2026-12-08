// No filming: one scene engine for every kind of video made without a camera.
// A scene is a background (colours, a photo, a blurred photo, a whole photo on
// colour), words, an optional voice, motion and a length. Plans become normal
// timeline items (pictures, titles, captions, sounds) through `scene_place`,
// so everything stays editable with the usual tools. Pure helpers only.
import type { AdLang, AdScript, BeatKind } from "./adsMath";
import { num } from "./adsMath";
import { chartScenes, chartSeconds, type ChartSpec } from "./chartMath";
import type { SceneSticker } from "./iconMath";
import { voiceParts, type BoardLook, type Stroke, type VoicePart } from "./whiteboardMath";
import type { CaptionStyle, Credit, Id, Timeline, TitleLook, TitleMotion } from "./types";
import { TICKS_PER_SECOND } from "./types";

/** "What do you have?" */
export type Have = "idea" | "photos" | "screen" | "pdf" | "audio" | "product" | "numbers" | "whiteboard";
/** The answers shown first; the rest wait under "More ways" (at most six in view). */
export const HAVES: Have[] = ["idea", "photos", "numbers", "screen", "pdf", "product"];
export const MORE_HAVES: Have[] = ["audio", "whiteboard"];

export type SceneKind = "photoStory" | "kinetic" | "list" | "audiogram" | "lyrics" | "product" | "screen" | "slides" | "chart" | "whiteboard";
/** The kinds each answer can make, the usual one first. */
export const KINDS: Record<Have, SceneKind[]> = {
  idea: ["kinetic", "list"],
  photos: ["photoStory"],
  audio: ["audiogram", "lyrics"],
  product: ["product"],
  screen: ["screen"],
  pdf: ["slides"],
  numbers: ["chart"],
  whiteboard: ["whiteboard"],
};

// ---- The plan, as scene_place reads it (seconds from the plan's start) ----

export type Background =
  | { kind: "gradient"; top: string; bottom: string }
  | { kind: "photo"; path: string }
  | { kind: "blur"; path: string }
  | { kind: "framed"; path: string; top: string; bottom: string; size: number; y: number }
  | { kind: "art"; path: string; size: number; y: number };
export interface SceneKey { at: number; scale: number; x: number; y: number; opacity?: number }
/** `cutout`: a framed photo's own background taken out (needs the background removal model). */
/** A video in a scene (a screen recording, a stock clip), from `from` seconds
 * into the file: over the whole frame, or in `box` on the background. */
export interface SceneClip { path: string; from?: number; box?: WaveBox | null; round?: number; volume?: number }
/** A scene drawn on the device just before it is placed (it becomes the
 * scene's clip): a chart, or a picture drawn on a board. */
export type SceneDraw =
  | { kind: "chart"; chart: ChartSpec }
  | { kind: "board"; strokes: Stroke[]; parts: VoicePart[]; look: BoardLook; box: WaveBox; pen: boolean; photo: string | null; rtl: boolean };
export interface Scene {
  seconds: number; background: Background; focus?: [number, number] | null; motion?: SceneKey[]; fade?: boolean; cutout?: boolean;
  clip?: SceneClip | null;
  /** Where the picture (or clip) came from, when it was found online. */
  credit?: Credit | null;
  /** The AI mark of a picture or clip AI made (from words, or a photo moved in depth). */
  made?: AiMark | null;
  draw?: SceneDraw | null;
}
export interface SceneTitle { text: string; start: number; seconds: number; look: TitleLook; motion?: TitleMotion }
export interface AiMark { kind: "clonedVoice" | "convertedVoice" | "madePicture" | "madeClip" | "madeMusic" | "depthMotion"; voice: string }
export interface SceneAudio {
  path: string; start: number; lines?: string[]; hear?: boolean; language?: string; holdLines?: boolean; mark?: AiMark | null; track?: "Voice-over" | "Audio";
}
export interface WaveBox { x: number; y: number; w: number; h: number }
export interface SceneWave { audio: string; start: number; seconds: number; box: WaveBox; colour: string; back: string }
export type PlaceMode = "end" | "overlay" | "replace";
export interface ScenePlace { mode: PlaceMode; at: number; until: number }
export interface ScenePlan { place: ScenePlace; scenes: Scene[]; titles: SceneTitle[]; audio: SceneAudio[]; waves: SceneWave[]; captions: CaptionStyle | null; stickers?: SceneSticker[] }

export const NEW_VIDEO: ScenePlace = { mode: "end", at: 0, until: 0 };

// ---- Looks ----

export interface Colours { top: string; bottom: string }
/** Calm two-colour fades dark enough for white words (the idea maker's cards use them too). */
export const CALM: Colours[] = [
  { top: "#182040", bottom: "#5c2c78" },
  { top: "#0a3d3a", bottom: "#127860" },
  { top: "#3a1a1e", bottom: "#a84a34" },
  { top: "#16161a", bottom: "#40404a" },
];
export const cssFade = (c: Colours) => `linear-gradient(${c.top},${c.bottom})`;

const HEX = /^#[0-9a-fA-F]{6}$/;
/** A colour made darker (0 to 1), so white words read on it. */
export function darker(hex: string, by: number): string {
  if (!HEX.test(hex)) return hex;
  const n = parseInt(hex.slice(1), 16);
  const ch = (s: number) => Math.round(((n >> s) & 255) * (1 - by)).toString(16).padStart(2, "0");
  return `#${ch(16)}${ch(8)}${ch(0)}`;
}

/** Fades for this video: the brand's colours first (darkened for words), then the calm ones. */
export function palettes(brand: string[]): Colours[] {
  const own = brand.filter((c) => HEX.test(c)).slice(0, 2).map((c) => ({ top: darker(c, 0.72), bottom: darker(c, 0.35) }));
  return [...own, ...CALM].slice(0, 3);
}

/** How words move: one word at a time, a line at a time, or still cards. */
export type WordsStyle = "word" | "line" | "card";
/** How a photo shows: filling the frame, blurred behind words, or whole on colour. */
export type PhotoStyle = "fill" | "blur" | "whole";
export interface SceneLook { id: string; colours: Colours; words: WordsStyle; photo: PhotoStyle }

/** Two or three looks to pick from for a kind, each made from the video's own colours. */
export function looksFor(kind: SceneKind, brand: string[]): SceneLook[] {
  const [a, b, c] = palettes(brand);
  const look = (id: string, colours: Colours, words: WordsStyle, photo: PhotoStyle): SceneLook => ({ id, colours, words, photo });
  switch (kind) {
    case "kinetic":
      return [look("words", a, "word", "blur"), look("lines", b, "line", "blur"), look("bold", c, "word", "fill")];
    case "list":
      return [look("cards", a, "card", "blur"), look("cardsAlt", b, "card", "blur"), look("cardsDark", c, "card", "blur")];
    case "photoStory":
      return [look("full", a, "line", "fill"), look("soft", b, "line", "blur"), look("framed", c, "line", "whole")];
    case "audiogram":
      return [look("cover", a, "word", "whole"), look("photo", b, "word", "blur"), look("plain", c, "word", "fill")];
    case "lyrics":
      return [look("karaoke", a, "line", "blur"), look("karaokeWhole", b, "line", "whole"), look("karaokePlain", c, "line", "fill")];
    case "product":
      return [look("studio", a, "card", "whole"), look("studioAlt", b, "card", "whole"), look("photoFull", c, "card", "fill")];
    case "screen":
      return [look("screenFramed", a, "card", "whole"), look("screenFramedAlt", b, "card", "whole"), look("screenFull", c, "card", "fill")];
    case "slides":
      return [look("page", a, "line", "whole"), look("pageAlt", b, "line", "whole"), look("pageFull", c, "line", "fill")];
    case "chart":
      return [look("chartDark", a, "card", "fill"), look("chartLight", LIGHT, "card", "fill"), look("chartAlt", b, "card", "fill")];
    case "whiteboard":
      return [look("white", { top: "#fbfbf8", bottom: "#fbfbf8" }, "line", "fill"), look("chalk", { top: "#1f3a2e", bottom: "#1f3a2e" }, "line", "fill"), look("paper", { top: "#f6efe1", bottom: "#f6efe1" }, "line", "fill")];
  }
}

/** A light background (charts read well on it too). */
export const LIGHT: Colours = { top: "#ffffff", bottom: "#eceff4" };

// ---- Words ----

/** Lines of what was typed, each trimmed, empty ones left out. Marks
 * (harakat) and punctuation stay as written. */
export function splitLines(text: string): string[] {
  return text.split(/\r?\n/).map((l) => l.replace(/\s+/g, " ").trim()).filter(Boolean);
}

/** Lines to show one after another: typed lines, or a single paragraph cut at its sentences. */
export function scriptLines(text: string): string[] {
  const lines = splitLines(text);
  if (lines.length !== 1) return lines;
  const parts = lines[0].match(/[^.!?؟…]+[.!?؟…]*/g)?.map((s) => s.trim()).filter(Boolean) ?? [];
  return parts.length ? parts : lines;
}

const BULLET = /^\s*(?:[-•*–]|\(?[0-9٠-٩]+[.)\-:]|\(?[0-9٠-٩]+\))\s*/;
/** A list: the first line is its heading when more lines follow; numbers and bullets typed are taken off. */
export function parseList(text: string): { heading: string; items: string[] } {
  const lines = splitLines(text);
  if (lines.length <= 1) return { heading: "", items: lines.map((l) => l.replace(BULLET, "")) };
  const first = lines[0];
  const headed = !BULLET.test(first);
  const items = (headed ? lines.slice(1) : lines).map((l) => l.replace(BULLET, "").trim()).filter(Boolean);
  return { heading: headed ? first : "", items };
}

/** One paragraph in quote marks, or a short single line: shown as a quote card. */
export function isQuote(text: string): boolean {
  const lines = splitLines(text);
  if (lines.length === 0) return false;
  const first = lines[0];
  return /^["“«”']/.test(first) || (lines.length <= 2 && /^[—–-]/.test(lines[1] ?? "—"));
}

/** A quote and who said it ("— Name" on its own line, or after the quote). */
export function parseQuote(text: string): { quote: string; by: string } {
  const lines = splitLines(text);
  const last = lines[lines.length - 1] ?? "";
  if (lines.length > 1 && /^[—–-]/.test(last)) return { quote: lines.slice(0, -1).join(" "), by: last.replace(/^[—–-]\s*/, "") };
  return { quote: lines.join(" "), by: "" };
}

export type Digits = "none" | "western" | "arabic";
/** A line's number for the screen, in the digits asked for. */
export const lineNumber = (n: number, digits: Digits) => (digits === "arabic" ? num("ar", n) : String(n));
/** Verse numbers at the end of each line, "(١)" or "(1)"; the words stay as written. */
export function numberLines(lines: string[], digits: Digits): string[] {
  if (digits === "none") return lines;
  return lines.map((l, i) => `${l} (${lineNumber(i + 1, digits)})`);
}

/** "1. Face the window" with the language's digits. */
export const numbered = (i: number, text: string, lang: AdLang) => `${num(lang, i + 1)}. ${text}`;

/** How long words stay without a voice: read at an easy pace (as the idea maker's cards). */
export function readSeconds(text: string, lang: AdLang): number {
  const words = text.split(/\s+/).filter(Boolean).length;
  return Math.max(2, words / (lang === "en" ? 2.5 : 2.2) + 0.6);
}

/** Words that are the maker's, not the person's own experience, say so on screen. */
export function makerSays(text: string, lang: AdLang): string {
  const t = text.trim();
  if (!t) return t;
  return lang === "ar" ? `حسب الشركة: ${t}` : `The maker says: ${t}`;
}

// ---- Motion ----

/** Where a point of a photo (parts of it) lands in the frame when the photo
 * fills the frame looking at `focus` (as the engine's cover crop does). */
export function coverPoint(pw: number, ph: number, fw: number, fh: number, focus: [number, number], point: [number, number]): [number, number] {
  if (pw <= 0 || ph <= 0) return [0.5, 0.5];
  const scale = Math.max(fw / pw, fh / ph);
  const sw = pw * scale;
  const sh = ph * scale;
  const off = (size: number, view: number, f: number) => Math.min(Math.max(f * size - view / 2, 0), Math.max(0, size - view));
  return [(point[0] * sw - off(sw, fw, focus[0])) / fw, (point[1] * sh - off(sh, fh, focus[1])) / fh];
}

const ZOOM = 1.14;
/** Ken Burns: a slow zoom in (even scenes) or out (odd), held on `spot`
 * (a face's place in the frame), which stays where it is the whole time.
 * The picture always covers the frame. */
export function kenBurns(seconds: number, i: number, spot: [number, number] = [0.5, 0.5]): SceneKey[] {
  const at = (scale: number, t: number): SceneKey => ({ at: t, scale, x: round((spot[0] - 0.5) * (1 - scale)), y: round((spot[1] - 0.5) * (1 - scale)) });
  return i % 2 === 0 ? [at(1, 0), at(ZOOM, seconds)] : [at(ZOOM, 0), at(1, seconds)];
}
const round = (x: number) => Math.round(x * 10000) / 10000 + 0;

/** A barely there push in, so a still card never looks frozen. */
export const drift = (seconds: number): SceneKey[] => [
  { at: 0, scale: 1, x: 0, y: 0 },
  { at: seconds, scale: 1.05, x: 0, y: 0 },
];

// ---- Lengths and placing ----

/** Lengths stretched or squeezed to add up to `total`, each at least half a second. */
export function fitSeconds(lengths: number[], total: number): number[] {
  const sum = lengths.reduce((a, b) => a + b, 0);
  if (sum <= 0 || total <= 0) return lengths;
  const k = total / sum;
  return lengths.map((s) => Math.max(0.5, Math.round(s * k * 1000) / 1000));
}

/** A plan made `total` seconds long: its scenes, words and motion move with
 * it (sounds keep their own length). */
export function fitPlan(plan: ScenePlan, total: number): ScenePlan {
  const sum = plan.scenes.reduce((a, s) => a + s.seconds, 0);
  if (sum <= 0 || total <= 0) return plan;
  const k = total / sum;
  const r = (x: number) => Math.round(x * k * 1000) / 1000;
  return {
    ...plan,
    scenes: plan.scenes.map((s) => ({ ...s, seconds: r(s.seconds), motion: s.motion?.map((m) => ({ ...m, at: r(m.at) })) })),
    titles: plan.titles.map((t) => ({ ...t, start: r(t.start), seconds: r(t.seconds) })),
    ...(plan.stickers ? { stickers: plan.stickers.map((x) => ({ ...x, start: r(x.start), seconds: r(x.seconds) })) } : {}),
  };
}

export const planSeconds = (plan: ScenePlan) => plan.scenes.reduce((a, s) => a + s.seconds, 0);

/** A B-roll plan put at `place`: without sound it is fitted to a stretch
 * picked; with sound (read aloud, a recording) it keeps its length, and
 * the stretch grows to hold it rather than run into what follows. */
export function brollFit(plan: ScenePlan, place: ScenePlace, stretch: boolean): ScenePlan {
  if (stretch && plan.audio.length === 0) return { ...fitPlan(plan, place.until - place.at), place, captions: null };
  return { ...plan, place: { ...place, until: Math.max(place.until, place.at + planSeconds(plan)) }, captions: null };
}

/** Whether a photo story's cuts can move onto the music's beat: only when
 * no words sit on its photos (they would be left behind). */
export const beatCutOk = (plan: ScenePlan) => plan.scenes.length >= 2 && plan.titles.length === 0;

/** `n` photos from the ones given, used again in turn when there are fewer. */
export function cyclePhotos<T>(photos: T[], n: number): T[] {
  return photos.length === 0 ? [] : Array.from({ length: Math.max(n, photos.length) }, (_, i) => photos[i % photos.length]);
}

/** The words shown for a scenes error code (null: show it as it is). */
export function sceneErrorKey(code: string | null): string | null {
  const keys: Record<string, string> = {
    photo: "nfErrPhoto",
    audio: "nfErrAudio",
    busy: "ideaErrBusy",
    empty: "nfErrEmpty",
    noMain: "nfErrNoMain",
    noStretch: "nfErrNoStretch",
    place: "nfErrPlace",
    video: "nfErrVideo",
    pdf: "nfErrPdf",
    pdfEmpty: "nfErrPdf",
    pdfPage: "nfErrPdf",
    pdfBig: "nfErrPdfBig",
    draw: "nfErrDraw",
    drawLong: "nfErrDrawLong",
    table: "nfErrTable",
    icon: "nfErrIcon",
  };
  return code ? (keys[code] ?? null) : null;
}

/** Where B-roll goes: over the stretch picked (exactly), else from the playhead for as long as it lasts. */
export function brollPlace(over: "top" | "instead", playhead: number, stretch: [number, number] | null, seconds: number): ScenePlace {
  const [at, until] = stretch && stretch[1] - stretch[0] > 0.2 ? stretch : [playhead, playhead + seconds];
  return { mode: over === "top" ? "overlay" : "replace", at, until };
}

// ---- Captions for scenes (a new video only) ----

export function sceneCaptions(words: WordsStyle, kind: SceneKind, font?: string, longest = 8): CaptionStyle {
  const base: CaptionStyle = { enabled: true, look: "pop", place: "middle", size: 1.3, maxWords: 3, animation: "words", keywords: true, ...(font ? { font } : {}) };
  if (kind === "lyrics") return { ...base, look: "boxed", size: 1.05, maxWords: Math.min(Math.max(longest, 4), 14), animation: "none", keywords: false };
  if (kind === "audiogram") return { ...base, size: 1, maxWords: 4, animation: "pop" };
  if (words === "line") return { ...base, size: 1.1, maxWords: 12, animation: "pop" };
  return base;
}

// ---- Building plans ----

export interface Frame { w: number; h: number }
export const FRAMES: Record<"vertical" | "landscape" | "square", Frame> = { vertical: { w: 1080, h: 1920 }, landscape: { w: 1920, h: 1080 }, square: { w: 1080, h: 1080 } };
export interface PhotoInfo { path: string; width: number; height: number; face: [number, number] | null }
/** A file read aloud (or recorded) and how long it is. */
export interface Voice { path: string; seconds: number; mark?: AiMark | null }

/** Pause after each read part. */
const GAP = 0.3;
const lengthOf = (voice: Voice | null | undefined, text: string, lang: AdLang) => (voice ? voice.seconds + GAP : readSeconds(text, lang));

function backgroundFor(look: SceneLook, photo: string | null): Background {
  if (!photo) return { kind: "gradient", ...look.colours };
  if (look.photo === "blur") return { kind: "blur", path: photo };
  if (look.photo === "whole") return { kind: "framed", path: photo, ...look.colours, size: 0.82, y: 0.45 };
  return { kind: "photo", path: photo };
}

const empty = (place: ScenePlace): ScenePlan => ({ place, scenes: [], titles: [], audio: [], waves: [], captions: null });

export interface Common { lang: AdLang; place: ScenePlace; font?: string }
const isNew = (c: Common) => c.place.mode === "end";

/** Photo story: each photo in turn with a slow zoom that keeps its face in
 * view; a line of words per photo and its reading when given. */
export function photoStory(c: Common & { photos: PhotoInfo[]; look: SceneLook; frame: Frame; lines?: string[]; voices?: (Voice | null)[]; seconds?: number }): ScenePlan {
  const plan = empty(c.place);
  let at = 0;
  c.photos.forEach((p, i) => {
    const line = c.lines?.[i] ?? "";
    const voice = c.voices?.[i] ?? null;
    const seconds = voice ? voice.seconds + GAP : Math.max(c.seconds ?? 3, line ? readSeconds(line, c.lang) : 0);
    const background = backgroundFor(c.look, p.path);
    const fill = background.kind === "photo";
    const spot = fill && p.face ? coverPoint(p.width, p.height, c.frame.w, c.frame.h, p.face, p.face) : [0.5, 0.5] as [number, number];
    plan.scenes.push({ seconds, background, focus: fill ? p.face : null, motion: kenBurns(seconds, i, spot), fade: i > 0 });
    if (line) plan.titles.push({ text: line, start: at, seconds, look: "note", motion: "fade" });
    if (voice) plan.audio.push({ path: voice.path, start: at, mark: voice.mark ?? null });
    at += seconds;
  });
  return plan;
}

/** Kinetic text: the script's lines moving on screen with its voice. A
 * computer voice reads line by line (each its own file); a person's own
 * recording is one file the lines are matched to. On a new video the
 * words are captions timed to the voice; as B-roll they are titles, so the
 * filmed video's own captions stay as they were. */
export function kinetic(c: Common & { lines: string[]; look: SceneLook; photo?: string | null; voices?: (Voice | null)[]; own?: Voice | null }): ScenePlan {
  const plan = empty(c.place);
  const words = c.look.words === "line" ? "line" : "word";
  const asCaptions = isNew(c) && (!!c.own || !!c.voices?.some(Boolean));
  const background = backgroundFor(c.look, c.photo ?? null);
  const motion: TitleMotion = words === "word" ? "type" : "pop";
  if (c.own) {
    // One recording: scenes share its length by words; the lines become its captions.
    const counts = c.lines.map((l) => Math.max(1, l.split(/\s+/).length));
    const lengths = fitSeconds(counts, c.own.seconds + GAP);
    let at = 0;
    lengths.forEach((seconds, i) => {
      plan.scenes.push({ seconds, background, motion: drift(seconds), fade: i > 0 });
      if (!asCaptions) plan.titles.push({ text: c.lines[i], start: at, seconds, look: "hook", motion });
      at += seconds;
    });
    plan.audio.push({ path: c.own.path, start: 0, lines: asCaptions ? c.lines : [], hear: asCaptions, language: c.lang, holdLines: words === "line" });
  } else {
    let at = 0;
    c.lines.forEach((line, i) => {
      const voice = c.voices?.[i] ?? null;
      const seconds = lengthOf(voice, line, c.lang);
      plan.scenes.push({ seconds, background, motion: drift(seconds), fade: i > 0 });
      if (voice) plan.audio.push({ path: voice.path, start: at, lines: asCaptions ? [line] : [], hear: asCaptions, language: c.lang, mark: voice.mark ?? null });
      if (!asCaptions || !voice) plan.titles.push({ text: line, start: at, seconds, look: "hook", motion });
      at += seconds;
    });
  }
  if (asCaptions) plan.captions = sceneCaptions(words, "kinetic", c.font);
  return plan;
}

/** Lists ("Top 5", steps) and quotes: a heading card, then a numbered card per
 * item, in the brand's colours (titles take the brand accent and font). */
export function listCards(c: Common & { heading: string; items: string[]; look: SceneLook; voices?: (Voice | null)[]; quoteBy?: string }): ScenePlan {
  const plan = empty(c.place);
  const cards: { text: string; look: TitleLook; motion: TitleMotion }[] = [];
  if (c.quoteBy !== undefined) {
    cards.push({ text: c.items.join(" "), look: "hook", motion: "fade" });
  } else {
    if (c.heading) cards.push({ text: c.heading, look: "hook", motion: "pop" });
    c.items.forEach((item, i) => cards.push({ text: numbered(i, item, c.lang), look: "banner", motion: "slide" }));
  }
  let at = 0;
  const background = backgroundFor(c.look, null);
  cards.forEach((card, i) => {
    const voice = c.voices?.[i] ?? null;
    const seconds = Math.max(lengthOf(voice, card.text, c.lang), c.quoteBy !== undefined ? 4 : 0);
    plan.scenes.push({ seconds, background, motion: drift(seconds), fade: i > 0 });
    plan.titles.push({ text: card.text, start: at, seconds, look: card.look, motion: card.motion });
    if (c.quoteBy) plan.titles.push({ text: `— ${c.quoteBy}`, start: at + Math.min(1, seconds / 3), seconds: seconds - Math.min(1, seconds / 3), look: "note", motion: "fade" });
    if (voice) plan.audio.push({ path: voice.path, start: at, mark: voice.mark ?? null });
    at += seconds;
  });
  return plan;
}

/** The waveform's box: under the cover, above the middle captions' line. */
export const WAVE_BOX: WaveBox = { x: 0.08, y: 0.6, w: 0.84, h: 0.1 };

/** Audio video (audiogram): a person's own audio with its cover, a moving
 * waveform and the words heard as captions. */
export function audiogram(c: Common & { audio: Voice; cover: string | null; look: SceneLook }): ScenePlan {
  const plan = empty(c.place);
  const seconds = c.audio.seconds;
  const background: Background = !c.cover || c.look.photo === "fill"
    ? { kind: "gradient", ...c.look.colours }
    : c.look.photo === "whole" ? { kind: "art", path: c.cover, size: 0.5, y: 0.3 } : { kind: "blur", path: c.cover };
  plan.scenes.push({ seconds, background, motion: [] });
  plan.waves.push({ audio: c.audio.path, start: 0, seconds, box: WAVE_BOX, colour: "#ffffff", back: darker(c.look.colours.top, 0.3) });
  plan.audio.push({ path: c.audio.path, start: 0, hear: true, language: c.lang, track: "Audio" });
  if (isNew(c)) plan.captions = sceneCaptions("word", "audiogram", c.font);
  return plan;
}

/** Lyrics or recitation: the person's own audio, each line on screen in
 * turn with the word heard lit up. Words stay exactly as typed (marks and
 * all); verse numbers can be added in either digits. */
export function lyrics(c: Common & { audio: Voice; lines: string[]; cover: string | null; look: SceneLook; digits: Digits }): ScenePlan {
  const plan = empty(c.place);
  const lines = numberLines(c.lines, c.digits);
  const seconds = c.audio.seconds;
  const background: Background = !c.cover || c.look.photo === "fill"
    ? { kind: "gradient", ...c.look.colours }
    : c.look.photo === "whole" ? { kind: "art", path: c.cover, size: 0.42, y: 0.26 } : { kind: "blur", path: c.cover };
  plan.scenes.push({ seconds, background, motion: drift(seconds) });
  const longest = Math.max(...lines.map((l) => l.split(/\s+/).length), 1);
  if (isNew(c)) {
    plan.audio.push({ path: c.audio.path, start: 0, lines, hear: true, language: c.lang, holdLines: true, track: "Audio" });
    plan.captions = sceneCaptions("line", "lyrics", c.font, longest);
  } else {
    // As B-roll the lines are titles spread over the sound (captions stay the video's own).
    plan.audio.push({ path: c.audio.path, start: 0, track: "Audio" });
    const lengths = fitSeconds(lines.map((l) => Math.max(1, l.length)), seconds);
    let at = 0;
    lines.forEach((l, i) => {
      plan.titles.push({ text: l, start: at, seconds: lengths[i], look: "hook", motion: "fade" });
      at += lengths[i];
    });
  }
  return plan;
}

// ---- Ads ----

export interface AdBeat { kind: BeatKind; spoken: string; onScreen: string }
/** The ad's parts from the ad maker's script, with the words the screen
 * shows: the proof is the maker's unless the person used it themselves. */
export function adBeats(script: AdScript, lang: AdLang, usedIt: boolean): AdBeat[] {
  return script.beats
    .map((b) => ({ kind: b.kind, spoken: b.spoken.trim(), onScreen: (b.onScreen || b.spoken).trim() }))
    .filter((b) => b.spoken || b.onScreen)
    .map((b) => (b.kind === "proof" && !usedIt ? { ...b, onScreen: makerSays(b.onScreen, lang) } : b));
}

/** Product ad from photos: the real product photos (never made up), whole on
 * the brand's colours, one ad part per scene, read aloud when a voice is
 * picked. The words are the ad maker's checked script. */
export function productAd(c: Common & { photos: string[]; beats: AdBeat[]; look: SceneLook; voices?: (Voice | null)[] }): ScenePlan {
  const plan = empty(c.place);
  let at = 0;
  c.beats.forEach((b, i) => {
    const voice = c.voices?.[i] ?? null;
    const seconds = lengthOf(voice, b.spoken || b.onScreen, c.lang);
    const photo = c.photos.length ? c.photos[i % c.photos.length] : null;
    const background: Background = photo
      ? c.look.photo === "fill" ? { kind: "photo", path: photo } : { kind: "framed", path: photo, ...c.look.colours, size: 0.7, y: 0.5 }
      : { kind: "gradient", ...c.look.colours };
    plan.scenes.push({ seconds, background, motion: kenBurns(seconds, i), fade: i > 0 });
    plan.titles.push({ text: b.onScreen, start: at, seconds, look: b.kind === "hook" ? "hook" : b.kind === "cta" ? "banner" : "note", motion: b.kind === "hook" ? "pop" : "fade" });
    if (voice) plan.audio.push({ path: voice.path, start: at, mark: voice.mark ?? null });
    at += seconds;
  });
  return plan;
}

/** Any kind as an ad: the ad maker's parts give its words. */
export function adLines(beats: AdBeat[]): string[] {
  return beats.map((b) => b.spoken || b.onScreen).filter(Boolean);
}

/** The script the ad check reads, from lines a person wrote (lyrics, a
 * description) when the ad maker did not write it. */
export function scriptFrom(lines: string[], seconds: number): AdScript {
  const kinds: BeatKind[] = ["hook", "problem", "fix", "proof", "cta"];
  const beats = lines.map((l, i) => ({ kind: i === 0 ? "hook" : i === lines.length - 1 && lines.length > 1 ? "cta" : kinds[Math.min(2, i)], spoken: l, onScreen: "" }) as AdScript["beats"][number]);
  return { seconds: Math.round(seconds), beats, words: lines.join(" ").split(/\s+/).filter(Boolean).length };
}

/** Seconds of sound in a waveform `peaks` long (api.mediaWaveform). */
export const peaksSeconds = (peaks: number, perSecond: number) => (perSecond > 0 ? peaks / perSecond : 0);

/** The project's name: the first words, short. */
export function sceneName(text: string, fallback: string): string {
  const one = text.replace(/\s+/g, " ").trim();
  if (!one) return fallback;
  const chars = Array.from(one);
  return chars.length > 40 ? `${chars.slice(0, 39).join("").trim()}…` : one;
}

/** The scenes' own errors ("scenes:<code>"), as a code. */
export function sceneErrorCode(e: unknown): string | null {
  const m = /^scenes:(\w+)/.exec(String(e));
  return m ? m[1] : null;
}

/** An ad's parts as words over a person's own audio (an audiogram, lyrics):
 * the hook opens, the call to action closes, the rest share the middle. */
export function beatTitles(beats: AdBeat[], seconds: number): SceneTitle[] {
  const shown = beats.filter((b) => b.onScreen);
  if (shown.length === 0 || seconds <= 0) return [];
  const each = seconds / shown.length;
  return shown.map((b, i) => ({ text: b.onScreen, start: Math.round(i * each * 1000) / 1000, seconds: Math.round(each * 1000) / 1000, look: b.kind === "hook" ? "hook" : "note", motion: "fade" }));
}

/** The words' own language: Arabic when most letters are Arabic, else the fallback. */
export function textLang(text: string, fallback: AdLang): AdLang {
  const letters = [...text].filter((c) => /\p{L}/u.test(c));
  if (letters.length === 0) return fallback;
  // Arabic letters, and their joined (presentation) forms as some PDFs keep them.
  const arabic = letters.filter((c) => /[\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]/.test(c)).length;
  return arabic * 2 >= letters.length ? "ar" : "en";
}

/** The stretch the selected clips cover, in seconds (null when none is selected). */
export function brollStretch(tl: Timeline, selected: Id[]): [number, number] | null {
  const clips = tl.tracks.flatMap((t) => t.clips).filter((c) => selected.includes(c.id));
  if (clips.length === 0) return null;
  const a = Math.min(...clips.map((c) => c.start));
  const b = Math.max(...clips.map((c) => c.start + c.duration));
  return [a / TICKS_PER_SECOND, b / TICKS_PER_SECOND];
}

// ---- My screen (a screen recording) ----

/** The box a recording `shape` wide over high takes on a frame: as wide as
 * fits with a margin, a little below the middle (room for a title above). */
export function screenBox(frame: Frame, shape: number): WaveBox {
  const r = shape > 0 ? shape : 16 / 9;
  const margin = frame.w > frame.h ? 0.12 : 0.05;
  let w = 1 - margin * 2;
  let h = (w * frame.w) / r / frame.h;
  if (h > 0.7) {
    h = 0.7;
    w = (h * frame.h * r) / frame.w;
  }
  const y = Math.min(Math.max(0.56 - h / 2, 0.18), 1 - h - 0.04);
  const round = (x: number) => Math.round(x * 10000) / 10000;
  return { x: round((1 - w) / 2), y: round(y), w: round(w), h: round(h) };
}

/** A screen recording as a scene: framed on the video's colours with a title
 * above (the usual look), or over the whole frame. As B-roll on top of a
 * filmed video it is silent, so the filmed voice carries on. */
export function screenPlan(c: Common & { video: Voice; shape: number; look: SceneLook; frame: Frame; title?: string; muted?: boolean }): ScenePlan {
  const plan = empty(c.place);
  const seconds = c.video.seconds;
  const volume = c.muted ? 0 : 1;
  const framed = c.look.photo !== "fill";
  plan.scenes.push({
    seconds,
    background: { kind: "gradient", ...c.look.colours },
    motion: [],
    clip: { path: c.video.path, from: 0, box: framed ? screenBox(c.frame, c.shape) : null, round: framed ? 0.04 : 0, volume },
  });
  const title = c.title?.trim();
  if (title) plan.titles.push({ text: title, start: 0, seconds: framed ? seconds : Math.min(4, seconds), look: framed ? "banner" : "hook", motion: "fade" });
  return plan;
}

// ---- A PDF or slides ----

/** The words for a number of pages: Arabic has its own forms for 1, 2,
 * 3 to 10 and 11 or more. */
export function pagesKey(n: number): "nfPdfPage1" | "nfPdfPage2" | "nfPdfPages" | "nfPdfPagesMany" {
  if (n === 1) return "nfPdfPage1";
  if (n === 2) return "nfPdfPage2";
  return n >= 3 && n <= 10 ? "nfPdfPages" : "nfPdfPagesMany";
}

/** The most pages one video takes (the rest are left out, and the panel says so). */
export const MAX_PDF_PAGES = 60;

/** Page numbers from "2-5, 8" (counted from 1, within `pages`, in order,
 * each once); every page when nothing usable is typed. */
export function pageRange(text: string, pages: number, most = MAX_PDF_PAGES): number[] {
  const out: number[] = [];
  const add = (n: number) => out.length < most && n >= 1 && n <= pages && !out.includes(n) && out.push(n);
  const digits = text.replace(/[٠-٩]/g, (d) => String(d.charCodeAt(0) - 0x660));
  for (const part of digits.split(/[,،;\s]+/).filter(Boolean)) {
    const m = /^(\d+)\s*[-–—]\s*(\d+)$/.exec(part);
    if (m) {
      const [a, b] = [Number(m[1]), Number(m[2])];
      for (let n = Math.min(a, b); n <= Math.max(a, b) && n <= pages && out.length < most; n++) add(n);
    } else if (/^\d+$/.test(part)) add(Number(part));
  }
  return out.length ? out : Array.from({ length: Math.min(pages, most) }, (_, i) => i + 1);
}

/** What is read aloud for each page: the person's notes (one paragraph per
 * page, blank lines between) where given, else the page's own words. */
export function pageScripts(texts: string[], notes: string): string[] {
  const own = notes.split(/\r?\n\s*\r?\n/).map((p) => p.replace(/\s+/g, " ").trim());
  return texts.map((t, i) => own[i] || t.replace(/\s+/g, " ").trim());
}

/** Slides: each page a scene, whole on the video's colours or filling the
 * frame, with a slow zoom when asked; read aloud page by page. */
export function slidesPlan(c: Common & { pages: string[]; look: SceneLook; zoom: boolean; voices?: (Voice | null)[]; seconds?: number }): ScenePlan {
  const plan = empty(c.place);
  let at = 0;
  c.pages.forEach((page, i) => {
    const voice = c.voices?.[i] ?? null;
    const seconds = voice ? voice.seconds + GAP : (c.seconds ?? 4);
    const background: Background = c.look.photo === "fill" ? { kind: "photo", path: page } : { kind: "framed", path: page, ...c.look.colours, size: 0.92, y: 0.5 };
    plan.scenes.push({ seconds, background, motion: c.zoom ? kenBurns(seconds, i) : drift(seconds), fade: i > 0 });
    if (voice) plan.audio.push({ path: voice.path, start: at, mark: voice.mark ?? null });
    at += seconds;
  });
  return plan;
}

// ---- Free stock ----

const STOP = new Set(
  "the a an and or but of to in on at for with from by is are was were be been it this that these those your you my our their his her its as into how what why when who which not no do does can will just than then so very more most about over".split(" ").concat(
    "في من على إلى عن مع هذا هذه ذلك التي الذي الذين هو هي هم أن إن كان كانت قد لا ما لم لن ثم أو بل كل بعض عند حتى إذا كيف لماذا متى".split(" "),
  ),
);

/** Words to search free pictures for: the longest few that say something
 * (no "the", "في"), in the order written. */
export function stockQuery(text: string, most = 3): string {
  const words = text
    .toLowerCase()
    .replace(/[\u064B-\u0652\u0670]/g, "")
    .split(/[^\p{L}\p{N}]+/u)
    .filter((w) => w.length >= 3 && !STOP.has(w) && !/^\d+$/.test(w));
  const unique = [...new Set(words)];
  const keep = new Set([...unique].sort((a, b) => b.length - a.length).slice(0, most));
  return unique.filter((w) => keep.has(w)).join(" ");
}

/** A picture found online put behind scenes in turn, each with its credit. */
export function withStock(plan: ScenePlan, pictures: { path: string; credit: Credit; seconds?: number; made?: AiMark | null }[], look: SceneLook): ScenePlan {
  if (pictures.length === 0) return plan;
  // A clip found online plays on from scene to scene, silent, over the whole frame.
  const used = new Map<string, number>();
  return {
    ...plan,
    scenes: plan.scenes.map((s, i) => {
      if (s.clip || s.background.kind !== "gradient") return s;
      const p = pictures[i % pictures.length];
      if (p.seconds && p.seconds > 0) {
        const at = used.get(p.path) ?? 0;
        const from = at + s.seconds <= p.seconds ? at : 0;
        used.set(p.path, from + s.seconds);
        return { ...s, clip: { path: p.path, from: Math.round(from * 1000) / 1000, box: null, volume: 0 }, credit: p.credit, ...(p.made ? { made: p.made } : {}) };
      }
      const background: Background = look.photo === "fill" ? { kind: "photo", path: p.path } : look.photo === "whole" ? { kind: "framed", path: p.path, ...look.colours, size: 0.82, y: 0.45 } : { kind: "blur", path: p.path };
      return { ...s, background, credit: p.credit, ...(p.made ? { made: p.made } : {}) };
    }),
  };
}

/** A countdown's numbers: 3, 2, 1. */
export const countdownSteps = (from: number) => Array.from({ length: Math.max(0, from) }, (_, i) => from - i);

/** A recording's length: what the file says, else the recorder's own clock
 * (never the sound, which a screen recording may not have); 0 when neither
 * knows. */
export function recordingSeconds(fromFile: number, fromClock?: number): number {
  if (Number.isFinite(fromFile) && fromFile > 0) return fromFile;
  return fromClock && Number.isFinite(fromClock) && fromClock > 0 ? fromClock : 0;
}

/** How long a recording has run, "m:ss". */
export function recordClock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

// ---- Numbers (charts) ----

/** Charts as scenes: one chart, or one big number per row, each drawn on
 * the device; the title is part of the chart, so no words go on top. */
export function chartPlan(c: Common & { chart: ChartSpec; look: SceneLook; seconds?: number }): ScenePlan {
  const plan = empty(c.place);
  chartScenes(c.chart).forEach((chart, i) => {
    const seconds = c.seconds ?? chartSeconds(chart);
    plan.scenes.push({ seconds, background: { kind: "gradient", ...c.look.colours }, motion: [], fade: i > 0, draw: { kind: "chart", chart } });
  });
  return plan;
}

// ---- Whiteboard ----

/** A picture drawn on a board, line by line. With a voice, its parts are
 * read one after another and each draws its share while it is said (on a
 * new video the words are captions too); without, it takes `seconds`. */
export function boardPlan(c: Common & {
  strokes: Stroke[]; look: BoardLook; box: WaveBox; pen: boolean; photo: string | null; lines?: string[]; voices?: (Voice | null)[]; own?: Voice | null; seconds: number;
}): ScenePlan {
  const plan = empty(c.place);
  const lines = c.lines ?? [];
  let parts: VoicePart[] = [];
  let seconds = c.seconds;
  if (c.own) {
    parts = [{ start: 0, end: c.own.seconds, words: Math.max(1, lines.join(" ").split(/\s+/).filter(Boolean).length) }];
    seconds = c.own.seconds + GAP * 2;
    plan.audio.push({ path: c.own.path, start: 0, lines: isNew(c) ? lines : [], hear: isNew(c) && lines.length > 0, language: c.lang, mark: c.own.mark ?? null });
  } else if (c.voices?.some(Boolean)) {
    parts = voiceParts(lines, c.voices.map((v) => v?.seconds ?? null), GAP);
    let at = 0;
    c.voices.forEach((v, i) => {
      if (!v) return;
      plan.audio.push({ path: v.path, start: Math.round(at * 1000) / 1000, lines: isNew(c) ? [lines[i]] : [], hear: isNew(c), language: c.lang, mark: v.mark ?? null });
      at += v.seconds + GAP;
    });
    seconds = Math.max(at + GAP, 1);
  }
  plan.scenes.push({
    seconds,
    background: { kind: "gradient", top: c.look.back, bottom: c.look.back },
    motion: [],
    draw: { kind: "board", strokes: c.strokes, parts, look: c.look, box: c.box, pen: c.pen, photo: c.photo, rtl: c.lang === "ar" },
  });
  if (isNew(c) && parts.length) plan.captions = { ...sceneCaptions("line", "kinetic", c.font), place: "bottom" };
  return plan;
}

/** Icons put on a plan's scenes. */
export const withIcons = (plan: ScenePlan, stickers: SceneSticker[]): ScenePlan => (stickers.length ? { ...plan, stickers: [...(plan.stickers ?? []), ...stickers] } : plan);
