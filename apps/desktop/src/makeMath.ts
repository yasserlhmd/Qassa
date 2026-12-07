// "Make new things": the optional AI pack (pictures, short clips and music
// from words; depth motion for a still photo). The pure parts: which parts
// this device offers, the size and time shown before a download, the words
// asked for per scene, the ad rule (never the product), and putting what
// was made into a scene plan with its AI mark and credit.
import type { Credit } from "./types";
import type { AiMark, Frame, ScenePlan } from "./sceneMath";

export type MakeKind = "picture" | "clip" | "depth" | "music";
export const MAKE_KINDS: MakeKind[] = ["picture", "clip", "depth", "music"];
export type MakeLevel = "fast" | "slower" | "lighter" | "notHere";
export interface MakeFit { level: MakeLevel; engine: "vulkan" | "metal" | "cpu"; secondsEach: number; reason: string | null; offload: boolean }
export interface MakePlan { kind: MakeKind; engine: string; downloadBytes: number; diskBytes: number }
export interface MakePart {
  kind: MakeKind; model: string; licence: string; maker: string; installed: boolean; bytes: number; partial: number;
  plan: MakePlan | null; problem: string | null; modelBytes: number; fit: MakeFit;
}
export interface MakeState { parts: MakePart[]; fake: boolean }
/** Something made, ready for a scene. */
export interface Made { path: string; seconds: number; width: number; height: number; mark: AiMark; credit: Credit }
export type PictureStyle = "photo" | "drawing" | "calm" | "bright";
export type MusicMood = "calm" | "upbeat" | "warm" | "epic" | "lofi";
export const MUSIC_MOODS: MusicMood[] = ["calm", "upbeat", "warm", "epic", "lofi"];
export type DepthMove = "push" | "pan" | "rise";
export const DEPTH_MOVES: DepthMove[] = ["push", "pan", "rise"];

/** The parts offered on this device, and those it can't run (with why). */
export function offeredParts(state: MakeState | null): { shown: MakePart[]; hidden: MakePart[] } {
  const parts = state?.parts ?? [];
  return { shown: parts.filter((p) => !p.problem), hidden: parts.filter((p) => !!p.problem) };
}

/** Whether a part is set up and can be used now. */
export function partReady(state: MakeState | null, kind: MakeKind): boolean {
  return !!state?.parts.find((p) => p.kind === kind && p.installed && !p.problem);
}

/** The plain-words reason a part is not offered, as a message key. */
export function whyNot(problem: string | null): "makeNeedCard" | "makeNeedMemory" | "makeNeedComputer" | "makeNeedSystem" | "makeNotYet" {
  if (problem === "memory") return "makeNeedMemory";
  if (problem === "phone") return "makeNeedComputer";
  if (problem === "system") return "makeNeedSystem";
  if (problem === "notReady") return "makeNotYet";
  return "makeNeedCard";
}

/** About how many minutes a download takes on a typical home line (50 Mbit/s). */
export function downloadMinutes(bytes: number, mbps = 50): number {
  return Math.max(1, Math.ceil((bytes * 8) / (mbps * 1e6) / 60));
}

/** How long one thing takes, in words' numbers: seconds under 90, else minutes. */
export function eachTime(seconds: number): { n: number; unit: "seconds" | "minutes" } {
  return seconds < 90 ? { n: Math.max(5, Math.round(seconds / 5) * 5), unit: "seconds" } : { n: Math.round(seconds / 60), unit: "minutes" };
}

/** A scene's line as words to ask for: list numbers, tags and links out. */
export function sceneWords(line: string): string {
  return line
    .split(/\s+/)
    .filter((w) => w && !/^[#@]/.test(w) && !/:\/\//.test(w) && !/^www\./.test(w))
    .join(" ")
    .replace(/^[\p{N}]+[.)]\s*/u, "")
    .replace(/[\p{Extended_Pictographic}]/gu, "")
    .trim();
}

/** The words to ask for, one per scene that has words (at most `max`). */
export function pictureWords(lines: string[], max = 6): string[] {
  return lines.map(sceneWords).filter(Boolean).slice(0, max);
}

const PRODUCT_WORDS = ["product", "products", "packaging", "package", "bottle", "box", "logo", "brand", "label", "item", "merchandise", "منتج", "المنتج", "منتجي", "منتجنا", "عبوة", "العبوة", "علبة", "العلبة", "شعار", "الشعار", "ماركة"];
const STOP = ["the", "and", "for", "with", "you", "your", "our", "new", "من", "في", "على", "مع", "هذا", "هذه"];

/** Lower case, Arabic marks out, letter forms made one (as the app's side does). */
export function fold(s: string): string {
  return s
    .replace(/[ً-ٰٟـ]/g, "")
    .replace(/[أإآ]/g, "ا")
    .replace(/ة/g, "ه")
    .replace(/ى/g, "ي")
    .toLowerCase();
}
const wordsOf = (s: string) => fold(s).split(/[^\p{L}\p{N}]+/u).filter(Boolean);

/** In an ad: the words name the product, or ask for one. Such a picture is
 * never made (an ad shows the real product, from real photos). */
export function mentionsProduct(words: string, product: string): boolean {
  const asked = wordsOf(words);
  const generic = PRODUCT_WORDS.map(fold);
  if (asked.some((w) => generic.includes(w))) return true;
  const name = wordsOf(product).filter((w) => [...w].length >= 3 && !STOP.includes(w));
  return asked.some((w) => name.includes(w));
}

/** Everything that names what an ad sells, for the rule above. */
export function adGuard(selling: string, name?: string | null, brand?: string | null): string {
  return [selling.split("\n")[0] ?? "", name ?? "", brand ?? ""].join(" ").trim();
}

/** Music from words: the video's length, kept between 10 seconds and 5 minutes. */
export function musicSeconds(videoSeconds: number): number {
  return Math.min(300, Math.max(10, Math.round(videoSeconds || 0)));
}

/** A photo's moved copy (depth motion) put in its scenes: over the whole
 * frame for a photo or blurred photo, in the photo's own box for a framed
 * product shot (the real product, only moved), each with its AI mark and
 * credit. The scene's own zoom is dropped (the copy already moves). */
export function withDepth(plan: ScenePlan, moved: Record<string, Made>, frame: Frame): ScenePlan {
  return {
    ...plan,
    scenes: plan.scenes.map((s) => {
      if (s.clip) return s;
      const b = s.background;
      if ((b.kind === "photo" || b.kind === "blur") && moved[b.path]) {
        const m = moved[b.path];
        return { ...s, background: b.kind === "blur" ? b : { kind: "photo", path: b.path }, clip: { path: m.path, from: 0, box: null, volume: 0 }, motion: [], credit: m.credit, made: m.mark };
      }
      if (b.kind === "framed" && moved[b.path]) {
        const m = moved[b.path];
        const aspect = m.width / Math.max(1, m.height);
        const bw = Math.min(b.size * frame.w, b.size * frame.h * aspect);
        const bh = bw / aspect;
        const box = { x: 0.5 - bw / frame.w / 2, y: Math.max(0, b.y - bh / frame.h / 2), w: bw / frame.w, h: bh / frame.h };
        // The moved copy takes the photo's place on its colours.
        return { ...s, background: { kind: "gradient", top: b.top, bottom: b.bottom }, clip: { path: m.path, from: 0, box, round: 0.04, volume: 0 }, motion: [], credit: m.credit, made: m.mark };
      }
      return s;
    }),
  };
}
