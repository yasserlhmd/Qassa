// Mirrors the JSON of crates/qassa-timeline. Times are integers in flicks.
export const TICKS_PER_SECOND = 705_600_000;

export type Id = string;
export type Time = number;

export interface Rational { num: number; den: number }
export interface Settings { width: number; height: number; fps: Rational; sampleRate: number }
export type AssetKind = "video" | "audio" | "image";
/** Which side of a recording plays in both ears ("both" = as recorded). */
export type Ears = "both" | "left" | "right";
/** How many sound tracks a file has (OBS can record several), which one plays, and in which ears. */
export interface AudioSetup { tracks?: number; track?: number; ears?: Ears }
export interface Asset {
  id: Id; kind: AssetKind; path: string; duration: Time;
  width: number; height: number; hasAudio: boolean;
  audio?: AudioSetup;
}
export type TrackKind = "video" | "audio";
export interface FocusKey { at: Time; x: number; y: number }
export type TransitionKind = "fade" | "dip" | "flash" | "zoomPunch" | "shake" | "spin" | "whipPan" | "glitch";
export interface Transition { kind: TransitionKind; duration: Time }
export interface Look {
  preset?: string; light: number; contrast: number; colour: number; warmth: number; fade: number;
  /** Finishing touches, not colour (0 to 1; bars on or off). */
  grain?: number; vignette?: number; letterbox?: boolean;
  /** Pro colour: green (-1) to magenta (1), dark parts, bright parts (each -1 to 1). */
  tint?: number; shadows?: number; highlights?: number;
  /** A .cube colour grade from another app, and how much of it shows (0 to 1, unset = all). */
  lut?: string | null; lutMix?: number | null;
  /** Colour steps ("nodes") after the main look, in order. */
  nodes?: GradeNode[];
}
/** Which part of the picture a colour step changes, by colour: hue band (degrees), how colourful, how bright (0 to 1). */
export interface Pick { hue: number; width: number; satMin: number; lumaMin: number; lumaMax: number; soft: number }
export type PickPreset = "skin" | "sky" | "greens" | "reds" | "shadows" | "highlights";
/** One colour step: only a colour (pick) and/or a shape (mask), then exposure in stops, contrast, saturation, warmth, tint (-1 to 1), hue turn in degrees. */
export interface GradeNode {
  off?: boolean; pick?: Pick | null; mask?: Mask | null;
  exposure: number; contrast: number; saturation: number; warmth: number; tint: number; hue: number;
}
/** Speed at a moment of the file (source time): 1 normal, 0.25 slow motion. */
export interface SpeedKey { at: Time; speed: number }
export interface Ramp { keys: SpeedKey[] }
export type RampPreset = "slowMiddle" | "slowEnd" | "speedUp" | "bullet";
/** A plugin on a clip, with its settings in the plugin's order. */
export interface PluginUse { id: string; values?: number[]; off?: boolean }
export interface PluginParam { id: string; name: string; min: number; max: number; default: number }
export interface PluginInfo { id: string; name: string; kind: "audio" | "video"; version: string; author: string; licence: string; description: string; params: PluginParam[]; builtin: boolean }
export interface PathKey { at: Time; x: number; y: number }
/** Follows something moving: its path (timeline time, parts of the frame) and where the words sit from it. */
export interface Pin { keys: PathKey[]; dx: number; dy: number }
export type ParticleKind = "confetti" | "snow" | "sparkles" | "bubbles" | "rain" | "hearts" | "dust" | "embers";
export const PARTICLE_KINDS: ParticleKind[] = ["confetti", "snow", "sparkles", "bubbles", "rain", "hearts", "dust", "embers"];
export interface Particles {
  id: Id; kind: ParticleKind; start: Time; duration: Time; amount: number; size: number;
  colour?: string | null; wind?: number; area?: [number, number, number, number] | null; seed?: number;
}
export interface Group { name: string; tracks: Track[] }
/** A clip's volume at one moment (source time). */
export interface GainKey { at: Time; gain: number }
/** How a clip's sound is mixed: fades (ticks), balance (-1 left to 1 right), bass and treble (dB), volume over time. */
export interface Sound { fadeIn?: Time; fadeOut?: Time; pan?: number; bass?: number; treble?: number; keys?: GainKey[] }
export type Blend = "normal" | "multiply" | "screen" | "overlay" | "add" | "darken" | "lighten" | "difference";
export type MaskShape = "rectangle" | "ellipse";
/** Shows part of a picture: inside (or outside) a shape, in parts of the frame, with a soft edge. */
export interface Mask { shape: MaskShape; x: number; y: number; w: number; h: number; feather: number; invert: boolean }
export interface Layer { blend: Blend; mask?: Mask | null }
/** A green or blue screen taken out: the colour, and how wide a range of shades around it goes (0 to 1). */
export type GreenScreen = { color: string; strength: number };

