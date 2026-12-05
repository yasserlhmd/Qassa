import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { adsApi, api, type AdSeeProgress } from "../api";
import { useLang, useT, type Key } from "../i18n";
import type { Snapshot } from "../types";
import { fileName } from "../types";
import { Prompter } from "./Prompter";
import {
  PLACEMENTS,
  adErrorCode,
  addBenefit,
  beatSeconds,
  cardEmpty,
  checkRuns,
  confirmFact,
  defaultBrief,
  editFact,
  emptyCard,
  factRows,
  finalScript,
  makeDraft,
  mergeCards,
  mergeIssues,
  mergePhotoFacts,
  num,
  priceText,
  productName,
  remapClips,
  removeFact,
  shapesFor,
  shotFor,
  sizeText,
  unconfirmed,
  unusedPhotoFacts,
  type AdBrief,
  type AdHook,
  type AdIssue,
  type AdPlan,
  type AdQuestion,
  type AdVariant,
  type BeatKind,
  type FactKey,
  type FactSource,
  type Placement,
  type ProductCard,
} from "../adsMath";
// Try two hooks
import { saveTries } from "../hookMath";

const STEPS = ["product", "questions", "plan", "film", "finish"] as const;
type Step = (typeof STEPS)[number];
const STEP_KEYS: Record<Step, Key> = { product: "adStepProduct", questions: "adStepQuestions", plan: "adStepPlan", film: "adStepFilm", finish: "adStepFinish" };
const BEAT_KEYS: Record<BeatKind, Key> = { hook: "adBeatHook", problem: "adBeatProblem", fix: "adBeatFix", proof: "adBeatProof", cta: "adBeatCta" };
const SOURCE_KEYS: Record<FactSource, Key> = { page: "adFromPage", photo: "adFromPhoto", user: "adFromYou" };
const FIELD_KEYS: Record<string, Key> = { name: "adFactName", brand: "adFactBrand", description: "adFactAbout", benefit: "adFactBenefit" };
const PLACE_KEYS: Record<Placement, Key> = { tikTok: "adPlaceTikTok", reels: "adPlaceReels", feed: "adPlaceFeed", shorts: "adPlaceShorts" };
/** WebP and HEIC are turned into a temporary PNG on this computer before the model reads them. */
const PHOTO_EXTENSIONS = ["jpg", "jpeg", "png", "webp", "heic"];
/** Backend error codes ("ads:<code>|<detail>") and the words for them. */
const ERROR_KEYS: Record<string, Key> = {
  notHttp: "adErrNotHttp", notAddress: "adErrNotAddress", social: "adErrSocial", private: "adErrPrivate", status: "adErrStatus",
  timeout: "adErrTimeout", open: "adErrOpen", redirects: "adErrRedirects", cut: "adErrCut", noPhoto: "adErrNoPhoto", busy: "adErrBusy",
  see: "adErrSee", photoRead: "adErrPhotoRead", clipOpen: "adErrClipOpen", clipSound: "adErrClipSound",
};
const CLIP_EXTENSIONS = ["mp4", "mov", "m4v", "webm", "mkv", "avi", ...PHOTO_EXTENSIONS];

/** End-to-end tests answer the file picker themselves. */
async function pickFiles(name: string, extensions: string[], multiple: boolean): Promise<string[]> {
  const hook = (window as { __qassaPickFiles?: () => string[] }).__qassaPickFiles;
  if (hook) return hook();
  const picked = await open({ multiple, filters: [{ name, extensions }] });
  if (!picked) return [];
  return Array.isArray(picked) ? picked : [picked];
}

