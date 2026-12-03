// Interface text in English and Arabic. Arabic switches the layout to
// right-to-left; the timeline itself always runs left to right.
import { createContext, useContext } from "react";

export type Lang = "en" | "ar";

const en = {
  appTagline: "Make videos people want to watch",
  myVideos: "My videos",
  newVideo: "New video",
  noVideosYet: "No videos yet. Start your first one!",
  whatMaking: "What are you making?",
  vertical: "Reels, TikTok, Shorts",
  verticalHint: "Tall 9:16, for phones",
  landscape: "YouTube",
  landscapeHint: "Wide 16:9",
  square: "Square post",
  squareHint: "1:1, for feeds",
  cancel: "Cancel",
  edited: "Edited",
  justNow: "just now",
  minutesAgo: "{n} min ago",
  hoursAgo: "{n} h ago",
  daysAgo: "{n} days ago",
  untitled: "My video",
  back: "My videos",
  saved: "All changes saved",
  saving: "Saving…",
  undo: "Undo",
  redo: "Redo",
  nothingToUndo: "Nothing to undo",
  nothingToRedo: "Nothing to redo",
  export: "Export",
  addClips: "Add clips",
  cut: "Cut",
  cutHint: "Cut the clip at the white line (S)",
  delete: "Delete",
  deleteHint: "Remove the selected clip and close the gap (Delete)",
  text: "Text",
  textHint: "Edit the video by editing what is said",
  textIntro: "Sard writes down what is said, so you can cut the video like a document. Everything stays on your computer.",
  writeWords: "Write down the words",
  captionsComeToo: "Captions come with it; you can hide them in Captions.",
  cleanUp: "Clean up in one click",
  removePauses: "Remove pauses",
  removeFillers: "Remove filler words",
  cleanupCount: "{n} found, {s} s shorter",
  noneFound: "None found",
  textHelp: "Click a word to go there. Select words and press Delete to cut them out.",
  textSelected: "{n} selected. Press Delete to cut.",
  cutWords: "Cut",
  pauseOf: "Pause, {s} s",
  captions: "Captions",
  captionsHint: "Words on the video, written for you",
  captionsIntro: "Sard listens to your video and writes down what is said. Everything stays on your computer.",
  spokenLanguage: "Spoken language",
  langArabic: "العربية",
  langEnglish: "English",
  langDetect: "Detect",
  firstDownload: "The first time, Sard downloads its listening model ({mb} MB). After that it works offline.",
  addCaptions: "Add captions",
  downloadingModel: "Getting the listening model… {pct}%",
  listening: "Listening… {pct}%",
  captionLook: "Look",
  lookPop: "Pop",
  lookBoxed: "Box",
  lookYellow: "Classic",
  captionPlace: "Where",
  placeTop: "Top",
  placeMiddle: "Middle",
  placeBottom: "Bottom",
  captionSize: "Size",
  sizeSmall: "S",
  sizeMedium: "M",
  sizeLarge: "L",
  showCaptions: "Show on video",
  fixWords: "Click a line to fix its words",
  removeCaptions: "Remove captions",
  noSpeech: "No speech was heard.",
  close: "Close",
  volume: "Volume",
  volumeHint: "How loud the selected clips play",
  mute: "Mute",
  soundOn: "Sound on",
  play: "Play (Space)",
  pause: "Pause (Space)",
  dropTitle: "Drop your videos, music or photos here",
  dropSub: "or click to choose them",
  dropOverlay: "Drop to add to your video",
  importing: "Adding…",
  exporting: "Exporting your video…",
  exportDone: "Your video is ready",
  showFile: "Saved to {path}",
  exportFailed: "Export failed: {error}",
  cutNeedsClip: "Move the white line over a clip to cut it.",
  missingOne: "Can't find {name}. Was it moved or deleted?",
  missingMany: "Can't find {n} media files. Were they moved or deleted?",
  tip1: "This is your video. Press Space or the play button to watch it.",
  tip2: "Click the timeline to move the white line. Press Cut to split a clip there.",
  tip3: "Click a clip, then Delete to remove it. Undo brings anything back.",
  tipNext: "Next",
  tipDone: "Got it",
  language: "العربية",
  rename: "Click to rename",
  // Undo labels from the engine, in plain words.
  "op:Split clip": "cut",
  "op:Trim clip": "trim",
  "op:Move clip": "move",
  "op:Ripple delete": "delete",
  "op:Delete": "delete",
  "op:Import": "add clips",
  "op:Cut out parts": "remove parts",
  "op:Change volume": "volume",
  "op:Add captions": "captions",
  "op:Edit captions": "caption edit",
  "op:Caption style": "caption style",
  "op:Remove captions": "remove captions",
  "op:Remove pauses": "remove pauses",
  "op:Remove filler words": "remove fillers",
  "op:Cut words": "cut words",
  "op:Edit": "edit",
};