export type Backdrop = { kind: "blur" } | { kind: "color"; color: string } | { kind: "image"; path: string };
export interface Clip {
  id: Id; asset: Id; start: Time; sourceIn: Time; duration: Time; volume: number;
  framing?: { keys: FocusKey[] } | null; cleanVoice?: boolean; voice?: VoicePreset; backdrop?: Backdrop | null; greenScreen?: GreenScreen | null; steady?: boolean; look?: Look | null;
  transition?: Transition | null; speed?: number; motion?: Motion | null; picture?: Picture | null; layout?: Layout | null;
  sound?: Sound | null; layer?: Layer | null;
  ramp?: Ramp | null; plugins?: PluginUse[];
}
export interface Picture { rotate: number; flipX: boolean; flipY: boolean; crop: [number, number, number, number] }
export type Ease = "smooth" | "linear" | "hold";
/** tiltX/tiltY: 3D tip and turn in degrees; depth: pushed away (1 = twice as far). */
export interface MotionKey { at: Time; scale: number; x: number; y: number; opacity: number; rotate?: number; tiltX?: number; tiltY?: number; depth?: number; ease?: Ease }
export interface Motion { keys: MotionKey[] }
/** A clip's box in the frame, in parts of the frame (picture in picture, split screen). */
export interface Layout { x: number; y: number; w: number; h: number; round?: number; border?: boolean }
export type Place = { kind: "full" } | { kind: "corner"; corner: Corner; size: number } | { kind: "split" };
export interface Track {
  id: Id; kind: TrackKind; name: string;
  muted: boolean; hidden: boolean; locked: boolean; duck?: boolean; clips: Clip[];
}
export interface Word { text: string; start: Time; end: Time }
export interface Transcript { language: string; words: Word[] }
export type CaptionLook = "pop" | "boxed" | "yellow";
export type CaptionPlace = "top" | "middle" | "bottom";
export interface CaptionStyle {
  enabled: boolean; look: CaptionLook; place: CaptionPlace; size: number; maxWords: number;
  /** How each caption comes on: all at once, popping in, or word by word. */
  animation?: CaptionAnimation; keywords?: boolean; emoji?: boolean;
  /** Show the translation instead of what was said. */
  translated?: boolean;
  /** Font family for captions, titles, covers and library words; unset is the built-in Cairo. */
  font?: string;
}
export type CaptionAnimation = "none" | "pop" | "words";
export type TitleLook = "hook" | "banner" | "note" | "card";
export type TitleMotion = "fade" | "pop" | "slide" | "type";
export interface Title { id: Id; text: string; start: Time; duration: Time; look: TitleLook; motion?: TitleMotion; pin?: Pin | null }
export interface ProgressBar { place: "top" | "bottom" }
export interface Marker { id: Id; at: Time; label: string }
/** A loop a sticker or a small library item keeps doing while it shows. */
/** "draw": a line icon draws itself on (icons only, not in ANIMATES). */
export type Animate = "bounce" | "pulse" | "wiggle" | "spin" | "float" | "draw";
export const ANIMATES: Animate[] = ["bounce", "pulse", "wiggle", "spin", "float"];
/** `emoji`: an emoji's code points ("1f525") or a line icon ("icon-heart", drawn in `colour`). */
export interface Sticker { id: Id; emoji: string; x: number; y: number; size: number; start: Time; duration: Time; animate?: Animate; colour?: string; pin?: Pin | null }
export type Corner = "topLeft" | "topRight" | "bottomLeft" | "bottomRight";
export interface Brand { logo: string | null; handle: string; corner: Corner; accent: string; show: boolean; colours?: string[] }
export interface BrandProfile { id: string; name: string; brand: Brand }
export interface BrandProfiles { active: string | null; list: BrandProfile[] }
/** An accent with a text colour that reads on it (WCAG ratio in `contrast`). */
export interface Palette { id: "picture" | "bold" | "soft"; accent: string; text: string; colours: string[]; contrast: number }
export const DEFAULT_BRAND: Brand = { logo: null, handle: "", corner: "topRight", accent: "#ff7a45", show: true };
export interface Timeline {
  formatVersion: number; settings: Settings;
  assets: Record<Id, Asset>; tracks: Track[];
  transcripts?: Record<Id, Transcript>;
  translations?: Record<Id, Transcript>;
  captions: CaptionStyle;
  titles?: Title[];
  stickers?: Sticker[];
  markers?: Marker[];
  brand?: Brand | null;
  progress?: ProgressBar | null;
  overlays?: Overlay[];
  particles?: Particles[];
  groups?: Record<Id, Group>;
  episode?: Episode | null;
  /** Files made by AI from a person's voice, by asset id (v1.9). */
  aiMade?: Record<Id, { kind: "clonedVoice" | "convertedVoice" | "lipSync" | "talkingPhoto" | "unknown"; voice: string }>;
  /** Pictures and clips found online (free stock): where each came from, by asset id. */
  credits?: Record<Id, Credit>;
  /** 3D scenes: characters, objects and a place, drawn over the picture. */
  stages?: Stage[];
}

