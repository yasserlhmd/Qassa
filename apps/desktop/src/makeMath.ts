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

/** Every error code the app's side sends as "make:<code>". */
export const MAKE_ERRORS = [
  "product", "notInstalled", "outOfMemory", "busy", "noWords", "notHere", "photo", "failed", "network", "damaged", "system",
  "notReady", "oldSystem", "runtime", "room", "cancelled", "unknown", "video",
] as const;

/** The plain-words reason a part is not offered, as a message key. */
export function whyNot(problem: string | null): "makeNeedCard" | "makeNeedMemory" | "makeNeedComputer" | "makeNeedSystem" | "makeNeedNewer" | "makeNotYet" {
  if (problem === "oldSystem") return "makeNeedNewer";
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

/** Words that always ask for a product or its pack shot (matched by stem). */
const PRODUCT_WORDS = [
  "product", "package", "packaging", "packshot", "bottle", "jar", "tube", "vial", "flask", "tin", "canister", "sachet", "pouch",
  "carton", "perfume", "fragrance", "cosmetics", "serum", "lotion", "logo", "brand", "merchandise", "packet", "jewellery",
  "منتج", "عبوة", "علبة", "زجاجة", "قارورة", "أنبوب", "شعار", "ماركة", "عطر", "سيروم", "مستحضر", "غلاف", "تغليف", "قنينة", "برطمان", "مرطب", "كرتونة",
];
/** Words that ask for a product only when the product itself is one ("gift box"). */
const MAYBE_PRODUCT_WORDS = ["box", "item", "label", "pack", "bag", "can", "container", "case"];
const STOP = [
  "the", "and", "for", "with", "you", "your", "our", "new", "my", "a", "an", "of", "in", "on", "to", "is", "it", "by", "at", "or",
  "من", "في", "على", "مع", "هذا", "هذه", "عن", "او", "ما", "لا",
];

/** Lower case, Arabic marks out, letter forms made one (as the app's side does). */
export function fold(s: string): string {
  return s
    .replace(/[\u064B-\u065F\u0670\u0640]/g, "")
    .replace(/[أإآ]/g, "ا")
    .replace(/ة/g, "ه")
    .replace(/ى/g, "ي")
    .toLowerCase();
}
const wordsOf = (s: string) => fold(s).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
const isArabic = (w: string) => /[؀-ۿ]/.test(w);
const len = (w: string) => [...w].length;

/** A word's stem, so its forms match (العلبة, بالعلبة, علبتها: علب; bottles: bottl). Same as the app's side. */
export function stem(word: string): string {
  let s = fold(word);
  const cut = (pre: string) => (s.startsWith(pre) && len(s) - len(pre) >= 3 ? ((s = s.slice(pre.length)), true) : false);
  if (isArabic(s)) {
    if (!cut("و")) cut("ف");
    if (!cut("لل")) {
      if (!cut("ب") && !cut("ل")) cut("ك");
      cut("ال");
    }
    for (const ends of [["ها", "هم", "كم", "نا", "ه", "ي"], ["ات", "ون", "ين", "ان"], ["ت"]]) {
      const e = ends.find((x) => s.endsWith(x) && len(s) - len(x) >= 3);
      if (e) s = s.slice(0, s.length - e.length);
    }
    return s;
  }
  s = s.replace(/'s$/, "").replace(/'$/, "");
  for (const e of ["es", "s", "e"]) {
    if (len(s) > 3 && s.endsWith(e) && !s.endsWith("ss")) {
      s = s.slice(0, s.length - e.length);
      break;
    }
  }
  return s;
}

const SOUND: Record<string, string> = {
  c: "k", q: "k", k: "k", g: "j", j: "j", v: "f", f: "f", p: "b", b: "b", x: "ks",
  ب: "b", ت: "t", ط: "t", ث: "t", ج: "j", غ: "j", خ: "k", ق: "k", ك: "k", د: "d", ض: "d", ذ: "d", ر: "r", ز: "z", ظ: "z", س: "s", ش: "s", ص: "s", ف: "f", ل: "l", م: "m", ن: "n",
};
const PAIRS: Record<string, string> = { sh: "s", ch: "s", kh: "k", gh: "j", dh: "d", th: "t", ph: "f" };

/** The sound of a name in Latin consonants ("Najm" and "نجم" are both "njm"). Same as the app's side. */
export function skeleton(word: string): string {
  const w = [...fold(word)];
  let out = "";
  for (let i = 0; i < w.length; i++) {
    const pair = PAIRS[w[i] + (w[i + 1] ?? "")];
    if (pair) {
      out += pair;
      i++;
    } else if ("aeiouywh".includes(w[i])) {
      continue;
    } else if (SOUND[w[i]] !== undefined) {
      out += SOUND[w[i]];
    } else if (/[a-z]/.test(w[i])) {
      out += w[i];
    }
  }
  return out.replace(/(.)\1+/g, "$1");
}

/** In an ad: the words name the product (its name or brand, in either
 * script, in any form), or ask for one. Such a picture is never made (an
 * ad shows the real product, from real photos). Same as the app's side. */
export function mentionsProduct(words: string, product: string): boolean {
  const asked = wordsOf(words).map(stem);
  const always = PRODUCT_WORDS.map(stem);
  if (asked.some((w) => always.includes(w))) return true;
  const name = wordsOf(product).filter((w) => len(w) >= 2 && !STOP.includes(w));
  const nameStems = name.map(stem);
  const maybe = MAYBE_PRODUCT_WORDS.map(stem);
  if (asked.some((w) => maybe.includes(w) && nameStems.includes(w))) return true;
  if (asked.some((w) => nameStems.includes(w))) return true;
  return wordsOf(words)
    .filter((w) => len(w) >= 3)
    .some((w) => {
      const k = skeleton(w);
      return name.some((n) => isArabic(n) !== isArabic(w) && len(skeleton(n)) >= 3 && skeleton(n) === k);
    });
}

/** What names what an ad sells, for the rule above: its name and brand —
 * not its description, whose words ("summer", "skin") any background may
 * share. Before the ad is written, the start of what was typed, up to the
 * first ":" "-" "," or full stop (at most three words), stands for the name. */
export function adGuard(selling: string, name?: string | null, brand?: string | null): string {
  const named = [name ?? "", brand ?? ""].join(" ").trim();
  if (named) return named;
  const first = (selling.split("\n")[0] ?? "").split(/[:：\-–—,،.|]/)[0] ?? "";
  return first.trim().split(/\s+/).slice(0, 3).join(" ");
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
