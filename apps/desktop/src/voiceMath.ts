// "Your voice" (v1.9): the reading scripts, voice ids for copied voices,
// word notes as the panel edits them, and error codes in words. Pure, so
// it can be tested.
import type { Key } from "./i18n";

/** A copied voice as the app lists it. */
export interface VoiceProfile {
  id: string;
  name: string;
  /** The app owner's own voice (not another person's). */
  own: boolean;
  language: string;
  created: number;
  canRead: boolean;
  canChange: boolean;
}

export interface WordNote {
  written: string;
  say: string;
}

export interface VoiceState {
  profiles: VoiceProfile[];
  notes: WordNote[];
  sync: boolean;
  /** Bytes to download before a voice can be made (0: ready). */
  makeBytes: number;
  changeBytes: number;
}

export const PROFILE_PREFIX = "profile:";

/** The voice id that reads with a copied voice. */
export function profileVoice(id: string): string {
  return PROFILE_PREFIX + id;
}

export function isProfileVoice(voice: string | null | undefined): boolean {
  return !!voice && voice.startsWith(PROFILE_PREFIX);
}

/** The person's own voices first (newest first), then other people's. */
export function readingVoices(profiles: VoiceProfile[]): VoiceProfile[] {
  return profiles.filter((p) => p.canRead).sort((a, b) => Number(b.own) - Number(a.own) || b.created - a.created);
}

/** The voice to pick by default for "Read in my voice": the newest own one. */
export function myVoice(profiles: VoiceProfile[]): VoiceProfile | null {
  return readingVoices(profiles).find((p) => p.own) ?? null;
}

/** Text to read for the voice: about two minutes at an easy pace, with the
 * sounds of the language (Gulf Arabic, and English), short lines for the
 * teleprompter. Read in the person's own way is best. */
export const READING_SCRIPT: Record<"ar" | "en", string> = {
  ar: [
    "هلا والله، هذا صوتي، وأنا أقرأ هالكلام بهدوء وعلى راحتي.",
    "أحب أبدأ يومي بفنجان قهوة عربية، وشوية تمر، وجلسة مع الأهل.",
    "في الصيف الجو حار، بس الليل على البحر حلو، والهوا يبرد شوي.",
    "اليوم بقول لكم قصة صغيرة عن رحلة سويناها للبر مع الربع.",
    "طلعنا العصر، وحطينا الخيمة، وولعنا النار، وسوينا شاي بالهيل.",
    "ضحكنا وايد، وسولفنا عن أيام المدرسة، وعن أحلامنا الجاية.",
    "واحد منا قال: ليش ما نسوي فيديو ونشارك الناس هاللحظات؟",
    "فعلاً صورنا الغروب، والنجوم، وصوت النار وهي تطقطق.",
    "الأرقام بعد مهمة: واحد، اثنين، ثلاثة، أربعة، خمسة، ستة، سبعة، ثمانية، تسعة، عشرة.",
    "وأسماء المدن: الكويت، الرياض، دبي، أبوظبي، الدوحة، المنامة، مسقط.",
    "أحياناً أتكلم بسرعة، وأحياناً أبطئ عشان الكلام يوصل صح.",
    "وإذا تحمست، صوتي يرتفع شوي، وإذا هديت، يرجع ناعم.",
    "شكراً إنكم سمعتوني، وإن شاء الله نلتقي في الفيديو الجاي.",
    "مع السلامة، وانتبهوا على أنفسكم.",
  ].join("\n"),
  en: [
    "Hi, this is my voice, and I'm reading this slowly and calmly.",
    "Most mornings start with a strong coffee, a quick walk, and a plan for the day.",
    "Today I want to tell you a short story about a weekend trip to the desert.",
    "We left in the afternoon, set up the tent, and lit a small fire.",
    "We laughed a lot, talked about school, and about what we want to do next.",
    "Someone asked: why don't we film this and share it with everyone?",
    "So we filmed the sunset, the stars, and the crackle of the fire.",
    "Numbers matter too: one, two, three, four, five, six, seven, eight, nine, ten.",
    "And places: Kuwait, Riyadh, Dubai, Abu Dhabi, Doha, Manama, Muscat, and London.",
    "Sometimes I talk quickly, and sometimes I slow down so every word is clear.",
    "When I get excited my voice goes up a little, and when I relax it comes back down.",
    "Questions sound different too. Did you hear that? Isn't that nice?",
    "Thanks for listening, and I'll see you in the next video.",
    "Take care, and goodbye for now.",
  ].join("\n"),
};

/** Seconds a reading should last: at least, and about ideal. */
export const READING_MIN_SECONDS = 30;
export const READING_GOOD_SECONDS = 60;

/** How far along the reading is, in words for the meter: "short", "ok", "good". */
export function readingStage(seconds: number): "short" | "ok" | "good" {
  return seconds < READING_MIN_SECONDS ? "short" : seconds < READING_GOOD_SECONDS ? "ok" : "good";
}

/** Notes as the panel keeps them: blank rows dropped, spaces tidied. */
export function cleanNotes(rows: WordNote[]): WordNote[] {
  const tidy = (s: string) => s.replace(/\s+/g, " ").trim();
  return rows.map((r) => ({ written: tidy(r.written), say: tidy(r.say) })).filter((r) => r.written && r.say);
}

/** A voice error ("voice:<code>") as a key for its words, or null. */
export function voiceErrorKey(e: unknown): Key | null {
  const m = /voice:(\w+)/.exec(String(e));
  if (!m) return null;
  const known = [
    "noName", "notRecording", "noConsent", "tooShort", "readingShort", "busy", "notTheScript", "noProfile", "noTone",
    "noClip", "noSound", "speed", "noWord", "notOnTimeline", "silent", "changed", "noText", "notSameVoice", "notHere",
  ];
  return (known.includes(m[1]) ? `voiceErr_${m[1]}` : "voiceErr_other") as Key;
}

/** Why a consent was not accepted: the code, or the sentence (the words
 * that must be said are listed with it). */
export function notHeardKey(r: { codeHeard: boolean }): Key {
  return r.codeHeard ? "myVoiceNotHeardWords" : "myVoiceNotHeardCode";
}

/** Where the voice maker goes after making a voice failed: back to the
 * reading (the consent still holds), or to the start when the consent
 * itself is gone (it ran out). */
export function stepAfterFailedMake(e: unknown): "reading" | "name" {
  return /voice:noConsent/.test(String(e)) ? "name" : "reading";
}

/** The selected words in the text panel that "Fix one word" works on:
 * one to three words of one file, next to each other. */
export function fixable(words: { asset: string; index: number }[], range: [number, number] | null): { asset: string; index: number; count: number } | null {
  if (!range) return null;
  const picked = words.slice(range[0], range[1] + 1);
  if (picked.length === 0 || picked.length > 3) return null;
  const first = picked[0];
  const together = picked.every((w, i) => w.asset === first.asset && w.index === first.index + i);
  return together ? { asset: first.asset, index: first.index, count: picked.length } : null;
}