/** 3D scenes (qassa-stage). Colours are "#rrggbb". */
export type StageStyle = "cartoon" | "clay" | "lowPoly" | "flat" | "glossy" | "neon";
export type Shot = "close" | "medium" | "wide";
export type CameraMove = "still" | "drift" | "orbit" | "pushIn";
export type FigureKind = "woman" | "man" | "girl" | "boy" | "robot";
export type HairStyle = "short" | "long" | "bun" | "curly" | "ponytail" | "bald";
export type HeadCover = "none" | "hijab" | "ghutra" | "cap";
export type Gesture = "wave" | "point" | "nod" | "shrug" | "think" | "cheer" | "thumbsUp";
export interface FigureLook {
  kind?: FigureKind; skin: string; hair?: HairStyle; hairColour: string; cover?: HeadCover; coverColour?: string;
  top: string; bottom: string; glasses?: boolean; beard?: boolean; robe?: boolean; fromPhoto?: boolean;
}
export interface Figure { id: Id; name?: string; look: FigureLook; at?: number; turn?: number; voice?: Id | null; moves?: { at: Time; gesture: Gesture }[] }
export interface Prop { id: Id; kind: string; x?: number; depth?: number; scale?: number; colour?: string | null; image?: string | null; model?: string | null; spin?: boolean }
export interface Stage {
  id: Id; start: Time; duration: Time; style?: StageStyle; shot?: Shot; camera?: CameraMove;
  place: string; backdrop?: string | null; tint?: string | null; figures: Figure[]; props: Prop[];
  x: number; y: number; size: number;
}
/** The series a video is an episode of: its look goes on clips added, its ending stays last. */
export interface Episode { series: string; number: number; look?: Look | null; outro?: Id | null }

