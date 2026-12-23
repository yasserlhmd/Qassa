// The look of a video made from words: which icon goes with each part, the
// colours (as crates/qassa-draft/src/paint.rs paints them), and what to look
// for when free photos go behind the words. Pure helpers only.
import type { AdScript } from "./adsMath";
import { iconDef } from "./iconMath";
import { textCards, type IdeaCard } from "./ideaMath";
import { ICON_SET } from "./iconSet";
import { plain } from "./stickerMath";
import type { Credit } from "./types";

/** The painted colours: the dark base, its two lights and the icon's colour. */
export const CARD_LOOKS = [
  { base: "#121230", one: "#703ad6", two: "#2268d6", accent: "#ffd166" },
  { base: "#052628", one: "#109676", two: "#1c62a0", accent: "#9df3c4" },
  { base: "#141c10", one: "#567422", two: "#126860", accent: "#f4f1a6" },
  { base: "#12131a", one: "#485076", two: "#70543a", accent: "#ffc46b" },
  { base: "#061a36", one: "#0e96ac", two: "#3a52d6", accent: "#8ef0ff" },
  { base: "#240c2c", one: "#962280", two: "#4636c8", accent: "#ffb3d6" },
];
export const cardCss = (look: number) => {
  const c = CARD_LOOKS[look % CARD_LOOKS.length];
  return `radial-gradient(circle at 15% 10%, ${c.one}, transparent 65%), radial-gradient(circle at 90% 90%, ${c.two}, transparent 70%), ${c.base}`;
};

/** The colours a subject starts with: always the same for the same words, not the same for every video. */
export function lookFor(topic: string): number {
  let n = 7;
  for (const c of topic.trim().toLowerCase()) n = (n * 31 + c.codePointAt(0)!) % 9973;
  return n % CARD_LOOKS.length;
}

