// Make an ad: the shapes of crates/qassa-ads (serde camelCase) and the small
// pure helpers the wizard uses. Nothing here talks to the app.

export type AdLang = "ar" | "en";
/** Where a fact came from: the product page, a photo, or the person. */
export type FactSource = "page" | "photo" | "user";
export interface Fact { text: string; source: FactSource; confirmed: boolean }
export interface Price { amount: number; currency: string; source?: FactSource }
export interface Rating { value: number; count: number | null }
export interface ProductCard {
  name: Fact | null; brand: Fact | null; price: Price | null; description: Fact | null;
  benefits: Fact[]; images: string[]; rating: Rating | null; language: AdLang; url: string | null;
  /** The shop's currency from its page, for a price typed without one ("" when unknown). */
  currencyHint?: string;
}
export type Owner = "mine" | "brand";
export type Placement = "tikTok" | "reels" | "feed" | "shorts";
export const PLACEMENTS: Placement[] = ["tikTok", "reels", "feed", "shorts"];
export type Dialect = "gulf" | "msa" | "english";
export type Who = "me" | "friend" | "handsOnly";
export interface AdBrief {
  audience: string | null; problem: string | null; difference: string | null; offer: string | null;
  usedIt: boolean | null; owner: Owner; placements: Placement[]; dialect: Dialect; whoAppears: Who; answered: string[];
}
export interface AdQuestion { id: string; text: string; chips: string[]; allowOther: boolean }
export type BeatKind = "hook" | "problem" | "fix" | "proof" | "cta";
export interface Beat { kind: BeatKind; spoken: string; onScreen: string }
export interface AdScript { seconds: number; beats: Beat[]; words: number }
export interface AdHook { id: string; family: string; spoken: string; onScreen: string; firstShot: string }
export interface Shot { id: string; beat: BeatKind; what: string; tip: string }
export interface Angle { id: string; name: string; reason: string; format: string; scripts: AdScript[]; hooks: AdHook[]; shots: Shot[] }
export interface AdPlan { angles: Angle[]; scriptLanguage: AdLang; by: string }
export interface AdIssue {
  code: string; blocks: boolean; text: { en: string; ar: string }; beat: number | null; hookId?: string | null;
  /** Added by the wizard: the length checked and the kind of beat, when it is about one. */
  seconds?: number; beatKind?: BeatKind;
}
export interface CheckContext { caption: string | null; paidTag: boolean; lengthS: number; placements: Placement[] }
export type Shape = "tall9x16" | "feed4x5" | "square";
export interface AdVariant { fileName: string; hookId: string; seconds: number; shape: Shape; width: number; height: number }
export interface PhotoFacts { what: string; words: string }
export interface DraftBeat { label: string; seconds: number; clip: string | null }
export interface Draft { beats: DraftBeat[]; whole: string | null; hook: string }

export const emptyCard = (): ProductCard => ({
  name: null, brand: null, price: null, description: null, benefits: [], images: [], rating: null, language: "ar", url: null, currencyHint: "",
});

/** The brief before any answer, as `AdBrief::for_lang`. */
export const defaultBrief = (lang: AdLang): AdBrief => ({
  audience: null, problem: null, difference: null, offer: null, usedIt: null, owner: "mine",
  placements: ["tikTok", "reels"], dialect: lang === "en" ? "english" : "gulf", whoAppears: "me", answered: [],
});

/** Which fact on the card: a single field, or a benefit by its place. */
export type FactKey = "name" | "brand" | "description" | `benefit:${number}`;
export interface FactRow { key: FactKey; field: "name" | "brand" | "description" | "benefit"; fact: Fact }

export function factRows(card: ProductCard): FactRow[] {
  const rows: FactRow[] = [];
  for (const field of ["name", "brand", "description"] as const) {
    const f = card[field];
    if (f) rows.push({ key: field, field, fact: f });
  }
  card.benefits.forEach((fact, i) => rows.push({ key: `benefit:${i}`, field: "benefit", fact }));
  return rows;
}