/** The starter library (assets/library/manifest.json). */
export type LibraryKind = "shape" | "text-holder" | "card" | "cta" | "intro" | "outro" | "transition" | "sticker" | "sound" | "font";
export interface Bilingual { en: string; ar: string }
export interface LibraryField { id: string; label: Bilingual; default: Bilingual; maxChars?: number; maxLines?: number; box?: { x: number; y: number; w: number; h: number }; size?: number }
export interface LibraryItem {
  id: string; kind: LibraryKind; name: Bilingual; tags: { en: string[]; ar: string[] }; file: string;
  licence: string; author: string; source?: string; attribution: string | null;
  fields?: LibraryField[]; durationSec?: number; sound?: string; size?: { w: number; h: number }; theme?: string; pattern?: unknown;
}
export interface Library { dir: string; items: LibraryItem[] }
export interface OverlayField { id: string; maxLines: number; w: number; size: number }
/** A library item on the video: x and y are its middle and size its width, as parts of the frame. */
export interface Overlay {
  id: Id; item: string; file: string; x: number; y: number; size: number; start: Time; duration: Time;
  texts?: Record<string, string>; full?: boolean; fixedColours?: boolean; fields?: OverlayField[]; animate?: Animate;
}

export interface Snapshot {
  timeline: Timeline; revision: number; undoDepth: number;
  canUndo: boolean; canRedo: boolean;
  undoLabel: string | null; redoLabel: string | null;
  projectPath: string | null; dirty: boolean; missingMedia: string[];
  /** Made with a newer Qassa: it opens, but changes are never saved. */
  readOnly?: boolean;
}

export type Edge = "start" | "end";
export type Command =
  | { command: "split"; clip: Id; at: Time; newClip: Id }
  | { command: "trim"; clip: Id; edge: Edge; to: Time }
  | { command: "move"; clip: Id; track: Id; start: Time }
  | { command: "delete"; clips: Id[]; ripple: boolean }
  | { command: "setVolume"; clips: Id[]; volume: number }
  | { command: "setSound"; clips: Id[]; sound: Sound | null }
  | { command: "setLayer"; clips: Id[]; layer: Layer | null }
  | { command: "slip"; clip: Id; by: Time }
  | { command: "roll"; clip: Id; to: Time }
  | { command: "cleanVoice"; clips: Id[]; clean: boolean; voice?: VoicePreset }
  | { command: "duckTracks"; tracks: Id[]; duck: boolean }
  | { command: "setCaptionStyle"; style: CaptionStyle }
  | { command: "setTranslations"; translations: [Id, Transcript][]; show: boolean }
  | { command: "removeCaptions" }
  | { command: "moveSpan"; from: Time; to: Time; at: Time; tracks: Id[] }
  | { command: "addTitle"; title: Title }
  | { command: "editTitle"; title: Title }
  | { command: "removeTitle"; id: Id }
  | { command: "addSticker"; sticker: Sticker }
  | { command: "editSticker"; sticker: Sticker }
  | { command: "animateSticker"; id: Id; animate: Animate | null }
  | { command: "removeSticker"; id: Id }
  | { command: "setBrand"; brand: Brand | null }
  | { command: "setProgressBar"; bar: ProgressBar | null }
  | { command: "setBackdrop"; clips: Id[]; backdrop: Backdrop | null }
  | { command: "setGreenScreen"; clips: Id[]; key: GreenScreen | null }
  | { command: "setSteady"; clips: Id[]; steady: boolean }
  | { command: "setAudio"; clips: Id[]; track?: number; ears?: Ears }
  | { command: "setTransition"; clips: Id[]; transition: Transition | null }
  | { command: "setSpeed"; clips: Id[]; speed: number }
  | { command: "setMotion"; clip: Id; motion: Motion | null }
  | { command: "autoZoom" }
  | { command: "autoZoomEvery"; gap: number; scale: number }
  | { command: "setPicture"; clips: Id[]; picture: Picture | null }
  | { command: "place"; clips: Id[]; place: Place }
  | { command: "addMarker"; marker: Marker }
  | { command: "editMarker"; marker: Marker }
  | { command: "removeMarker"; id: Id }
  | { command: "setLook"; clips: Id[]; look: Look | null; each?: Look[] }
  | { command: "addOverlay"; overlay: Overlay }
  | { command: "editOverlay"; overlay: Overlay }
  | { command: "removeOverlay"; id: Id }
  | { command: "setRamp"; clip: Id; ramp: Ramp | null }
  | { command: "setPlugins"; clips: Id[]; plugins: PluginUse[] }
  | { command: "pin"; id: Id; pin: Pin | null }
  | { command: "addParticles"; particles: Particles }
  | { command: "editParticles"; particles: Particles }
  | { command: "removeParticles"; id: Id }
  | { command: "addStage"; stage: Stage }
  | { command: "editStage"; stage: Stage }
  | { command: "removeStage"; id: Id };

