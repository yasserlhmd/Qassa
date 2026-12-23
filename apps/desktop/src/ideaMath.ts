// Make a video from an idea: helpers for the steps (idea, questions, plan, make).
import type { AdLang, AdPlan, AdScript, BeatKind, Dialect, Placement } from "./adsMath";
import type { TtsVoice } from "./api";
import type { Key } from "./i18n";
import type { Credit } from "./types";

export type IdeaGoal = "teach" | "list" | "story" | "opinion";
export type IdeaVoice = "face" | "voiceOnly" | "textOnly";
export interface IdeaBrief {
  topic: string;
  goal: IdeaGoal | null;
  audience: string | null;
  points: string[];
  ending: string | null;
  dialect: Dialect;
  placements: Placement[];
  voice: IdeaVoice;
  answered: string[];
}
/** Same shape as an ad plan: angles with 15/30/60 s scripts, hooks and shots. */
export type IdeaPlan = AdPlan;
/** An idea's script has points and an ending where an ad has a problem, a fix and a call to buy. */
export const IDEA_BEAT_KEYS: Record<BeatKind, Key> = { hook: "adBeatHook", problem: "ideaBeatPoint", fix: "ideaBeatPoint", proof: "ideaBeatPoint", cta: "ideaBeatEnding" };
/** One scene of a text video; `icon` and `picture` are its look (see cardMath). */
export interface IdeaCard { kind: BeatKind; spoken: string; onScreen: string; icon?: string; picture?: { path: string; credit?: Credit | null } | null }
export type IdeaWay = "film" | "text";

export const ideaBrief = (lang: AdLang): IdeaBrief => ({
  topic: "",
  goal: null,
  audience: null,
  points: [],
  ending: null,
  dialect: lang === "en" ? "english" : "gulf",
  placements: ["tikTok", "reels"],
  voice: "face",
  answered: [],
});

/** No filming means the text-and-voice way; anything else is filmed. */
export const wayFor = (voice: IdeaVoice): IdeaWay => (voice === "textOnly" ? "text" : "film");

/** The script's parts as cards; a part with no words at all is left out. */
export function textCards(script: AdScript): IdeaCard[] {
  return script.beats.map((b) => ({ kind: b.kind, spoken: b.spoken.trim(), onScreen: b.onScreen.trim() })).filter((c) => c.spoken || c.onScreen);
}

/** Voices for the script's language, the ones already downloaded first. */
export function voicesFor(voices: TtsVoice[], lang: AdLang): TtsVoice[] {
  return voices.filter((v) => v.language === lang).sort((a, b) => Number(a.missing > 0) - Number(b.missing > 0));
}

/** The voice picked first for a text-and-voice video: the first Piper voice
 * offered, or `own` ("My own voice") where Piper cannot read (phones). Null
 * while the voices are still loading. */
export function startVoice(offered: readonly { id: string }[], piper: boolean, own: string): string | null {
  if (!piper) return own;
  return offered[0]?.id ?? null;
}

/** The project's name: the idea, short; else the fallback. */
export function draftName(topic: string, fallback: string): string {
  const one = topic.replace(/\s+/g, " ").trim();
  if (!one) return fallback;
  const chars = Array.from(one);
  return chars.length > 40 ? `${chars.slice(0, 39).join("").trim()}…` : one;
}

/** The idea flow's own errors ("idea:<code>"), as a word key. */
export function ideaErrorCode(e: unknown): string | null {
  const m = /^idea:(\w+)/.exec(String(e));
  return m ? m[1] : null;
}

/** The script without the parts that still wait for a point ("[your third point]"). */
export function filled(script: AdScript): AdScript {
  const beats = script.beats.filter((b) => !/\[(?:your \w+ point|فكرتك [^\]]+)\]/iu.test(b.spoken));
  return beats.length === script.beats.length ? script : { ...script, beats };
}

/** Several points typed on one line ("sleep early, no phone, a dark room") become lines. */
export function pointLines(text: string): string {
  if (text.trim().includes("\n")) return text;
  const parts = text
    .replace(/(?:^|\s)[0-9\u0660-\u0669]{1,2}[.)-]\s*/gu, ";")
    .split(/[;؛،,]/u)
    .map((x) => x.trim().replace(/^(?:and|و)\s+/iu, ""))
    .filter(Boolean);
  return parts.length > 1 ? parts.join("\n") : text;
}

/** A subject that says what kind of video it is ("3 tips for …") is not asked again. */
export const isList = (topic: string): boolean =>
  /[0-9\u0660-\u0669]|\b(?:tips?|steps?|ways|reasons|mistakes|things|ideas|rules)\b|نصائح|نصيحة|خطوات|طرق|أسباب|اسباب|أخطاء|اخطاء|أفكار|افكار|قواعد/iu.test(topic);