function benefitIndex(key: FactKey): number | null {
  return key.startsWith("benefit:") ? Number(key.slice(8)) : null;
}

function mapFact(card: ProductCard, key: FactKey, f: (fact: Fact) => Fact | null): ProductCard {
  const i = benefitIndex(key);
  if (i === null) {
    const field = key as "name" | "brand" | "description";
    const fact = card[field];
    return fact ? { ...card, [field]: f(fact) } : card;
  }
  if (i < 0 || i >= card.benefits.length) return card;
  const next = f(card.benefits[i]);
  const benefits = card.benefits.slice();
  if (next) benefits[i] = next;
  else benefits.splice(i, 1);
  return { ...card, benefits };
}

/** The person rewrote a fact: it is theirs now, and confirmed. Empty removes it. */
export function editFact(card: ProductCard, key: FactKey, text: string): ProductCard {
  const t = text.trim();
  if (!t) return removeFact(card, key);
  return mapFact(card, key, (fact) => (fact.text === t ? { ...fact, confirmed: true } : { text: t, source: "user", confirmed: true }));
}

export const removeFact = (card: ProductCard, key: FactKey) => mapFact(card, key, () => null);
export const confirmFact = (card: ProductCard, key: FactKey) => mapFact(card, key, (f) => ({ ...f, confirmed: true }));

export function addBenefit(card: ProductCard, text: string): ProductCard {
  const t = text.trim();
  if (!t || card.benefits.some((b) => b.text === t)) return card;
  return { ...card, benefits: [...card.benefits, { text: t, source: "user", confirmed: true }] };
}

/** Facts not from the person that they have not confirmed yet. */
export const unconfirmed = (card: ProductCard) => factRows(card).filter((r) => r.fact.source !== "user" && !r.fact.confirmed).length;

/** Photo facts not confirmed yet: the ad leaves them out until they are (as `Fact::usable`). */
export const unusedPhotoFacts = (card: ProductCard) => factRows(card).filter((r) => r.fact.source === "photo" && !r.fact.confirmed).length;

/** What the photos showed, as photo facts: what it is (when the card has no
 * name or description yet) and the words printed on it. The ad uses them
 * only once the person confirms them. */
export function mergePhotoFacts(card: ProductCard, facts: PhotoFacts): ProductCard {
  const next = { ...card, benefits: card.benefits.slice() };
  const what = facts.what.trim();
  if (what && !next.name) next.name = { text: what, source: "photo", confirmed: false };
  else if (what && !next.description) next.description = { text: what, source: "photo", confirmed: false };
  const words = facts.words.trim();
  if (words && !next.benefits.some((b) => b.text === words)) next.benefits.push({ text: words, source: "photo", confirmed: false });
  return next;
}

/** The card with the photos merged into the one from the page or text. */
export function mergeCards(base: ProductCard, read: ProductCard): ProductCard {
  const benefits = base.benefits.slice();
  for (const b of read.benefits) if (!benefits.some((x) => x.text === b.text)) benefits.push(b);
  return {
    name: base.name ?? read.name, brand: base.brand ?? read.brand, price: base.price ?? read.price,
    description: base.description ?? read.description, benefits,
    images: [...base.images, ...read.images.filter((i) => !base.images.includes(i))],
    rating: base.rating ?? read.rating, language: read.name || read.description ? read.language : base.language, url: base.url ?? read.url,
    currencyHint: base.currencyHint || read.currencyHint || "",
  };
}

/** Nothing known about the product yet. */
export const cardEmpty = (c: ProductCard) => !c.name && !c.price && !c.description && c.benefits.length === 0;

/** The script as it will be filmed: the chosen hook opens it, and the
 * person's own rewrites (by beat number) replace what was spoken. */
