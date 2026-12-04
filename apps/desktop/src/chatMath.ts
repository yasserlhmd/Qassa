import { languageName } from "./langNames";
import type { ChatStep, StepResult } from "./chatRun";
import type { Key, Lang } from "./i18n";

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
    default: {
      const key = `tool:${step.tool}` as Key;
      return t(key) === key ? step.tool : t(key);
    }
  }
}

const ERRORS = ["needSpeakWords", "needWords", "noSound", "noPicture", "needTitleWords", "stopped", "unknownTool"];

/** What a finished step says under its name. Empty when "done" says it all. */
export function resultText(t: T, r: StepResult): string {
  if (!r.ok) return ERRORS.includes(r.error) ? t(`chatErr:${r.error}` as Key) : r.error;
  if (!r.note) return "";
  if (r.note.startsWith("found:")) return t("chatFound", { n: Number(r.note.slice(6)) });
  const key = `chatNote:${r.note}` as Key;
  return t(key) === key ? "" : t(key);
}