export type Key = keyof typeof en;

const ar: Record<Key, string> = {
  appTagline: "اصنع فيديوهات يحب الناس مشاهدتها",
  myVideos: "فيديوهاتي",
  newVideo: "فيديو جديد",
  noVideosYet: "لا توجد فيديوهات بعد. ابدأ أول فيديو لك!",
  whatMaking: "ماذا تصنع؟",
  vertical: "ريلز، تيك توك، شورتس",
  verticalHint: "طولي ‎9:16‎ للجوال",
  landscape: "يوتيوب",
  landscapeHint: "عريض ‎16:9‎",
  square: "منشور مربع",
  squareHint: "‎1:1‎ للمنشورات",
  cancel: "إلغاء",
  edited: "آخر تعديل",
  justNow: "الآن",
  minutesAgo: "قبل {n} دقيقة",
  hoursAgo: "قبل {n} ساعة",
  daysAgo: "قبل {n} يوم",
  untitled: "فيديو جديد",
  back: "فيديوهاتي",
  saved: "تم حفظ كل التغييرات",
  saving: "جارٍ الحفظ…",
  undo: "تراجع",
  redo: "إعادة",
  nothingToUndo: "لا يوجد ما تتراجع عنه",
  nothingToRedo: "لا يوجد ما تعيده",
  export: "تصدير",
  addClips: "إضافة مقاطع",
  cut: "قص",
  cutHint: "قص المقطع عند الخط الأبيض (S)",
  delete: "حذف",
  deleteHint: "احذف المقطع المحدد وأغلق الفراغ (Delete)",
  text: "النص",
  textHint: "عدّل الفيديو بتعديل الكلام",
  textIntro: "يكتب سرد ما يُقال، فتقص الفيديو كأنه مستند. كل شيء يبقى على جهازك.",
  writeWords: "اكتب الكلام",
  captionsComeToo: "تأتي الترجمة معه، ويمكنك إخفاؤها من الترجمة.",
  cleanUp: "تنظيف بنقرة واحدة",
  removePauses: "إزالة السكتات",
  removeFillers: "إزالة كلمات التردد",
  cleanupCount: "{n}، أقصر بـ {s} ث",
  noneFound: "لا يوجد",
  textHelp: "انقر كلمة للانتقال إليها. حدّد كلمات واضغط Delete لقصّها.",
  textSelected: "تم تحديد {n}. اضغط Delete للقص.",
  cutWords: "قص",
  pauseOf: "سكتة، {s} ث",
  captions: "الترجمة",
  captionsHint: "كلمات على الفيديو تُكتب لك تلقائياً",
  captionsIntro: "يستمع سرد إلى الفيديو ويكتب ما يُقال. كل شيء يبقى على جهازك.",
  spokenLanguage: "لغة الكلام",
  langArabic: "العربية",
  langEnglish: "English",
  langDetect: "تلقائي",
  firstDownload: "في المرة الأولى يُنزّل سرد نموذج الاستماع ({mb} ميغابايت)، وبعدها يعمل دون إنترنت.",
  addCaptions: "أضف الترجمة",
  downloadingModel: "جارٍ تنزيل نموذج الاستماع… {pct}٪",
  listening: "جارٍ الاستماع… {pct}٪",
  captionLook: "الشكل",
  lookPop: "بارز",
  lookBoxed: "صندوق",
  lookYellow: "كلاسيكي",
  captionPlace: "المكان",
  placeTop: "أعلى",
  placeMiddle: "وسط",
  placeBottom: "أسفل",
  captionSize: "الحجم",
  sizeSmall: "ص",
  sizeMedium: "م",
  sizeLarge: "ك",
  showCaptions: "إظهار على الفيديو",
  fixWords: "اضغط على سطر لتصحيح كلماته",
  removeCaptions: "إزالة الترجمة",
  noSpeech: "لم يُسمع أي كلام.",
  close: "إغلاق",
  volume: "الصوت",
  volumeHint: "مستوى صوت المقاطع المحددة",
  mute: "كتم",
  soundOn: "تشغيل الصوت",
  play: "تشغيل (مسافة)",
  pause: "إيقاف (مسافة)",
  dropTitle: "اسحب الفيديوهات أو الموسيقى أو الصور إلى هنا",
  dropSub: "أو اضغط لاختيارها",
  dropOverlay: "أفلت لإضافتها إلى الفيديو",
  importing: "جارٍ الإضافة…",
  exporting: "جارٍ تصدير الفيديو…",
  exportDone: "الفيديو جاهز",
  showFile: "تم الحفظ في {path}",
  exportFailed: "فشل التصدير: {error}",
  cutNeedsClip: "حرّك الخط الأبيض فوق مقطع لقصه.",
  missingOne: "لم يتم العثور على {name}. هل نُقل أو حُذف؟",
  missingMany: "لم يتم العثور على {n} ملفات. هل نُقلت أو حُذفت؟",
  tip1: "هذا الفيديو الخاص بك. اضغط مسافة أو زر التشغيل لمشاهدته.",
  tip2: "اضغط على الخط الزمني لتحريك الخط الأبيض، ثم اضغط قص لتقسيم المقطع هناك.",
  tip3: "اضغط على مقطع ثم حذف لإزالته. زر التراجع يعيد أي شيء.",
  tipNext: "التالي",
  tipDone: "فهمت",
  language: "English",
  rename: "اضغط لتغيير الاسم",
  "op:Split clip": "القص",
  "op:Trim clip": "التقصير",
  "op:Move clip": "النقل",
  "op:Ripple delete": "الحذف",
  "op:Delete": "الحذف",
  "op:Import": "إضافة المقاطع",
  "op:Cut out parts": "إزالة الأجزاء",
  "op:Change volume": "تغيير الصوت",
  "op:Add captions": "الترجمة",
  "op:Edit captions": "تعديل الترجمة",
  "op:Caption style": "شكل الترجمة",
  "op:Remove captions": "إزالة الترجمة",
  "op:Remove pauses": "إزالة السكتات",
  "op:Remove filler words": "إزالة كلمات التردد",
  "op:Cut words": "قص الكلمات",
  "op:Edit": "التعديل",
};