export function finalScript(script: AdScript, hook: AdHook | null, edits: Record<number, string>): AdScript {
  const beats = script.beats.map((b, i) => {
    let beat = b;
    if (hook && i === script.beats.findIndex((x) => x.kind === "hook")) beat = { ...beat, spoken: hook.spoken, onScreen: hook.onScreen };
    if (edits[i] !== undefined) beat = { ...beat, spoken: edits[i] };
    return beat;
  });
  const words = beats.reduce((n, b) => n + countWords(b.spoken), 0);
  return { ...script, beats, words };
}

export function countWords(text: string): number {
  return text.split(/\s+/).filter(Boolean).length;
}

/** Seconds per beat: the script's length shared by spoken words, at least a second each. */
export function beatSeconds(script: AdScript): number[] {
  const n = script.beats.length;
  if (n === 0) return [];
  const words = script.beats.map((b) => Math.max(1, countWords(b.spoken)));
  const total = words.reduce((a, b) => a + b, 0);
  const spare = Math.max(0, script.seconds - n);
  return words.map((w) => Math.round((1 + (spare * w) / total) * 10) / 10);
}

/** The shapes the chosen platforms need, tall first. */
export function shapesFor(placements: Placement[]): Shape[] {
  const out: Shape[] = [];
  if (placements.some((p) => p !== "feed")) out.push("tall9x16");
  if (placements.includes("feed")) out.push("feed4x5");
  return out.length ? out : ["tall9x16"];
}

/** The shot tip for a beat, from the plan's shot list. */
export const shotFor = (angle: Angle, kind: BeatKind) => angle.shots.find((s) => s.beat === kind) ?? null;

/** Blocking issues first, then warnings; one beat's issues together. */
export function sortIssues(issues: AdIssue[]): AdIssue[] {
  return issues
    .map((issue, i) => ({ issue, i }))
    .sort((a, b) => Number(b.issue.blocks) - Number(a.issue.blocks) || (a.issue.beat ?? 99) - (b.issue.beat ?? 99) || a.i - b.i)
    .map((x) => x.issue);
}

const AR_DIGITS = "٠١٢٣٤٥٦٧٨٩";
/** Numbers the way the interface writes them: Arabic-Indic digits and the Arabic decimal mark "٫" in Arabic. */
export const num = (lang: AdLang, n: number | string) =>
  lang === "ar" ? String(n).replace(/(\d)\.(?=\d)/g, "$1٫").replace(/\d/g, (d) => AR_DIGITS[Number(d)]) : String(n);

/** "149", "24.99" or "12.500": no ".00" on whole amounts (as `Price::amount_text`). */
export function amountText(amount: number): string {
  if (Math.abs(amount - Math.round(amount)) < 0.005) return String(Math.round(amount));
  const cents = amount * 100;
  return Math.abs(cents - Math.round(cents)) < 1e-6 ? amount.toFixed(2) : amount.toFixed(3);
}

const AR_UNITS: Record<string, string> = { SAR: "ريال", AED: "درهم", KWD: "دينار", BHD: "دينار", QAR: "ريال", OMR: "ريال", USD: "دولار", EUR: "يورو", GBP: "جنيه" };
/** A price for the interface: "١٤٩ ريال" in Arabic, "SAR 149" in English. */
export function priceText(price: Price, lang: AdLang): string {
  const n = num(lang, amountText(price.amount));
  if (lang === "ar") return `${n} ${AR_UNITS[price.currency] ?? price.currency}`.trim();
  return `${price.currency} ${n}`.trim();
}

/** A download size for people: "2.9 GB" / "٢٫٩ غيغابايت". */
export function sizeText(lang: AdLang, bytes: number): string {
  const gb = bytes >= 1e9;
  const n = gb ? (bytes / 1e9).toFixed(1) : String(Math.round(bytes / 1e6));
  if (lang === "ar") return `${num(lang, n)} ${gb ? "غيغابايت" : "ميغابايت"}`;
  return `${n} ${gb ? "GB" : "MB"}`;
}

