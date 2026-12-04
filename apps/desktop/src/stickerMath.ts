// Stickers: the built-in set, where a new one goes, and which ones fit the
// words being said at the playhead.
import type { Sticker, Time, Timeline } from "./types";
import { TICKS_PER_SECOND } from "./types";

/** Built-in stickers (Twemoji, CC-BY 4.0), most used first, with words in
 * English and Arabic that call for them. */
export const STICKERS: { code: string; words: string[] }[] = [
  { code: "1f525", words: ["fire", "hot", "lit", "amazing", "نار", "رهيب", "حار"] },
  { code: "2764", words: ["love", "heart", "حب", "قلب", "أحب", "احب"] },
  { code: "1f602", words: ["funny", "lol", "joke", "laugh", "ضحك", "مضحك", "هههه"] },
  { code: "1f60d", words: ["beautiful", "gorgeous", "جميل", "حلو", "روعة"] },
  { code: "1f44d", words: ["like", "agree", "لايك", "موافق"] },
  { code: "1f44f", words: ["bravo", "congrats", "برافو", "أحسنت", "مبروك"] },
  { code: "1f389", words: ["party", "celebrate", "congratulations", "احتفال", "مبروك", "عيد"] },
  { code: "2728", words: ["magic", "sparkle", "shine", "جديد", "سحر"] },
  { code: "1f4af", words: ["hundred", "perfect", "exactly", "مية", "بالضبط", "تماما"] },
  { code: "1f914", words: ["think", "question", "hmm", "فكر"] },
  { code: "1f62e", words: ["wow", "واو", "معقول"] },
  { code: "1f92f", words: ["mind", "crazy", "insane", "unbelievable", "جنون", "خرافي"] },
  { code: "1f62d", words: ["sad", "cry", "حزين", "بكاء", "زعلان"] },
  { code: "1f60e", words: ["cool", "easy", "سهل", "كول"] },
  { code: "1f973", words: ["birthday", "yay", "ميلاد"] },
  { code: "1f64c", words: ["finally", "thank", "thanks", "أخيرا", "اخيرا", "شكرا"] },
  { code: "1f91d", words: ["deal", "together", "partner", "اتفاق", "شراكة"] },
  { code: "1f932", words: ["pray", "dua", "دعاء", "يارب"] },
  { code: "1f54b", words: ["mosque", "ramadan", "مسجد", "رمضان", "صلاة"] },
  { code: "1f319", words: ["night", "moon", "eid", "ليل", "قمر"] },
  { code: "2615", words: ["coffee", "morning", "قهوة", "صباح"] },
  { code: "1f4b0", words: ["money", "price", "cash", "rich", "فلوس", "سعر", "ريال", "مال"] },
  { code: "1f4c8", words: ["growth", "grow", "نمو", "زيادة"] },
  { code: "1f680", words: ["launch", "fast", "rocket", "إطلاق", "سريع", "انطلاق"] },
  { code: "1f4a1", words: ["idea", "tip", "trick", "فكرة", "نصيحة"] },
  { code: "1f3af", words: ["goal", "target", "focus", "هدف", "تركيز"] },
  { code: "26a0", words: ["warning", "careful", "mistake", "تحذير", "انتبه", "خطأ"] },
  { code: "2705", words: ["done", "correct", "صح", "صحيح", "تم"] },
  { code: "274c", words: ["wrong", "غلط", "ممنوع"] },
  { code: "2753", words: ["ask", "سؤال"] },
  { code: "2757", words: ["important", "attention", "مهم", "ضروري"] },
  { code: "1f440", words: ["انظر", "شاهد"] },
  { code: "1f447", words: ["below", "comment", "comments", "تعليق"] },
  { code: "1f449", words: ["next", "التالي"] },
  { code: "27a1", words: ["step", "خطوة"] },
  { code: "2b06", words: ["above"] },
  { code: "2b50", words: ["star", "best", "favorite", "نجم", "أفضل", "افضل"] },
  { code: "1f514", words: ["subscribe", "notification", "bell", "اشترك", "اشتراك", "تنبيه"] },
  { code: "1f4ac", words: ["chat", "message", "رسالة", "دردشة"] },
  { code: "1f4cc", words: ["remember", "note", "تذكر", "احفظ", "ملاحظة"] },
  { code: "1f4cd", words: ["location", "مكان", "موقع"] },
  { code: "1f4f8", words: ["photo", "picture", "camera", "صورة", "كاميرا"] },
  { code: "1f3ac", words: ["video", "film", "scene", "فيديو", "فيلم", "مشهد"] },
  { code: "1f3b5", words: ["music", "song", "موسيقى", "أغنية", "اغنية"] },
  { code: "1f91e", words: ["luck", "hope", "حظ", "أتمنى", "اتمنى"] },
  { code: "1f1f8-1f1e6", words: ["saudi", "السعودية", "سعودي"] },
  { code: "1f1f0-1f1fc", words: ["kuwait", "الكويت", "كويتي"] },
];

