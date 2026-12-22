// What a message in the chat is asking for, before any plan is made: an edit
// (the usual case), a new video from an idea, one of the makers, opening a
// video, or just talk. Plain word rules in English and Arabic, so it works
// at once with no model and no key. When unsure inside a video it says
// "edit", and the planner (chat_plan) reads the words.
import type { VideoFormat } from "./api";

export type Maker = "ad" | "noFilming" | "prompter" | "episode" | "blank";
export type Intent =
  | { kind: "edit" }
  | { kind: "idea"; topic: string }
  | { kind: "maker"; maker: Maker }
  | { kind: "scene" }
  | { kind: "open"; path: string }
  | { kind: "debug" }
  | { kind: "say"; what: "hello" | "thanks" | "help" }
  | { kind: "do"; what: "undo" | "redo" | "play" | "pause" | "yes" | "no" };

/** Lower case, one spelling per Arabic letter, no marks, no end punctuation. */
export function plain(text: string): string {
  return text
    .toLowerCase()
    .replace(/[\u064b-\u0652\u0640]/g, "")
    .replace(/[أإآ]/g, "ا")
    .replace(/ة/g, "ه")
    .replace(/ى/g, "ي")
    .replace(/[’‘]/g, "'")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/[\s.!?؟،,…]+$/u, "");
}

const whole = (words: string) => new RegExp(`^(?:${words})$`, "u");
const HELLO = whole("hi|hello|hey|hey qassa|hi qassa|good (?:morning|evening)|salam|هلا|هاي|مرحبا|مرحبا قصه|اهلا|السلام عليكم|سلام|صباح الخير|مساء الخير");
const THANKS = whole("thanks|thank you|thx|ty|great|nice|perfect|love it|awesome|cool|thanks a lot|شكرا|شكرا لك|مشكور|مشكوره|ممتاز|رائع|حلو|جميل|يعطيك العافيه|تسلم");
const HELP = /^(?:help|help me|what can you do.*|what do you do|how does this work|how do i (?:start|use this).*|مساعده|ساعدني|وش تقدر تسوي.*|ايش تقدر تسوي.*|ماذا تستطيع.*|ماذا يمكنك.*|كيف (?:ابدا|استخدمه|يعمل|يشتغل).*)$/u;
const DO: [RegExp, "undo" | "redo" | "play" | "pause" | "yes" | "no"][] = [
  [whole("undo|undo that|undo it|go back|take it back|تراجع|تراجع عنه|رجعه|رجعها"), "undo"],
  [whole("redo|redo that|اعاده|اعده"), "redo"],
  [whole("play|play it|show me|شغل|شغله|شغل الفيديو|ورني"), "play"],
  [whole("pause|stop playing|وقف|اوقفه"), "pause"],
  [whole("yes|yes please|yep|yeah|ok|okay|sure|do it|go|go ahead|go for it|looks good|نعم|اي|ايه|ايوه|اوكي|تمام|موافق|نفذ|نفذها|سوها|يلا|ابدا"), "yes"],
  [whole("no|no thanks|nope|cancel|never mind|nevermind|لا|لا شكرا|الغ|الغاء|خلاص"), "no"],
];
const WHY = /^(?:why |what'?s wrong|something(?:'s| is) wrong|ليش |لماذا |وش المشكله|ايش المشكله|ما المشكله|فيه مشكله)/u;

const PROMPTER = /teleprompter|read (?:my|a|the) script|film myself|record myself|ملقن|اقرا (?:النص|السكربت)|اصور نفسي/u;
const EPISODE = /\b(?:new|next|another) episode\b|حلقه (?:جديده|ثانيه)|الحلقه (?:التاليه|الجايه|القادمه)/u;
const AD = /\b(?:ad|ads|advert|advertisement|commercial)\b|(?:^| )(?:ال)?اعلان(?:ي)?(?: |$)/u;
const NO_FILMING = /without filming|no filming|slide ?show|whiteboard|animated chart|بدون تصوير|بلا تصوير|من غير تصوير|سبوره|عرض صور/u;
const SCENE = /\b3d\b|cartoon (?:character|man|woman|girl|boy)|talking character|ثلاثي الابعاد|ثري دي|شخصيه (?:كرتون|متحركه|تتكلم)/u;
const VIDEO = "video|reel|short|tiktok|clip|script|story|film|فيديو|الفيديو|ريل|ريلز|مقطع|سكربت|قصه|فلم|فيلم";
const ABOUT_EN = new RegExp(`(?:^|\\b)(?:${VIDEO})s?(?: script)? (?:about|on|explaining|showing|that explains|that shows|for) (.+)$`, "u");
const ABOUT_AR = new RegExp(`(?:^| )(?:${VIDEO})(?: [^ ]+){0,3}? (?:عن|حول|يشرح|تشرح|يوضح) (.+)$`, "u");
const IDEA_MARK = /^(?:idea|my idea|فكره|فكرتي|الفكره)\s*[:،-]?\s+(.+)$/u;
const NEW = /\b(?:make|create|write|generate|build|produce|start|new|do)\b|(?:^| )(?:سو|سوي|سوي لي|اعمل|اصنع|انشئ|اكتب|ابي|ابغي|اريد|ابغا|جديد)(?: |$)/u;