/** Clips filmed for one script, moved onto another (a new idea or length):
 * each clip goes to the first part of the same kind, in order. Clips with
 * no such part are dropped and counted. */
export function remapClips(oldKinds: BeatKind[], clips: (string | null)[], newKinds: BeatKind[]): { clips: (string | null)[]; dropped: number } {
  const taken = new Set<number>();
  const out = newKinds.map((kind) => {
    const i = oldKinds.findIndex((k, j) => k === kind && !taken.has(j) && clips[j]);
    if (i < 0) return null;
    taken.add(i);
    return clips[i] ?? null;
  });
  const dropped = clips.filter((c, j) => c && !taken.has(j)).length;
  return { clips: out, dropped };
}

/** One call of the Ad check: a script without its opening line, and the hooks that open it. */
export interface CheckRun { seconds: number; script: AdScript; hooks: AdHook[] }

/** What the Ad check reads before export: for every length that will be
 * made, the script once (its hook beat left empty unless the person
 * rewrote it) and every hook that will open it, so each hook is read once
 * as a hook and never twice. */
export function checkRuns(angle: Angle, lengths: number[], hooks: AdHook[], edits: Record<string, Record<number, string>>): CheckRun[] {
  const runs: CheckRun[] = [];
  for (const seconds of [...new Set(lengths)].sort((a, b) => a - b)) {
    const base = angle.scripts.find((s) => s.seconds === seconds);
    if (!base) continue;
    const mine = edits[`${angle.id}:${seconds}`] ?? {};
    const at = base.beats.findIndex((b) => b.kind === "hook");
    const script = finalScript(base, null, mine);
    const beats = script.beats.map((b, i) => (i === at ? { ...b, spoken: mine[i] ?? "", onScreen: "" } : b));
    runs.push({ seconds, script: { ...script, beats }, hooks });
  }
  return runs;
}

/** The issues of every run in one list: each the same problem only once,
 * with its length and beat kind attached, blocking ones first. */
export function mergeIssues(runs: CheckRun[], found: AdIssue[][]): AdIssue[] {
  const seen = new Set<string>();
  const out: AdIssue[] = [];
  runs.forEach((run, r) => {
    for (const issue of found[r] ?? []) {
      const beatKind = issue.beat !== null ? run.script.beats[issue.beat]?.kind : undefined;
      const key = [issue.code, issue.text.en, issue.hookId ?? "", beatKind ?? ""].join("|");
      if (seen.has(key)) continue;
      seen.add(key);
      out.push({ ...issue, seconds: run.seconds, beatKind });
    }
  });
  return sortIssues(out);
}

/** An error from the ad maker's backend: "ads:<code>" with an optional
 * "|<detail>"; null for anything else. */
export function adErrorCode(e: unknown): { code: string; detail: string } | null {
  const text = typeof e === "string" ? e : e instanceof Error ? e.message : "";
  const m = /^ads:([A-Za-z]+)(?:\|([\s\S]*))?$/.exec(text);
  return m ? { code: m[1], detail: m[2] ?? "" } : null;
}

/** The draft for the timeline, from the final script and what was filmed. */
export function makeDraft(script: AdScript, labels: Record<BeatKind, string>, clips: (string | null)[], whole: string | null, hook: AdHook | null): Draft {
  const secs = beatSeconds(script);
  return {
    beats: script.beats.map((b, i) => ({ label: labels[b.kind], seconds: secs[i], clip: whole ? null : clips[i] ?? null })),
    whole,
    hook: hook?.onScreen ?? script.beats[0]?.onScreen ?? "",
  };
}

/** The product's short name, for the project's name. */
export function productName(card: ProductCard): string {
  const name = card.name?.text.trim() ?? "";
  const cut = name.split(/ [|\-–—] | \(|، |, /)[0] ?? name;
  return cut.split(/\s+/).slice(0, 6).join(" ").trim();
}