const dictionaries: Record<Lang, Record<Key, string>> = { en, ar };

export function translate(lang: Lang, key: Key, vars: Record<string, string | number> = {}): string {
  let text = dictionaries[lang][key] ?? en[key];
  for (const [k, v] of Object.entries(vars)) text = text.replace(`{${k}}`, String(v));
  return text;
}

/** "Undo cut" from an engine label like "Split clip". */
export function undoText(lang: Lang, verb: "undo" | "redo", label: string | null): string {
  const base = translate(lang, verb);
  if (!label) return base;
  const key = `op:${label}` as Key;
  return key in en ? `${base} ${translate(lang, key)}` : base;
}

/** "5 min ago" style text for a past time in milliseconds. */
export function ago(lang: Lang, ms: number, now = Date.now()): string {
  const min = Math.floor((now - ms) / 60000);
  if (min < 1) return translate(lang, "justNow");
  if (min < 60) return translate(lang, "minutesAgo", { n: min });
  const h = Math.floor(min / 60);
  if (h < 24) return translate(lang, "hoursAgo", { n: h });
  return translate(lang, "daysAgo", { n: Math.floor(h / 24) });
}

export function initialLang(): Lang {
  try {
    const saved = localStorage.getItem("sard.lang");
    if (saved === "en" || saved === "ar") return saved;
  } catch {
    /* storage unavailable */
  }
  return navigator.language?.startsWith("ar") ? "ar" : "en";
}

export const LangContext = createContext<{ lang: Lang; setLang: (l: Lang) => void }>({
  lang: "en",
  setLang: () => {},
});

export function useT() {
  const { lang } = useContext(LangContext);
  return (key: Key, vars?: Record<string, string | number>) => translate(lang, key, vars);
}