/** Words that only make sense about footage. */
const EDIT =
  /\b(?:remove|cut|trim|delete|crop|captions?|subtitles?|music|vertical|landscape|square|clean|noise|speed|faster|slower|slow|colou?rs?|look|warm|vivid|transitions?|fades?|zooms?|title|hook|background|blur|green screen|stabili[sz]e|shaky|shorts|thumbnail|cover|export|translate|voice|pauses?|fillers?|takes|ready to post|progress bar|sound effects?|confetti|snow|echo|freeze|marker|edit|clips?|footage)\b|احذف|شيل|قص|اقطع|ترجم|موسيق|طولي|عمودي|نظف|سرع|ابطا|لون|الوان|انتقال|تلاشي|تقريب|قرب|زوم|عنوان|خلفيه|كروما|ثبت|غلاف|صدر|سكتات|تردد|جهزه|مؤثرات|عدل|مونتاج|مقاطعي/u;

export const looksLikeEdit = (text: string): boolean => EDIT.test(plain(text));

/** The subject of "make a video about …", in the person's own letters. */
function topicFrom(text: string, normal: string): string | null {
  const m = ABOUT_EN.exec(normal) ?? ABOUT_AR.exec(normal) ?? IDEA_MARK.exec(normal);
  if (!m) return null;
  // The normal form can be shorter (marks dropped): count words from the end instead.
  const words = m[1].split(" ").length;
  return text.trim().split(/\s+/).slice(-words).join(" ").replace(/[.!?؟]+$/u, "");
}

export interface Known {
  /** Videos that can be opened by name. */
  videos?: readonly { path: string; name: string }[];
  /** True when clips came with the message, or a video is open. */
  footage: boolean;
}

const OPEN = /^(?:open|continue|resume|go to|go back to|back to|افتح|كمل|اكمل|ارجع (?:الي|ل))\s*(?:the |my )?(.*)$/u;
const LAST = /^(?:(?:last|latest|recent)(?: video| one)?|(?:video|one)|(?:اخر|احدث) (?:فيديو|واحد)|الفيديو(?: الاخير)?)$/u;

function openedBy(normal: string, videos: Known["videos"]): string | null {
  const m = OPEN.exec(normal);
  if (!m || !videos?.length) return null;
  const want = m[1].trim();
  if (!want || LAST.test(want)) return videos[0].path;
  const named = videos.map((v) => ({ path: v.path, name: plain(v.name) }));
  return (named.find((v) => v.name === want) ?? named.find((v) => v.name.includes(want) || want.includes(v.name)))?.path ?? null;
}

export function readIntent(text: string, known: Known): Intent {
  const n = plain(text);
  if (HELLO.test(n)) return { kind: "say", what: "hello" };
  if (THANKS.test(n)) return { kind: "say", what: "thanks" };
  if (HELP.test(n)) return { kind: "say", what: "help" };
  for (const [re, what] of DO) if (re.test(n)) return { kind: "do", what };
  if (!known.footage) {
    const path = openedBy(n, known.videos);
    if (path) return { kind: "open", path };
  }
  if (WHY.test(n)) return { kind: "debug" };
  const topic = topicFrom(text, n);
  if (known.footage) {
    // Inside a video nearly everything is an edit; only "make a NEW video about …" is not.
    return topic && /\bnew\b|جديد/u.test(n) && NEW.test(n) ? { kind: "idea", topic } : { kind: "edit" };
  }
  if (PROMPTER.test(n)) return { kind: "maker", maker: "prompter" };
  if (EPISODE.test(n)) return { kind: "maker", maker: "episode" };
  if (SCENE.test(n)) return { kind: "scene" };
  if (AD.test(n)) return { kind: "maker", maker: "ad" };
  if (NO_FILMING.test(n)) return { kind: "maker", maker: "noFilming" };
  if (topic) return { kind: "idea", topic };
  if (EDIT.test(n)) return { kind: "edit" };
  if (/^(?:new|blank|empty)(?: video| project)?$|^فيديو جديد$/u.test(n)) return { kind: "maker", maker: "blank" };
  // With no footage, a subject on its own ("5 tips for better sleep") is an idea.
  return n.split(" ").length >= 2 ? { kind: "idea", topic: text.trim().replace(/[.!?؟]+$/u, "") } : { kind: "say", what: "help" };
}

/** The shape the words ask for, or null when they do not say. */
export function shapeFrom(text: string): VideoFormat | null {
  const n = plain(text);
  if (/\b(?:vertical|reels?|tiktok|shorts?|9:16|stor(?:y|ies)|snapchat)\b|طولي|عمودي|ريل|تيك ?توك|سناب|ستوري/u.test(n)) return "vertical";
  if (/\b(?:youtube|landscape|wide|widescreen|16:9|horizontal)\b|يوتيوب|عريض|افقي/u.test(n)) return "landscape";
  if (/\b(?:square|1:1)\b|مربع/u.test(n)) return "square";
  return null;
}

/** The shape that fits a clip. */
export function shapeOf(width: number, height: number): VideoFormat {
  if (!width || !height) return "vertical";
  const r = width / height;
  return r > 1.15 ? "landscape" : r < 0.87 ? "vertical" : "square";
}
