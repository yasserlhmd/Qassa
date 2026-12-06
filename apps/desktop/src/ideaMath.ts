// Make a video from an idea: helpers for the steps (idea, questions, plan, make).
import type { AdLang, AdPlan, AdScript, BeatKind, Dialect, Placement } from "./adsMath";
import type { TtsVoice } from "./api";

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
export interface IdeaCard { kind: BeatKind; spoken: string; onScreen: string }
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
