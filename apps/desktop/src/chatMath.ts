import { languageName } from "./langNames";
import type { ChatStep, StepResult } from "./chatRun";
import type { Key, Lang } from "./i18n";
import type { Timeline } from "./types";

type T = (key: Key, vars?: Record<string, string | number>) => string;

/** Requests to start from: each one is known to the simple rules, so they
 * work with no model downloaded. */
export const SUGGESTIONS: Record<Lang, string[]> = {
  en: ["Remove pauses and bad takes", "Make it vertical with captions", "Add calm music and a fade out", "Clean up my voice"],
  ar: ["احذف السكتات والمحاولات المكررة", "اجعله طولي مع ترجمة", "أضف موسيقى هادئة وتلاشي في النهاية", "نظف صوتي"],
};

const MOODS: Record<string, Key> = {
  calm: "moodCalm",
  chill: "moodChill",
  upbeat: "moodUpbeat",
  inspiring: "moodInspiring",
  arabic: "moodArabic",
  drums: "moodDrums",
};

/** One step as a person would say it: "Add Arabic captions". */
export function stepName(t: T, step: ChatStep): string {
  const v = step.value ?? "";
  switch (step.tool) {
    case "captions":
      return t(v === "ar" ? "tool:captionsAr" : v === "en" ? "tool:captionsEn" : "tool:captions");
    case "music":
      return t("tool:music", { mood: t(MOODS[v] ?? "moodCalm") });
    case "title":
      return v ? t("tool:titleText", { text: v }) : t("tool:title");
    case "speed":
      return t("tool:speed", { n: Math.min(3, Math.max(0.5, Number(v) || 1.5)) });
    case "look":
      return v === "auto" || !v ? t("tool:lookAuto") : t("tool:look", { name: t(`look_${v}` as Key) });
    case "background":
      return t(v && v !== "blur" ? "tool:backgroundColour" : "tool:background");
    case "speak":
      return v ? t("tool:speakText", { text: v }) : t("tool:speak");
    case "cover":
      return t("tool:cover");
    case "postKit":
      return t("tool:postKit");
    case "translate":
      return t("tool:translate", { lang: languageName(v || "en", typeof document === "undefined" ? "en" : document.documentElement.lang || "en") });
    case "captionStyle":
      return t(v === "animated" ? "tool:captionsAnimated" : "tool:captionStyle");
    case "transitions":
      return t(v === "none" ? "tool:transitionsOff" : "tool:transitions");
    case "speedCurve":
      return v === "off" ? t("tool:speedCurveOff") : t("tool:speedCurve", { name: t(`ramp_${RAMPS.includes(v) ? v : "bullet"}` as Key) });
    case "move3d":
      return t("tool:move3d", { name: t(`move3d_${MOVES.includes(v) ? v : "float"}` as Key) });
    case "colourStep":
      return t("tool:colourStep", { name: t(`stepOn_${PICK_NAMES.includes(v) ? v : "sky"}` as Key) });
    case "particles":
      return t("tool:particles", { name: t(`particles_${PARTICLE_NAMES.includes(v) ? v : "sparkles"}` as Key) });
    case "pin":
      return t(v === "face" ? "tool:pinFace" : "tool:pin");
    case "plugin":
      return t("tool:plugin", { name: v || "?" });
    default: {
      const key = `tool:${step.tool}` as Key;
      return t(key) === key ? step.tool : t(key);
    }
  }
}

const RAMPS = ["slowMiddle", "slowEnd", "speedUp", "bullet"];
const MOVES = ["flip", "swing", "tiltBack", "float"];
const PICK_NAMES = ["skin", "sky", "greens", "reds", "shadows", "highlights"];
const PARTICLE_NAMES = ["confetti", "snow", "sparkles", "bubbles", "rain", "hearts", "dust", "embers"];

const ERRORS = ["needSpeakWords", "needWords", "noSound", "noPicture", "needTitleWords", "stopped", "unknownTool", "needMusic", "noBeat", "needClips", "noVideo", "needTitle", "needTwoClips", "noPlugin"];

/** The engine's reason a beat cut could not run, as a word the app can say in either language. */
export function beatError(e: unknown): "needMusic" | "noBeat" | "needClips" | null {
  const m = String(e);
  if (m.includes("add music first")) return "needMusic";
  if (m.includes("no clear beat")) return "noBeat";
  if (m.includes("two or more clips")) return "needClips";
  return null;
}

/** What a finished step says under its name. Empty when "done" says it all. */
export function resultText(t: T, r: StepResult): string {
  if (!r.ok) return ERRORS.includes(r.error) ? t(`chatErr:${r.error}` as Key) : r.error;
  if (!r.note) return "";
  if (r.note.startsWith("found:")) return t("chatFound", { n: Number(r.note.slice(6)) });
  if (r.note.startsWith("unknown:")) return t("chatNote:sceneUnknown", { words: r.note.slice(8) });
  if (r.note.startsWith("bpm:")) return t("chatBeat", { n: Number(r.note.slice(4)) });
  const key = `chatNote:${r.note}` as Key;
  return t(key) === key ? "" : t(key);
}

/** Music at or under this volume sits well below a voice. */
export const MUSIC_LOW = 0.25;

/**
 * What "add <want> captions" still needs when words are already written:
 * nothing, turning them on, showing what was said instead of a translation
 * ("original"), showing an existing translation ("shown"), or a new
 * translation (e.g. Arabic captions over English speech).
 */
export function captionsNeed(tl: Timeline, want: "ar" | "en" | null): "ok" | "enable" | "original" | "shown" | "translate" {
  const said = Object.values(tl.transcripts ?? {});
  const tr = Object.values(tl.translations ?? {});
  const is = (lang: string) => want !== null && lang.toLowerCase().startsWith(want);
  const translated = !!tl.captions?.translated && tr.length > 0;
  const enabled = !!tl.captions?.enabled;
  const showing = translated ? tr : said;
  if (want === null || showing.every((t) => is(t.language))) return enabled ? "ok" : "enable";
  if (said.length > 0 && said.every((t) => is(t.language))) return "original";
  if (tr.length > 0 && tr.every((t) => is(t.language))) return "shown";
  return "translate";
}