export const seconds = (t: Time) => t / TICKS_PER_SECOND;
export const ticks = (s: number) => Math.round(s * TICKS_PER_SECOND);
export const clipEnd = (c: Clip) => c.start + c.duration;
export const timelineEnd = (tl: Timeline) =>
  Math.max(0, ...tl.tracks.flatMap((t) => t.clips.map(clipEnd)), ...(tl.stages ?? []).map((s) => s.start + s.duration));
export const frameTicks = (s: Settings) => Math.round((TICKS_PER_SECOND * s.fps.den) / s.fps.num);

export function formatTime(t: Time, s?: Settings): string {
  const total = Math.max(0, seconds(t));
  const m = Math.floor(total / 60);
  const sec = Math.floor(total % 60);
  const fps = s ? s.fps.num / s.fps.den : 30;
  const f = Math.floor((total - Math.floor(total)) * fps + 1e-6);
  return `${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}:${String(f).padStart(2, "0")}`;
}

/** The group a stand-in file stands for (nested clips), if it is one. */
export const groupOf = (a: Asset | undefined): Id | null => (a?.path.startsWith("group:") ? a.path.slice(6) : null);

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** Friendly clock for people: "0:07", "1:02:03". */
export function formatClock(t: Time): string {
  const total = Math.max(0, Math.floor(seconds(t)));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const sec = String(total % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
}

/** How a cleaned voice sounds. */
export type VoicePreset = "studio" | "natural" | "podcast";

// ---- v1.7: clip check (after import) and ready-to-post check (before export) ----

/** The one-click fix for a clip problem, using a tool Qassa already has. */
export type ClipFix =
  | { kind: "brighten" }
  | { kind: "steady" }
  | { kind: "turn"; rotate: number }
  | { kind: "louder"; volume: number }
  | { kind: "makeVertical" };
export type ClipIssueCode = "dark" | "shaky" | "sideways" | "shape" | "quiet" | "distorted" | "faceCut";
export interface ClipIssue { code: ClipIssueCode; fix: ClipFix | null; filmAgain: boolean }
export interface ClipReport { asset: Id; name: string; issues: ClipIssue[]; noFaces: boolean }

export type PostCode = "safeArea" | "punctuation" | "direction" | "contrast" | "faces" | "loudness" | "length" | "aiLabel" | "licences" | "shareAlike";
export interface PostFix { label: string; commands: Command[] }
export interface PostItem {
  code: PostCode; ok: boolean; reason: string; count: number;
  value: number | null; sample: string | null; at: Time | null; fix: PostFix | null;
}
/** `safe` is left, top, width, height as parts of the frame (null for wide videos). */
/** `revision`: the project's revision the check (and its fixes) was made from. */
export interface PostReport { items: PostItem[]; safe: [number, number, number, number] | null; revision: number }

/** Where a file found online came from and its licence ("CC BY-SA 4.0", "CC0", "Pexels License"). */
export interface Credit { sourceUrl: string; author: string; licence: string; site: string; title?: string; licenceUrl?: string }