export const stickerUrl = (code: string) => `/emoji/${code}.svg`;

/** How long a new sticker stays, in seconds. */
export const STICKER_SECONDS = 3;
/** Size of a new sticker, as a part of the picture's shorter side. */
export const STICKER_SIZE = 0.22;
export const MIN_SIZE = 0.05;
export const MAX_SIZE = 0.9;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** A new sticker at the playhead. It goes in the upper right, where it is
 * seen but rarely covers a face; each one on screen at once steps down so
 * none hides another. */
export function newSticker(id: string, code: string, at: Time, end: Time, onScreen: Sticker[]): Sticker {
  const min = TICKS_PER_SECOND / 2;
  const start = Math.max(0, Math.min(at, end - min));
  const duration = Math.max(min, Math.min(STICKER_SECONDS * TICKS_PER_SECOND, end - start));
  const step = onScreen.filter((s) => start >= s.start && start < s.start + s.duration).length;
  return { id, emoji: code, x: 0.74, y: clamp(0.22 + step * 0.17, 0.1, 0.9), size: STICKER_SIZE, start, duration };
}

/** Moves a sticker by a part of the picture, keeping its middle on it. */
export function moved(s: Sticker, dx: number, dy: number): Sticker {
  return { ...s, x: round(clamp(s.x + dx, 0, 1)), y: round(clamp(s.y + dy, 0, 1)) };
}

export function resized(s: Sticker, size: number): Sticker {
  return { ...s, size: round(clamp(size, MIN_SIZE, MAX_SIZE)) };
}

const round = (v: number) => Math.round(v * 1000) / 1000;

export function stickersAt(stickers: Sticker[], t: Time): Sticker[] {
  return stickers.filter((s) => t >= s.start && t < s.start + s.duration);
}

/** Lower case, without Arabic marks, tatweel or the punctuation around a word. */
export function plain(word: string): string {
  return word
    .toLowerCase()
    .replace(/[ً-ْـ]/g, "")
    .replace(/[أإآ]/g, "ا")
    .replace(/[^\p{L}\p{N}']/gu, "");
}

const BY_WORD = (() => {
  const m = new Map<string, string>();
  for (const s of STICKERS) for (const w of s.words) if (!m.has(plain(w))) m.set(plain(w), s.code);
  return m;
})();

/** The words said within `around` seconds of timeline time `t`. */
export function wordsNear(tl: Timeline, t: Time, around = 4): string[] {
  const span = around * TICKS_PER_SECOND;
  const out: string[] = [];
  for (const track of tl.tracks) {
    for (const c of track.clips) {
      const words = tl.transcripts?.[c.asset]?.words;
      if (!words || c.start + c.duration < t - span || c.start > t + span) continue;
      const speed = c.speed ?? 1;
      const at = (src: Time) => c.start + (src - c.sourceIn) / speed;
      for (const w of words) {
        const x = at(w.start);
        if (x >= c.start && x < c.start + c.duration && Math.abs(x - t) <= span) out.push(w.text);
      }
    }
  }
  return out;
}

/** Stickers that match the words, in the order they were said, no repeats. */
export function suggest(words: string[], max = 5): string[] {
  const out: string[] = [];
  for (const w of words) {
    const code = BY_WORD.get(plain(w)) ?? BY_WORD.get(plain(w).replace(/^ال/, ""));
    if (code && !out.includes(code)) out.push(code);
    if (out.length >= max) break;
  }
  return out;
}