/** Everyday words and the icon that shows them, best word first. */
const SHOWS: [string, string][] = [
  ["moon-stars", "sleep asleep sleeping night bedtime نوم النوم نم تنام ليل الليل"],
  ["bed", "bed bedroom rest سرير السرير استرح راحة الراحة استراحة"],
  ["device-mobile", "phone phones screen screens apps app scrolling جوال الجوال جوالك هاتف الهاتف الشاشة شاشة التطبيقات تطبيقات"],
  ["alarm", "alarm wake waking منبه منبّه استيقظ انهض"],
  ["clock", "time early late minute minutes hour وقت الوقت دقيقة لدقائق مبكرا ساعة"],
  ["calendar", "daily weekend weekends week schedule tomorrow days plan planning routine يوميا أسبوع الأسبوع خطط خطّط لغدك موعد الموعد روتين أيام"],
  ["temperature", "cool cold hot heat باردة بارد دافئ الحر سخن سخّن حرارة"],
  ["coffee", "coffee espresso beans grind brew cup قهوة القهوة البن كوب"],
  ["droplet", "water drink hydration pour thirsty ماء الماء اشرب"],
  ["salad", "vegetables meal meals eat eating food diet healthy lunch dinner خضار الخضار طعام الطعام طعامك وجبة الوجبة وجبات طبقك"],
  ["apple", "fruit apple snack فاكهة الفاكهة تفاح"],
  ["flame", "cook cooking kitchen recipe pan taste اطبخ الطبخ تطبخ الوصفة المقلاة تذوق"],
  ["book", "book books read reading study pages learn كتاب كتابا الكتب اقرأ القراءة الدراسة ذاكر المذاكرة صفحات تعلم تعلّم"],
  ["school", "exam exams test school student students اختبار اختبر الاختبار امتحان مدرسة الطلاب مادة"],
  ["pencil", "write list note notes اكتب قائمة"],
  ["bell", "notifications notification reminder إشعارات الإشعارات تذكير"],
  ["wallet", "money spend spending save saving savings budget paid price مال المال فلوس توفير التوفير ادخر ادّخر تصرفه راتبك ميزانية"],
  ["shopping-cart", "buy shop shopping store order شراء اشتر التسوق متجر الطلب"],
  ["credit-card", "subscription subscriptions card pay اشتراك الاشتراكات بطاقة ادفع"],
  ["barbell", "workout workouts gym exercise fitness weight weights training strength تمرين التمرين الرياضة رياضة الوزن النادي"],
  ["run", "run running walk walking move jog مشي المشي امش امشِ تمشي اركض حرك حرّك الحركة"],
  ["stretching", "stretch stretching warmup إطالة"],
  ["yoga", "calm breathe breathing relax meditation stress تنفس تنفّس اهدأ هدوء توتر التوتر استرخاء"],
  ["shoe", "shoes shoe حذاء"],
  ["shirt", "clothes wear outfit ملابس ملابسك البس"],
  ["sun", "sun light sunlight window curtains sunset outside ضوء الضوء شمس النافذة الستائر الغروب اخرج"],
  ["sunrise", "morning mornings breakfast صباح الصباح صباحك صباحا الفطور"],
  ["target", "focus goal goals task important priority تركيز التركيز هدف هدفك مهمة أهم المهم"],
  ["bulb", "idea think problem solve فكرة مشكلة"],
  ["brain", "brain mind memory focus عقل ذاكرة"],
  ["checklist", "steps step prepare checklist خطوات خطوة جهز جهّز"],
  ["camera", "film filming camera lens photo photos picture shots تصوير التصوير كاميرا العدسة عدسة صورة صور لقطات"],
  ["video", "video videos فيديو الفيديو مقاطع"],
  ["microphone", "microphone voice speak speaking talk aloud say صوت بصوت الميكروفون تكلم تكلّم الالقاء"],
  ["headphones", "listen listening podcast استمع اسمع"],
  ["music", "music song موسيقى أغنية"],
  ["message", "comment comments message messages reply answer question ask تعليق التعليقات رسالة سؤال السؤال"],
  ["users", "people audience customers customer everyone team followers ناس الناس الجمهور العملاء متابعين فريق"],
  ["friends", "friend friends someone family صديق صديقا أصدقاء عائلة"],
  ["heart", "love enjoy care حب تحبه تحب احب احبها احبه تستمتع استمتع"],
  ["mood-smile", "happy smile fun سعيد ابتسامة ابتسم"],
  ["home", "home house room corner بيت البيت منزل غرفة غرفتك زاوية"],
  ["package", "pack packing bag product box حقيبة حقيبتك منتج منتجك صندوق"],
  ["plane", "travel trip flight vacation سفر السفر رحلة طيران"],
  ["map", "map maps route خريطة الخرائط طريق"],
  ["plant", "plant plants soil leaves garden نبتة النبتة نباتات التربة زرع"],
  ["sparkles", "clean cleaning tidy dust wipe نظف نظّف امسح رتب رتّب تنظيف الغبار"],
  ["lock", "password passwords account privacy security code مرور المرور حساب خصوصية الرمز التحقق"],
  ["link", "link links رابط روابط"],
  ["refresh", "update change repeat حدث حدّث غيّر غير كرر"],
  ["trending-up", "grow growth sales sell business success نمو نجح المبيعات مشروع مشروعك تجارة"],
  ["trophy", "win winner best فوز الفوز"],
  ["briefcase", "job work interview company career عمل العمل وظيفة المقابلة مقابلة الشركة"],
  ["language", "language english arabic words لغة اللغة جملا"],
  ["car", "car drive driving سيارة السيارة القيادة"],
  ["paw", "cat cats dog dogs pet pets قطة القطط كلب حيوان"],
  ["baby-carriage", "baby kids children parents طفل أطفال الأطفال الأهالي"],
  ["moon", "ramadan fasting suhoor iftar رمضان الصيام السحور أفطر"],
  ["world", "world country عالم العالم بلد البلد"],
  ["alert-triangle", "mistake mistakes avoid warning خطأ تجنب تجنّب"],
];
/** What the ending asks for. */
const ASKS: [string, string][] = [
  ["bookmark", "save later احفظ احفظه"],
  ["message", "comment comments tell اكتب التعليقات رأيك"],
  ["share", "send share friend أرسل أرسله شارك"],
  ["user-plus", "follow more part تابع تابعني المزيد للمزيد"],
];