/** "Make an ad": product → questions → plan → film → finish, then a draft on the timeline. */
export function AdMaker(p: { onClose: () => void; onOpen: (snap: Snapshot) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const { lang } = useLang();
  const { onError: showError } = p;
  // Backend errors in the app's language; a Stop the person pressed is not an error.
  const onError = useCallback(
    (e: unknown) => {
      const err = adErrorCode(e);
      if (!err) return showError(e);
      if (err.code === "stopped") return;
      const key = ERROR_KEYS[err.code];
      if (!key) return showError(e);
      const [first, second] = err.detail.split("|");
      const name = fileName(first ?? "");
      showError(t(key, { code: num(lang, first ?? ""), detail: err.code === "clipOpen" ? second ?? "" : err.detail, name }));
    },
    [showError, t, lang],
  );
  const [step, setStep] = useState<Step>("product");
  const [card, setCard] = useState<ProductCard>(emptyCard);
  const [brief, setBrief] = useState<AdBrief>(() => defaultBrief(lang));
  const [busy, setBusy] = useState<string | null>(null);

  // Product
  const [link, setLink] = useState("");
  const [pasted, setPasted] = useState("");
  const [photos, setPhotos] = useState<string[]>([]);
  const [seeing, setSeeing] = useState<{ stage: "download" | "see"; progress: number } | null>(null);
  /** Photos waiting for the person to agree to the model download, and its size. */
  const [askDownload, setAskDownload] = useState<{ paths: string[]; bytes: number } | null>(null);
  /** The photo reading running now, by number, so Stop names it. */
  const seeJob = useRef(0);
  const [editingPrice, setEditingPrice] = useState<string | null>(null);
  const [newFact, setNewFact] = useState("");
  const [editing, setEditing] = useState<{ key: FactKey; text: string } | null>(null);

  // Questions
  const [questions, setQuestions] = useState<AdQuestion[] | null>(null);
  const [picked, setPicked] = useState<Record<string, string>>({});
  const [other, setOther] = useState<Record<string, string>>({});

  // Plan
  const [plan, setPlan] = useState<AdPlan | null>(null);
  const [angleAt, setAngleAt] = useState(0);
  const [length, setLength] = useState(15);
  const [chosenHook, setChosenHook] = useState<Record<string, string>>({});
  const [extraHooks, setExtraHooks] = useState<Record<string, AdHook[]>>({});
  const seed = useRef(1);
  const [edits, setEdits] = useState<Record<string, Record<number, string>>>({});

  // Film
  const [clips, setClips] = useState<(string | null)[]>([]);
  /** Which script the clips were filmed for (idea, length and its parts). */
  const filmedFor = useRef<{ key: string; kinds: BeatKind[] } | null>(null);
  const [clipsNote, setClipsNote] = useState<string | null>(null);
  const [whole, setWhole] = useState<string | null>(null);
  const [prompting, setPrompting] = useState<number | "whole" | null>(null);

  // Finish
  const [issues, setIssues] = useState<AdIssue[] | null>(null);
  const [paidTag, setPaidTag] = useState(false);
  const [captions, setCaptions] = useState<Partial<Record<Placement, string>>>({});
  const [copied, setCopied] = useState<Placement | null>(null);
  const [lengths, setLengths] = useState<number[]>([15]);
  const [variantHooks, setVariantHooks] = useState<string[]>([]);
  const [variants, setVariants] = useState<AdVariant[]>([]);

  const angle = plan?.angles[angleAt] ?? null;
  const allHooks = useMemo(() => (angle ? [...angle.hooks, ...(extraHooks[angle.id] ?? [])] : []), [angle, extraHooks]);
  const hook = allHooks.find((h) => h.id === chosenHook[angle?.id ?? ""]) ?? allHooks[0] ?? null;
  const baseScript = angle?.scripts.find((s) => s.seconds === length) ?? angle?.scripts[0] ?? null;
  const editKey = `${angle?.id}:${length}`;
  const script = useMemo(() => (baseScript ? finalScript(baseScript, hook, edits[editKey] ?? {}) : null), [baseScript, hook, edits, editKey]);
  const beatLabels = useMemo(
    () => Object.fromEntries(Object.entries(BEAT_KEYS).map(([k, key]) => [k, t(key)])) as Record<BeatKind, string>,
    [t],
  );

  const fail = useCallback(
    (e: unknown) => {
      setBusy(null);
      onError(e);
    },
    [onError],
  );

  // ---- Product ----

  async function readLink() {
    const url = link.trim();
    if (!url) return;
    setBusy("page");
    try {
      const html = await adsApi.fetchPage(url);
      const read = await adsApi.readPage(html, url);
      if (cardEmpty(read)) onError(t("adPageEmpty"));
      setCard((c) => mergeCards(c, read));
      setBusy(null);
    } catch (e) {
      fail(e);
    }
  }

  /** The person typed the price: theirs now. Empty takes it off the card. */
  async function savePrice(text: string) {
    setEditingPrice(null);
    if (!text.trim()) {
      setCard((c) => ({ ...c, price: null }));
      return;
    }
    try {
      const r = await adsApi.answer(card, brief, "price", text);
      setCard(r.card);
      setBrief(r.brief);
    } catch (e) {
      onError(e);
    }
  }

  async function readPasted() {
    if (!pasted.trim()) return;
    try {
      const read = await adsApi.readText(pasted);
      setCard((c) => mergeCards(c, read));
    } catch (e) {
      onError(e);
    }
  }

  async function addPhotos() {
    const paths = (await pickFiles(t("adPhotos"), PHOTO_EXTENSIONS, true)).slice(0, 5);
    if (paths.length === 0) return;
    setPhotos(paths);
    try {
      // The first time, the model downloads (1.6 to 3 GB): ask first.
      const model = await adsApi.visionModel();
      if (!model.ready) {
        setAskDownload({ paths, bytes: model.bytes });
        return;
      }
    } catch (e) {
      onError(e);
      return;
    }
    await readPhotos(paths, "see");
  }

  async function readPhotos(paths: string[], stage: "download" | "see") {
    setAskDownload(null);
    const job = Date.now();
    seeJob.current = job;
    setSeeing({ stage, progress: 0 });
    try {
      const facts = await adsApi.readPhotos(paths, lang === "ar", job);
      // Only what the photos show goes on the card, never the files themselves.
      if (seeJob.current === job) setCard((c) => mergePhotoFacts(c, facts));
    } catch (e) {
      onError(e);
    } finally {
      if (seeJob.current === job) {
        seeJob.current = 0;
        setSeeing(null);
      }
    }
  }

  function stopPhotos() {
    if (seeJob.current) adsApi.stopPhotos(seeJob.current).catch(onError);
  }

  useEffect(() => {
    const un = listen<AdSeeProgress>("ads-see-progress", (e) => setSeeing((s) => (s ? { stage: e.payload.stage, progress: e.payload.progress } : s)));
    return () => {
      un.then((f) => f());
      // Closing the wizard stops a reading or download still running.
      if (seeJob.current) adsApi.stopPhotos(seeJob.current).catch(() => {});
    };
  }, []);

  // ---- Questions ----

  async function toQuestions() {
    try {
      setQuestions(await adsApi.questions(card, brief, lang));
      setStep("questions");
    } catch (e) {
      onError(e);
    }
  }

  // Answers go one after another, each on the card and brief the last one
  // left, so quick taps never answer from an old copy.
  const latest = useRef({ card, brief });
  const pending = useRef(0);
  const answers = useRef<Promise<void>>(Promise.resolve());
  useEffect(() => {
    if (pending.current === 0) latest.current = { card, brief };
  }, [card, brief]);

  function answer(id: string, value: string): Promise<void> {
    if (!value.trim()) return answers.current;
    pending.current += 1;
    answers.current = answers.current.then(async () => {
      try {
        const r = await adsApi.answer(latest.current.card, latest.current.brief, id, value);
        latest.current = { card: r.card, brief: r.brief };
        setCard(r.card);
        setBrief(r.brief);
        setPicked((m) => ({ ...m, [id]: value }));
      } catch (e) {
        onError(e);
      } finally {
        pending.current -= 1;
      }
    });
    return answers.current;
  }

  // ---- Plan ----

  async function toPlan() {
    setBusy("plan");
    try {
      // Taps still on their way count.
      await answers.current;
      const made = await adsApi.plan(latest.current.card, latest.current.brief, lang);
      setPlan(made);
      setAngleAt(0);
      setChosenHook({});
      setExtraHooks({});
      setEdits({});
      setStep("plan");
      setBusy(null);
    } catch (e) {
      fail(e);
    }
  }

  async function anotherHook() {
    if (!angle) return;
    try {
      const more = await adsApi.moreHooks(card, brief, angle, lang, seed.current++);
      const fresh = more.find((h) => !allHooks.some((x) => x.id === h.id));
      if (!fresh) return;
      setExtraHooks((m) => ({ ...m, [angle.id]: [...(m[angle.id] ?? []), fresh] }));
      setChosenHook((m) => ({ ...m, [angle.id]: fresh.id }));
    } catch (e) {
      onError(e);
    }
  }

  function editBeat(i: number, text: string) {
    setEdits((m) => ({ ...m, [editKey]: { ...(m[editKey] ?? {}), [i]: text } }));
  }

  // ---- Film ----

  function toFilm() {
    if (!script) return;
    const key = `${angle?.id}:${length}`;
    const kinds = script.beats.map((b) => b.kind);
    const before = filmedFor.current;
    if (before && (before.key !== key || before.kinds.join() !== kinds.join())) {
      // Another idea or length: clips go to the parts of the same kind.
      const moved = remapClips(before.kinds, clips, kinds);
      setClips(moved.clips);
      const notes: string[] = [];
      if (moved.dropped > 0) notes.push(t("adClipsMoved", { n: num(lang, moved.dropped) }));
      if (whole) {
        setWhole(null);
        notes.push(t("adTakeCleared"));
      }
      setClipsNote(notes.length ? notes.join(" ") : null);
    } else {
      setClips((c) => kinds.map((_, i) => c[i] ?? null));
      if (!before) setClipsNote(null);
    }
    filmedFor.current = { key, kinds };
    setStep("film");
  }

  async function addClip(i: number) {
    const [path] = await pickFiles(t("adClips"), CLIP_EXTENSIONS, false);
    if (path) setClips((c) => c.map((x, j) => (j === i ? path : x)));
  }

  // Dropped files fill the parts still empty, in order.
  useEffect(() => {
    if (step !== "film") return;
    const un = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type !== "drop") return;
      const dropped = e.payload.paths.slice();
      setClips((c) => c.map((x) => x ?? dropped.shift() ?? null));
    });
    return () => {
      un.then((f) => f());
    };
  }, [step]);

  // ---- Finish ----

  const placements = brief.placements.length ? brief.placements : (["tikTok"] as Placement[]);
  const firstCaption = captions[placements.includes("tikTok") ? "tikTok" : placements[0]] ?? null;

  function toFinish() {
    setVariantHooks(hook ? [hook.id] : []);
    setLengths([length]);
    setIssues(null);
    setStep("finish");
  }

  useEffect(() => {
    if (step !== "finish") return;
    let live = true;
    Promise.all(placements.map(async (pl) => [pl, await adsApi.caption(card, brief, pl, lang)] as const))
      .then((all) => live && setCaptions(Object.fromEntries(all)))
      .catch(onError);
    return () => {
      live = false;
    };
    // Captions follow the card, the brief and the language only.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [step, card, brief, lang]);

  // The check reads every version that will be made (each chosen hook at
  // each chosen length) and the one going on the timeline.
  useEffect(() => {
    if (step !== "finish" || !script || !angle) return;
    let live = true;
    const ctx = { caption: firstCaption, paidTag: brief.owner === "brand" && paidTag, lengthS: 0, placements };
    const hooks = allHooks.filter((h) => h.id === hook?.id || variantHooks.includes(h.id));
    const runs = checkRuns(angle, [length, ...lengths], hooks, edits);
    Promise.all(runs.map((r) => adsApi.check(card, brief, r.script, r.hooks, ctx)))
      .then((found) => live && setIssues(mergeIssues(runs, found)))
      .catch(onError);
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [step, script, hook, paidTag, firstCaption, card, brief, angle, allHooks, variantHooks, lengths, edits, length]);

  useEffect(() => {
    if (step !== "finish" || !angle) return;
    const hooks = allHooks.filter((h) => variantHooks.includes(h.id));
    if (hooks.length === 0 || lengths.length === 0) {
      setVariants([]);
      return;
    }
    let live = true;
    adsApi
      .variants(productName(card) || "Ad", angle, hooks, lengths, shapesFor(placements))
      .then((v) => live && setVariants(v))
      .catch(onError);
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [step, angle, allHooks, variantHooks, lengths, card, brief.placements]);

  const blocking = issues?.filter((i) => i.blocks).length ?? 0;

  async function putOnTimeline() {
    if (!script) return;
    setBusy("draft");
    try {
      const draft = makeDraft(script, beatLabels, clips, whole, hook);
      // Every clip must open before a project is made for it.
      await adsApi.checkDraft(draft);
      await api.createProject("vertical", productName(card) || t("adDraftName"));
      const snap = await adsApi.draft(draft);
      // Try two hooks: the other hooks picked for versions wait in the export.
      const tryHooks = [hook, ...allHooks.filter((h) => variantHooks.includes(h.id) && h.id !== hook?.id)].map((h) => h?.onScreen ?? "");
      if (tryHooks.filter(Boolean).length >= 2) saveTries(snap.projectPath, tryHooks);
      setBusy(null);
      p.onOpen(snap);
    } catch (e) {
      fail(e);
    }
  }

  async function copy(pl: Placement) {
    const text = captions[pl];
    if (!text) return;
    try {
      await navigator.clipboard?.writeText(text);
      setCopied(pl);
    } catch {
      /* clipboard unavailable */
    }
  }

  // ---- Layout ----

  const at = STEPS.indexOf(step);
  const filmed = clips.filter(Boolean).length + (whole ? 1 : 0);

  return (
    <div className="ad-maker" role="dialog" aria-label={t("adTitle")} data-testid="ad-maker" data-step={step}>
      <header className="ad-top">
        <div className="modal-title">{t("adTitle")}</div>
        <ol className="ad-steps" aria-label={t("adSteps")}>
          {STEPS.map((s, i) => (
            <li key={s} className={i === at ? "on" : i < at ? "done" : ""} aria-current={i === at ? "step" : undefined}>
              <bdi className="ad-step-n">{num(lang, i + 1)}</bdi>
              <span>{t(STEP_KEYS[s])}</span>
            </li>
          ))}
        </ol>
        <button className="ghost" onClick={p.onClose} data-testid="ad-close">
          {t("close")}
        </button>
      </header>

      <main className="ad-main">
        {step === "product" && (
          <section className="ad-page">
            <h2 className="ad-h">{t("adProductTitle")}</h2>
            <p className="panel-note">{t("adProductIntro")}</p>
            <div className="ad-ways">
              <div className="ad-way">
                <div className="field-label strong">{t("adLink")}</div>
                <div className="ad-row">
                  <input
                    className="text-input"
                    dir="ltr"
                    type="url"
                    value={link}
                    onChange={(e) => setLink(e.target.value)}
                    onKeyDown={(e) => e.key === "Enter" && readLink()}
                    placeholder="https://"
                    aria-label={t("adLink")}
                    data-testid="ad-link"
                  />
                  <button className="soft" onClick={readLink} disabled={!link.trim() || busy === "page"} data-testid="ad-read-link">
                    {busy === "page" ? t("adReading") : t("adRead")}
                  </button>
                </div>
                <p className="panel-note">{t("adLinkNote")}</p>
              </div>
              <div className="ad-way">
                <div className="field-label strong">{t("adPhotos")}</div>
                <div className="ad-row">
                  <button className="soft" onClick={addPhotos} disabled={seeing !== null || askDownload !== null} data-testid="ad-photos">
                    {t("adAddPhotos")}
                  </button>
                  {seeing !== null && (
                    <>
                      <span className="progress grow" title={t(seeing.stage === "download" ? "adDownloadingModel" : "adReadingPhotos", { n: num(lang, Math.round(seeing.progress * 100)) })}>
                        <span className="progress-bar" style={{ width: `${Math.round(seeing.progress * 100)}%` }} />
                      </span>
                      <button className="ghost" onClick={stopPhotos} data-testid="ad-photos-stop">
                        {t("adStop")}
                      </button>
                    </>
                  )}
                </div>
                {seeing !== null && (
                  <p className="panel-note" data-testid="ad-photos-stage" data-stage={seeing.stage}>
                    {t(seeing.stage === "download" ? "adDownloadingModel" : "adReadingPhotos", { n: num(lang, Math.round(seeing.progress * 100)) })}
                  </p>
                )}
                {askDownload && (
                  <div className="ad-ask" data-testid="ad-download-ask">
                    <p className="panel-note">{t("adDownloadAsk", { size: sizeText(lang, askDownload.bytes) })}</p>
                    <div className="ad-row">
                      <button className="primary" onClick={() => readPhotos(askDownload.paths, "download")} data-testid="ad-download-yes">
                        {t("adDownloadYes")}
                      </button>
                      <button className="ghost" onClick={() => setAskDownload(null)}>
                        {t("adDownloadNo")}
                      </button>
                    </div>
                  </div>
                )}
                {photos.length > 0 && <p className="panel-note">{photos.map(fileName).join(" · ")}</p>}
                <p className="panel-note">{t("adPhotosNote")}</p>
              </div>
              <div className="ad-way">
                <div className="field-label strong">{t("adPaste")}</div>
                <textarea
                  className="text-input ad-paste"
                  dir="auto"
                  value={pasted}
                  onChange={(e) => setPasted(e.target.value)}
                  placeholder={t("adPasteHint")}
                  aria-label={t("adPaste")}
                  data-testid="ad-paste"
                />
                <button className="soft ad-self-start" onClick={readPasted} disabled={!pasted.trim()} data-testid="ad-read-text">
                  {t("adRead")}
                </button>
              </div>
            </div>

            <h2 className="ad-h">{t("adCardTitle")}</h2>
            <p className="panel-note">{t("adCardIntro")}</p>
            <div className="ad-card" data-testid="ad-card">
              {cardEmpty(card) && <p className="panel-note">{t("adCardEmpty")}</p>}
              {factRows(card).map((row) => (
                <div key={row.key} className="ad-fact" data-testid="ad-fact" data-source={row.fact.source} data-confirmed={row.fact.confirmed ? "yes" : "no"}>
                  <span className={`ad-badge src-${row.fact.source}`}>{t(SOURCE_KEYS[row.fact.source])}</span>
                  <span className="ad-fact-field">{t(FIELD_KEYS[row.field])}</span>
                  {editing?.key === row.key ? (
                    <input
                      className="text-input grow"
                      dir="auto"
                      autoFocus
                      value={editing.text}
                      onChange={(e) => setEditing({ key: row.key, text: e.target.value })}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          setCard((c) => editFact(c, row.key, editing.text));
                          setEditing(null);
                        } else if (e.key === "Escape") setEditing(null);
                      }}
                      onBlur={() => {
                        setCard((c) => editFact(c, row.key, editing.text));
                        setEditing(null);
                      }}
                    />
                  ) : (
                    <bdi className="ad-fact-text grow" dir="auto">
                      {row.fact.text}
                    </bdi>
                  )}
                  {row.fact.source !== "user" && !row.fact.confirmed && (
                    <button className="chip mini" onClick={() => setCard((c) => confirmFact(c, row.key))} data-testid="ad-fact-confirm" title={t("adConfirmHint")}>
                      {t("adConfirm")}
                    </button>
                  )}
                  <button className="ghost mini-btn" onClick={() => setEditing({ key: row.key, text: row.fact.text })}>
                    {t("adEdit")}
                  </button>
                  <button className="ghost mini-btn" onClick={() => setCard((c) => removeFact(c, row.key))} aria-label={t("adRemove")} title={t("adRemove")} data-testid="ad-fact-remove">
                    ✕
                  </button>
                </div>
              ))}
              {card.price && (
                <div className="ad-fact" data-testid="ad-price" data-source={card.price.source ?? "page"}>
                  <span className={`ad-badge src-${card.price.source ?? "page"}`}>{t(SOURCE_KEYS[card.price.source ?? "page"])}</span>
                  <span className="ad-fact-field">{t("adFactPrice")}</span>
                  {editingPrice !== null ? (
                    <input
                      className="text-input grow"
                      dir="auto"
                      autoFocus
                      value={editingPrice}
                      placeholder={t("adPriceHint")}
                      aria-label={t("adFactPrice")}
                      onChange={(e) => setEditingPrice(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") savePrice(editingPrice);
                        else if (e.key === "Escape") setEditingPrice(null);
                      }}
                      onBlur={() => savePrice(editingPrice)}
                      data-testid="ad-price-input"
                    />
                  ) : (
                    <bdi className="ad-fact-text grow" dir="auto">
                      {priceText(card.price, lang)}
                    </bdi>
                  )}
                  <button className="ghost mini-btn" onClick={() => card.price && setEditingPrice(`${card.price.amount} ${card.price.currency}`.trim())} data-testid="ad-price-edit">
                    {t("adEdit")}
                  </button>
                  <button className="ghost mini-btn" onClick={() => setCard((c) => ({ ...c, price: null }))} aria-label={t("adRemove")} title={t("adRemove")} data-testid="ad-price-remove">
                    ✕
                  </button>
                </div>
              )}
              <div className="ad-row">
                <input
                  className="text-input grow"
                  dir="auto"
                  value={newFact}
                  onChange={(e) => setNewFact(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      setCard((c) => addBenefit(c, newFact));
                      setNewFact("");
                    }
                  }}
                  placeholder={t("adAddFact")}
                  aria-label={t("adAddFact")}
                  data-testid="ad-new-fact"
                />
                <button
                  className="soft"
                  disabled={!newFact.trim()}
                  onClick={() => {
                    setCard((c) => addBenefit(c, newFact));
                    setNewFact("");
                  }}
                >
                  {t("adAdd")}
                </button>
              </div>
              {unconfirmed(card) > 0 && <p className="panel-note warn">{t("adUnconfirmed", { n: num(lang, unconfirmed(card)) })}</p>}
              {unusedPhotoFacts(card) > 0 && (
                <p className="panel-note warn" data-testid="ad-photo-unused">
                  {t("adPhotoUnused", { n: num(lang, unusedPhotoFacts(card)) })}
                </p>
              )}
            </div>
          </section>
        )}

        {step === "questions" && (
          <section className="ad-page">
            <h2 className="ad-h">{t("adAboutAd")}</h2>
            <div className="ad-q">
              <div className="field-label strong">{t("adWhose")}</div>
              <div className="chips">
                {(["mine", "brand"] as const).map((o) => (
                  <button key={o} className={`chip${brief.owner === o ? " on" : ""}`} aria-pressed={brief.owner === o} onClick={() => answer("owner", o)} data-testid={`ad-owner-${o}`}>
                    {t(o === "mine" ? "adOwnerMine" : "adOwnerBrand")}
                  </button>
                ))}
              </div>
              {brief.owner === "brand" && <p className="panel-note warn" data-testid="ad-paid-note">{t("adPaidNote")}</p>}
            </div>
            <div className="ad-q">
              <div className="field-label strong">{t("adWho")}</div>
              <div className="chips">
                {(["me", "friend", "handsOnly"] as const).map((w) => (
                  <button key={w} className={`chip${brief.whoAppears === w ? " on" : ""}`} aria-pressed={brief.whoAppears === w} onClick={() => answer("who", w)}>
                    {t(w === "me" ? "adWhoMe" : w === "friend" ? "adWhoFriend" : "adWhoHands")}
                  </button>
                ))}
              </div>
              <p className="panel-note">{t("adRealPeople")}</p>
            </div>
            <div className="ad-q">
              <div className="field-label strong">{t("adDialect")}</div>
              <div className="chips">
                {(["gulf", "msa", "english"] as const).map((d) => (
                  <button key={d} className={`chip${brief.dialect === d ? " on" : ""}`} aria-pressed={brief.dialect === d} onClick={() => answer("dialect", d)}>
                    {t(d === "gulf" ? "adDialectGulf" : d === "msa" ? "adDialectMsa" : "adDialectEnglish")}
                  </button>
                ))}
              </div>
            </div>
            <div className="ad-q">
              <div className="field-label strong">{t("adWhere")}</div>
              <div className="chips">
                {PLACEMENTS.map((pl) => {
                  const on = brief.placements.includes(pl);
                  const next = on ? brief.placements.filter((x) => x !== pl) : [...brief.placements, pl];
                  return (
                    <button key={pl} className={`chip${on ? " on" : ""}`} aria-pressed={on} disabled={on && next.length === 0} onClick={() => answer("placements", next.join(","))}>
                      {t(PLACE_KEYS[pl])}
                    </button>
                  );
                })}
              </div>
            </div>

            {questions && questions.length > 0 && <h2 className="ad-h">{t("adQuestionsTitle")}</h2>}
            {questions?.map((q) => (
              <div key={q.id} className="ad-q" data-testid="ad-question" data-question={q.id}>
                <div className="field-label strong">{q.text}</div>
                {q.chips.length > 0 && (
                  <div className="chips">
                    {q.chips.map((c) => (
                      <button key={c} className={`chip${picked[q.id] === c ? " on" : ""}`} aria-pressed={picked[q.id] === c} onClick={() => answer(q.id, c)} data-testid="ad-chip">
                        <bdi>{c}</bdi>
                      </button>
                    ))}
                  </div>
                )}
                {q.allowOther && (
                  <div className="ad-row">
                    <input
                      className="text-input grow"
                      dir="auto"
                      value={other[q.id] ?? ""}
                      onChange={(e) => setOther((m) => ({ ...m, [q.id]: e.target.value }))}
                      onKeyDown={(e) => e.key === "Enter" && answer(q.id, other[q.id] ?? "")}
                      placeholder={q.chips.length ? t("adOther") : t("adTypeAnswer")}
                      aria-label={q.text}
                      data-testid="ad-other"
                    />
                    <button className="soft" disabled={!(other[q.id] ?? "").trim()} onClick={() => answer(q.id, other[q.id] ?? "")} data-testid="ad-other-ok">
                      {t("adOk")}
                    </button>
                  </div>
                )}
                {q.id === "usedIt" && brief.usedIt === false && <p className="panel-note">{t("adNotUsedNote")}</p>}
              </div>
            ))}
          </section>
        )}

        {step === "plan" && plan && angle && script && (
          <section className="ad-page">
            <h2 className="ad-h">{t("adPickAngle")}</h2>
            <div className="ad-angles">
              {plan.angles.map((a, i) => (
                <button key={a.id} className={`ad-angle${i === angleAt ? " on" : ""}`} aria-pressed={i === angleAt} onClick={() => setAngleAt(i)} data-testid="ad-angle">
                  <span className="ad-angle-name">{a.name}</span>
                  <span className="panel-note">{a.reason}</span>
                </button>
              ))}
            </div>
            <div className="ad-row">
              <span className="field-label strong">{t("adLength")}</span>
              <div className="chips">
                {angle.scripts.map((s) => (
                  <button key={s.seconds} className={`chip${s.seconds === length ? " on" : ""}`} aria-pressed={s.seconds === length} onClick={() => setLength(s.seconds)} data-testid={`ad-length-${s.seconds}`}>
                    {t("adSeconds", { n: num(lang, s.seconds) })}
                  </button>
                ))}
              </div>
            </div>

            <h3 className="ad-h3">{t("adHooks")}</h3>
            <p className="panel-note">{t("adHooksIntro")}</p>
            <div className="ad-hooks" role="radiogroup" aria-label={t("adHooks")}>
              {allHooks.map((h) => (
                <button key={h.id} role="radio" aria-checked={h.id === hook?.id} className={`ad-hook${h.id === hook?.id ? " on" : ""}`} onClick={() => setChosenHook((m) => ({ ...m, [angle.id]: h.id }))} data-testid="ad-hook">
                  <bdi className="ad-hook-said" dir="auto">
                    {h.spoken}
                  </bdi>
                  <span className="panel-note">
                    {t("adOnScreen")}: <bdi dir="auto">{h.onScreen}</bdi>
                  </span>
                  <span className="panel-note">{h.firstShot}</span>
                </button>
              ))}
            </div>
            <button className="soft ad-self-start" onClick={anotherHook} data-testid="ad-another-hook">
              {t("adAnotherHook")}
            </button>

            <h3 className="ad-h3">{t("adScript")}</h3>
            <ol className="ad-beats">
              {script.beats.map((b, i) => (
                <li key={i} className="ad-beat" data-testid="ad-beat">
                  <span className="ad-beat-kind">{beatLabels[b.kind]}</span>
                  <textarea className="text-input ad-beat-said" dir="auto" rows={2} value={b.spoken} onChange={(e) => editBeat(i, e.target.value)} aria-label={beatLabels[b.kind]} />
                  <span className="panel-note">
                    {t("adOnScreen")}: <bdi dir="auto">{b.onScreen}</bdi>
                  </span>
                </li>
              ))}
            </ol>
            <p className="panel-note">{t("adScriptNote")}</p>

            <h3 className="ad-h3">{t("adShots")}</h3>
            <ul className="ad-shots">
              {angle.shots.map((s) => (
                <li key={s.id}>
                  <span className="ad-beat-kind">{beatLabels[s.beat]}</span> {s.what}
                  {s.tip && <span className="panel-note"> · {s.tip}</span>}
                </li>
              ))}
            </ul>
          </section>
        )}

        {step === "film" && script && angle && (
          <section className="ad-page">
            <h2 className="ad-h">{t("adFilmTitle")}</h2>
            <p className="panel-note">{t("adFilmIntro")}</p>
            <div className="ad-whole">
              <button className="soft" onClick={() => setPrompting("whole")} data-testid="ad-film-whole">
                {t("adFilmWhole")}
              </button>
              <button
                className="soft"
                onClick={async () => {
                  const [path] = await pickFiles(t("adClips"), CLIP_EXTENSIONS, false);
                  if (path) setWhole(path);
                }}
              >
                {t("adOneClip")}
              </button>
              {whole && (
                <span className="ad-clip" data-testid="ad-whole-clip">
                  <bdi>{fileName(whole)}</bdi>
                  <button className="ghost mini-btn" onClick={() => setWhole(null)} aria-label={t("adRemove")}>
                    ✕
                  </button>
                </span>
              )}
            </div>
            <ol className="ad-beats">
              {script.beats.map((b, i) => {
                const shot = shotFor(angle, b.kind);
                return (
                  <li key={i} className={`ad-beat${whole ? " muted" : ""}`} data-testid="ad-film-beat">
                    <span className="ad-beat-kind">
                      {beatLabels[b.kind]} · {t("adSeconds", { n: num(lang, beatSeconds(script)[i]) })}
                    </span>
                    <bdi className="ad-beat-text" dir="auto">
                      {b.spoken}
                    </bdi>
                    {shot && <span className="panel-note">{shot.what}{shot.tip ? ` · ${shot.tip}` : ""}</span>}
                    <div className="ad-row">
                      <button className="soft" onClick={() => setPrompting(i)} disabled={!!whole} data-testid="ad-film-read">
                        {t("adFilmRead")}
                      </button>
                      <button className="soft" onClick={() => addClip(i)} disabled={!!whole} data-testid="ad-add-clip">
                        {t("adAddClip")}
                      </button>
                      {clips[i] && (
                        <span className="ad-clip" data-testid="ad-clip">
                          <bdi>{fileName(clips[i] as string)}</bdi>
                          <button className="ghost mini-btn" onClick={() => setClips((c) => c.map((x, j) => (j === i ? null : x)))} aria-label={t("adRemove")}>
                            ✕
                          </button>
                        </span>
                      )}
                    </div>
                  </li>
                );
              })}
            </ol>
            {clipsNote && (
              <p className="panel-note warn" data-testid="ad-clips-moved">
                {clipsNote}
              </p>
            )}
            <p className="panel-note">{filmed === 0 ? t("adNoClipsNote") : t("adDropNote")}</p>
          </section>
        )}

        {step === "finish" && script && angle && (
          <section className="ad-page">
            <h2 className="ad-h">{t("adCheckTitle")}</h2>
            <div className="ad-issues" data-testid="ad-issues" data-blocking={blocking}>
              {issues === null && <p className="panel-note">{t("adChecking")}</p>}
              {issues?.length === 0 && <p className="panel-note ok" data-testid="ad-all-clear">{t("adAllClear")}</p>}
              {issues?.map((is, i) => (
                <div key={i} className={`ad-issue${is.blocks ? " blocks" : ""}`} data-testid="ad-issue" data-code={is.code} data-blocks={is.blocks ? "yes" : "no"}>
                  <span className={`ad-badge ${is.blocks ? "must" : "check"}`}>{t(is.blocks ? "adMustFix" : "adCheckIt")}</span>
                  <span className="grow">
                    {is.text[lang]}
                    {is.beatKind && <span className="panel-note"> · {beatLabels[is.beatKind]}</span>}
                    {is.hookId && is.beat === null && (
                      <span className="panel-note">
                        {" · "}
                        {t("adHookN", { n: num(lang, allHooks.findIndex((h) => h.id === is.hookId) + 1) })}
                      </span>
                    )}
                    {is.seconds !== undefined && (is.beatKind || is.code === "length") && new Set([length, ...lengths]).size > 1 && (
                      <span className="panel-note"> · {t("adSeconds", { n: num(lang, is.seconds) })}</span>
                    )}
                  </span>
                </div>
              ))}
              {brief.owner === "brand" && (
                <label className="ad-check-row">
                  <input type="checkbox" checked={paidTag} onChange={(e) => setPaidTag(e.target.checked)} data-testid="ad-paid-tag" />
                  <span>{t("adPaidTag")}</span>
                </label>
              )}
            </div>

            <h3 className="ad-h3">{t("adCaptions")}</h3>
            <div className="ad-captions">
              {placements.map((pl) => (
                <div key={pl} className="ad-caption" data-testid="ad-caption" data-platform={pl}>
                  <div className="ad-row">
                    <span className="field-label strong grow">{t(PLACE_KEYS[pl])}</span>
                    <button className="soft" onClick={() => copy(pl)} disabled={!captions[pl]} data-testid="ad-copy-caption">
                      {copied === pl ? t("adCopied") : t("adCopy")}
                    </button>
                  </div>
                  <p className="ad-caption-text" dir="auto">
                    {captions[pl] ?? "…"}
                  </p>
                </div>
              ))}
            </div>

            <h3 className="ad-h3">{t("adVariants")}</h3>
            <p className="panel-note">{t("adVariantsIntro")}</p>
            <div className="ad-row">
              <span className="field-label strong">{t("adLength")}</span>
              <div className="chips">
                {angle.scripts.map((s) => {
                  const on = lengths.includes(s.seconds);
                  return (
                    <button key={s.seconds} className={`chip${on ? " on" : ""}`} aria-pressed={on} onClick={() => setLengths((l) => (on ? l.filter((x) => x !== s.seconds) : [...l, s.seconds].sort((a, b) => a - b)))}>
                      {t("adSeconds", { n: num(lang, s.seconds) })}
                    </button>
                  );
                })}
              </div>
            </div>
            <div className="chips">
              {allHooks.map((h, i) => {
                const on = variantHooks.includes(h.id);
                return (
                  <button key={h.id} className={`chip${on ? " on" : ""}`} aria-pressed={on} title={h.spoken} onClick={() => setVariantHooks((v) => (on ? v.filter((x) => x !== h.id) : [...v, h.id]))} data-testid="ad-variant-hook">
                    {t("adHookN", { n: num(lang, i + 1) })}
                  </button>
                );
              })}
            </div>
            <ul className="ad-variants" data-testid="ad-variants">
              {variants.map((v) => (
                <li key={v.fileName}>
                  <bdi dir="ltr">{v.fileName}</bdi>
                  <span className="panel-note">
                    <bdi dir="ltr">
                      {v.width}×{v.height}
                    </bdi>
                  </span>
                </li>
              ))}
            </ul>
          </section>
        )}
      </main>

      <footer className="ad-bar">
        {at > 0 && (
          <button className="ghost" onClick={() => setStep(STEPS[at - 1])} data-testid="ad-back">
            {t("adBack")}
          </button>
        )}
        <span className="grow" />
        {step === "product" && (
          <button className="primary" onClick={toQuestions} data-testid="ad-next">
            {cardEmpty(card) ? t("adSkipToQuestions") : t("adNext")}
          </button>
        )}
        {step === "questions" && (
          <button className="primary" onClick={toPlan} disabled={busy === "plan"} data-testid="ad-next">
            {t("adMakePlan")}
          </button>
        )}
        {step === "plan" && (
          <button className="primary" onClick={toFilm} data-testid="ad-next">
            {t("adToFilm")}
          </button>
        )}
        {step === "film" && (
          <button className="primary" onClick={toFinish} data-testid="ad-next">
            {t("adToFinish")}
          </button>
        )}
        {step === "finish" && (
          <>
            {blocking > 0 && (
              <button className="soft" onClick={() => setStep("plan")} data-testid="ad-fix">
                {t("adFixInPlan")}
              </button>
            )}
            <button className="primary" onClick={putOnTimeline} disabled={blocking > 0 || issues === null || busy === "draft"} title={blocking > 0 ? t("adFixFirst") : undefined} data-testid="ad-draft">
              {t("adPutOnTimeline")}
            </button>
          </>
        )}
      </footer>

      {prompting !== null && script && (
        <Prompter
          title={prompting === "whole" ? t("adFilmWhole") : beatLabels[script.beats[prompting].kind]}
          script={prompting === "whole" ? script.beats.map((b) => b.spoken).join("\n\n") : script.beats[prompting].spoken}
          onClose={() => setPrompting(null)}
          onError={onError}
          onSaved={(path) => {
            if (prompting === "whole") setWhole(path);
            else setClips((c) => c.map((x, j) => (j === prompting ? path : x)));
          }}
        />
      )}
    </div>
  );
}