function index(list: [string, string][]): Map<string, string> {
  const m = new Map<string, string>();
  for (const [icon, words] of list) for (const w of words.split(" ")) if (!m.has(plain(w))) m.set(plain(w), icon);
  return m;
}
const BY_WORD = index(SHOWS);
const BY_ASK = index(ASKS);
/** An icon's first everyday word: what a photo site is asked for. */
const ENGLISH = new Map(SHOWS.map(([icon, words]) => [icon, words.split(" ")[0]]));
// Any other icon shows only for its own plain name ("umbrella", "مظلة").
for (const i of ICON_SET) {
  if (/^[a-z]{4,}$/.test(i.name) && !BY_WORD.has(i.name)) BY_WORD.set(i.name, i.name);
}

/** A word as written, and without a joined Arabic "و", "ل", "ب" or "لل". */
function forms(word: string): string[] {
  const w = plain(word);
  return [w, ...(w.startsWith("لل") ? [`ال${w.slice(2)}`] : []), ...(/^[ولب]/.test(w) && w.length > 3 ? [w.slice(1)] : [])];
}

/** The icon of the first word that has one, and that word. Icons in `used` are kept for when nothing else fits. */
export function iconFor(text: string, from: Map<string, string> = BY_WORD, used: readonly string[] = []): { icon: string; word: string } | null {
  let second: { icon: string; word: string } | null = null;
  for (const word of text.split(/[\s/-]+/)) {
    const icon = forms(word).map((f) => from.get(f)).find(Boolean);
    if (!icon || !iconDef(icon)) continue;
    if (!used.includes(icon)) return { icon, word: plain(word) };
    second ??= { icon, word: plain(word) };
  }
  return second;
}

/** The script's parts as scenes, each with the icon that shows what it says. */
export function sceneCards(script: AdScript, topic: string): IdeaCard[] {
  const used: string[] = [];
  const about = iconFor(topic)?.icon;
  return textCards(script).map((card) => {
    const text = card.spoken || card.onScreen;
    const found = card.kind === "cta" ? iconFor(text, BY_ASK) : card.kind === "hook" && about ? { icon: about } : iconFor(text, BY_WORD, used);
    const icon = found?.icon ?? (card.kind === "hook" ? "sparkles" : card.kind === "cta" ? "bell" : (about ?? "bulb"));
    used.push(icon);
    return { ...card, icon };
  });
}

/** What to search free photos for, best first: the thing the line is about
 * (in English, which the photo sites know best), then the video's subject. */
export function photoWords(card: IdeaCard, topic: string): string[] {
  const thing = (text: string) => {
    const hit = iconFor(text);
    if (!hit) return "";
    return /^[a-z']+$/.test(hit.word) ? hit.word : (ENGLISH.get(hit.icon) ?? hit.icon.replace(/-/g, " "));
  };
  const about = thing(topic);
  const line = card.kind === "fix" || card.kind === "problem" || card.kind === "proof" ? thing(card.spoken || card.onScreen) : "";
  return [...new Set([line, about].filter(Boolean))];
}

/** A photo for a scene: its file, and its credit when it was found online. */
export interface CardPicture { path: string; credit?: Credit | null }

/** The cards with their photos; the person's own photos are used in turn. */
export function withPictures(cards: IdeaCard[], own: string[], found: Record<number, CardPicture | null>): IdeaCard[] {
  return cards.map((c, i) => ({ ...c, picture: found[i] ?? (own.length ? { path: own[i % own.length] } : null) }));
}
