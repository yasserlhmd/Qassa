import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { pickFiles } from "../pick";
import { adsApi, api, drawApi, ideaApi, makeApi, pdfApi, sceneApi, stockApi, WAVE_PER_SECOND, type IdeaReadCard, type LineArt, type PdfDoc, type TtsVoice, type VideoFormat } from "../api";
import { useLang, useT, type Key } from "../i18n";
import type { Snapshot } from "../types";
import { fileName, TICKS_PER_SECOND } from "../types";
import { offered as deviceOffers } from "../platform";
import { voicesFor } from "../ideaMath";
import { adErrorCode, defaultBrief, finalScript, sortIssues, type AdBrief, type AdIssue, type AdLang, type AdScript, type BeatKind, type ProductCard } from "../adsMath";
import {
  adBeats, adLines, audiogram, beatCutOk, beatTitles, brollFit, brollPlace, cssFade, cyclePhotos, FRAMES, isQuote, KINDS, kinetic, listCards, looksFor, lyrics, NEW_VIDEO,
  parseList, parseQuote, peaksSeconds, photoStory, planSeconds, productAd, sceneErrorCode, sceneErrorKey, sceneName, scriptFrom, scriptLines, splitLines, textLang,
  HAVES, MORE_HAVES, boardPlan, chartPlan, withIcons, MAX_PDF_PAGES, pageRange, pagesKey, pageScripts, recordClock, recordingSeconds, screenBox, screenPlan, slidesPlan, stockQuery, withStock, type AdBeat, type Background, type Digits, type Frame, type Have, type PhotoInfo, type SceneKind, type SceneLook, type ScenePlace, type ScenePlan, type Voice,
} from "../sceneMath";
import { MoreOptions } from "./MoreOptions";
import { BoardIcon, BulbIcon, ChartIcon, FilmIcon, MegaphoneIcon, MusicIcon, PageIcon, ScreenIcon } from "./Icons";
import { BoardPreview, CHART_KEYS, ChartPreview, IconPicker } from "./Drawn";
import { CHART_KINDS, chartColours, chartProblem, MAX_ROWS, MAX_SOURCE, parseTable, rowsLeftOut, type ChartDigits, type ChartKind, type ChartSpec } from "../chartMath";
import { boardBox, boardLooks, boardSeconds, LONGEST_DRAWN, mostBoardWords, sayingSeconds } from "../whiteboardMath";
import { iconColour, sceneIcon, type IconMotion } from "../iconMath";
import { drawnPaths, drawScenes, forgetDrawn } from "../drawRun";
import { ScreenRecorder, type ScreenTake } from "./ScreenRecorder";
import { StockPicker, type StockPick } from "./StockPicker";
import { MadePicker } from "./MadePicker";
import { adGuard, partReady, pictureWords, withDepth, DEPTH_MOVES, type DepthMove, type MakeState, type Made } from "../makeMath";

const HAVE_KEYS: Record<Have, { name: Key; hint: Key }> = {
  idea: { name: "nfHaveIdea", hint: "nfHaveIdeaHint" },
  photos: { name: "nfHavePhotos", hint: "nfHavePhotosHint" },
  audio: { name: "nfHaveAudio", hint: "nfHaveAudioHint" },
  product: { name: "nfHaveProduct", hint: "nfHaveProductHint" },
  screen: { name: "nfHaveScreen", hint: "nfHaveScreenHint" },
  pdf: { name: "nfHavePdf", hint: "nfHavePdfHint" },
  numbers: { name: "nfHaveNumbers", hint: "nfHaveNumbersHint" },
  whiteboard: { name: "nfHaveWhiteboard", hint: "nfHaveWhiteboardHint" },
};
const HAVE_ICONS: Record<Have, typeof BulbIcon> = { idea: BulbIcon, photos: FilmIcon, audio: MusicIcon, product: MegaphoneIcon, screen: ScreenIcon, pdf: PageIcon, numbers: ChartIcon, whiteboard: BoardIcon };
const KIND_KEYS: Record<SceneKind, Key> = {
  kinetic: "nfKindKinetic", list: "nfKindList", photoStory: "nfKindPhotoStory", audiogram: "nfKindAudiogram", lyrics: "nfKindLyrics", product: "nfKindProduct", screen: "nfKindScreen", slides: "nfKindSlides",
  chart: "nfKindChart", whiteboard: "nfKindWhiteboard",
};
const BEAT_KEYS: Record<BeatKind, Key> = { hook: "adBeatHook", problem: "adBeatProblem", fix: "adBeatFix", proof: "adBeatProof", cta: "adBeatCta" };
const PHOTO_EXT = ["jpg", "jpeg", "png", "webp"];
const VIDEO_EXT = ["webm", "mp4", "mov", "mkv"];
const AUDIO_EXT = ["mp3", "wav", "m4a", "aac", "ogg", "opus", "flac", "mp4", "mov", "webm"];
/** Voice choices besides the computer voices. */
const OWN = "own";
const NONE = "none";

/** Where B-roll goes, from the editor. */
export interface Broll { playhead: number; stretch: [number, number] | null; frame: Frame; lang?: AdLang }

/** End-to-end tests answer the file picker themselves. */
async function pick(name: string, extensions: string[], many: boolean): Promise<string[]> {
  const hook = (window as { __qassaPickFiles?: () => string[] }).__qassaPickFiles;
  if (hook) return many ? hook() : hook().slice(0, 1);
  return pickFiles({ filters: [{ name, extensions }] }, many);
}

async function seconds(path: string): Promise<number> {
  return peaksSeconds((await api.mediaWaveform(path)).length, WAVE_PER_SECOND);
}

/** No filming: from what someone has (an idea or text, photos, audio, a
 * product) to scenes on the timeline, as a new video or, from the editor,
 * as B-roll on the video already there. Any kind can be an ad, written and
 * checked by the ad maker's rules. */
export function NoFilming(p: {
  onClose: () => void; onOpen: (snap: Snapshot) => void; onError: (e: unknown) => void; broll?: Broll; onIdea?: () => void;
  /** A talking character or 3D scene: given by a screen that can open the 3D panel (new video from Home, or as B-roll in the editor). */
  /** Open the 3D scene panel (a talking character or a 3D scene), in this frame shape. */
  onStage3d?: (format: VideoFormat) => void;
}) {
  const t = useT();
  const { lang } = useLang();
  const { onError: showError } = p;
  const onError = useCallback(
    (e: unknown) => {
      const code = sceneErrorCode(e) ?? (/^idea:(\w+)/.exec(String(e))?.[1] ?? null);
      if (code === "cancelled" || code === "stopped") return;
      if (/^stock:\w+$/.test(String(e))) {
        showError(t(String(e) as Key));
        return;
      }
      const key = (sceneErrorKey(code) as Key | null) ?? (adErrorCode(e) ? "nfErrAd" : null);
      showError(key ? t(key) : e);
    },
    [showError, t],
  );
  const broll = p.broll ?? null;
  const [step, setStep] = useState<"have" | "make">("have");
  const [have, setHave] = useState<Have>("idea");
  const [ad, setAd] = useState(false);
  const [kind, setKind] = useState<SceneKind>("kinetic");
  const [lookId, setLookId] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [reading, setReading] = useState<number | null>(null);

  // What they have
  const [text, setText] = useState("");
  const [photos, setPhotos] = useState<PhotoInfo[]>([]);
  const [audio, setAudio] = useState<Voice | null>(null);
  const [cover, setCover] = useState<string | null>(null);
  const [own, setOwn] = useState<Voice | null>(null);
  const [lines, setLines] = useState("");
  const [digits, setDigits] = useState<Digits>("none");
  const [music, setMusic] = useState(true);
  const [format, setFormat] = useState<VideoFormat>("vertical");
  const [over, setOver] = useState<"top" | "instead">("top");
  const [cutout, setCutout] = useState(false);
  const [matteReady, setMatteReady] = useState(false);
  const [brand, setBrand] = useState<string[]>([]);
  // My screen
  const [screen, setScreen] = useState<(ScreenTake & { seconds: number }) | null>(null);
  const [withVoice, setWithVoice] = useState(true);
  const [screenTitle, setScreenTitle] = useState("");
  // A PDF or slides
  const [pdf, setPdf] = useState<{ path: string; doc: PdfDoc; first: string | null } | null>(null);
  const [range, setRange] = useState("");
  const [notes, setNotes] = useState("");
  const [zoom, setZoom] = useState(true);
  const [pageSeconds, setPageSeconds] = useState(4);
  // Free stock (when turned on in Settings)
  const [stockOn, setStockOn] = useState(false);
  const [stockClips, setStockClips] = useState(false);
  const [stock, setStock] = useState<StockPick[]>([]);
  // Made with AI on this computer (when its parts are downloaded)
  const [makeState, setMakeState] = useState<MakeState | null>(null);
  const [depthOn, setDepthOn] = useState(false);
  const [depthMove, setDepthMove] = useState<DepthMove>("push");
  const [depthDone, setDepthDone] = useState<number | null>(null);
  // Numbers
  const [numbers, setNumbers] = useState("");
  const [fromCsv, setFromCsv] = useState(false);
  const [chartKind, setChartKind] = useState<ChartKind>("bars");
  const [source, setSource] = useState("");
  const [chartTitle, setChartTitle] = useState("");
  const [chartDigits, setChartDigits] = useState<ChartDigits>("western");
  const [chartSecs, setChartSecs] = useState<number | null>(null);
  // A drawing on a board
  const [board, setBoard] = useState<{ path: string; art: LineArt } | null>(null);
  const [detail, setDetail] = useState(0.5);
  const [pen, setPen] = useState(true);
  const [reveal, setReveal] = useState(false);
  const [boardSecs, setBoardSecs] = useState<number | null>(null);
  // A moving icon on the scenes
  const [icon, setIcon] = useState<string | null>(null);
  const [iconMotion, setIconMotion] = useState<IconMotion>("draw");

  // The ad
  const [product, setProduct] = useState("");
  const [usedIt, setUsedIt] = useState(false);
  const [adPlan, setAdPlan] = useState<{ card: ProductCard; brief: AdBrief; script: AdScript } | null>(null);
  const [edits, setEdits] = useState<Record<number, string>>({});
  const [issues, setIssues] = useState<AdIssue[] | null>(null);
  const [checkFailed, setCheckFailed] = useState(false);
  // Closed while making: nothing opens.
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
      // A drawing still being made stops (and leaves no file).
      try {
        drawApi.stop().catch(() => {});
      } catch {
        // Not in the app (tests): nothing is being drawn.
      }
    };
  }, []);
  // How far along the drawn scenes are, while they are made.
  const [drawing, setDrawing] = useState<number | null>(null);

  // Voices
  const [voices, setVoices] = useState<TtsVoice[]>([]);
  const [picked, setVoiceId] = useState<string | null>(null);
  const piper = deviceOffers("speak");

  const isAd = ad || have === "product";
  const frame = broll?.frame ?? FRAMES[format];
  const words = have === "idea" || have === "whiteboard" ? text : have === "numbers" ? `${chartTitle}\n${numbers}` : have === "product" || ad ? product : have === "pdf" ? notes || (pdf?.doc.texts.join(" ") ?? "") : have === "screen" ? screenTitle : lines;
  const scriptLang: AdLang = textLang(words || text || lines, broll?.lang ?? lang);
  const offered = useMemo(() => voicesFor(voices, scriptLang).slice(0, 3), [voices, scriptLang]);
  // A computer voice is picked first where one reads; one in another language gives way.
  const ownOffered = (kind === "kinetic" || kind === "whiteboard") && !broll;
  const voiceId = (picked === OWN && ownOffered) || picked === NONE || offered.some((v) => v.id === picked) ? (picked as string) : (offered[0]?.id ?? NONE);
  const looks = useMemo(() => looksFor(kind, brand), [kind, brand]);
  const look: SceneLook = looks.find((l) => l.id === lookId) ?? looks[0];

  useEffect(() => {
    if (piper) api.ttsVoices().then(setVoices, () => setVoices([]));
    api.getBrand().then((b) => b && setBrand([b.accent, ...(b.colours ?? [])]), () => {});
    api.matteState().then((m) => setMatteReady(m.ready), () => setMatteReady(false));
    stockApi.state().then(
      (st) => {
        setStockOn(st.on);
        setStockClips(st.pexels || st.pixabay);
      },
      () => setStockOn(false),
    );
    makeApi.state().then(setMakeState, () => setMakeState(null));
  }, [piper]);
  useEffect(() => {
    const un = listen<number>("idea-voice-read", (e) => setReading(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, []);

  function choose(h: Have) {
    if (h !== have) {
      // Another answer starts fresh: its own voice, words and ad.
      setVoiceId(null);
      setOwn(null);
      setLines("");
      setAdPlan(null);
      setEdits({});
      setIssues(null);
      setCheckFailed(false);
      setStock([]);
    }
    setHave(h);
    setKind(KINDS[h][0]);
    setLookId(null);
    setStep("make");
  }

  // ---- Inputs ----

  async function addPhotos() {
    const paths = await pick(t("nfPhotos"), PHOTO_EXT, true);
    if (!paths.length) return;
    try {
      const found = await sceneApi.faces(paths);
      const added = paths.flatMap((path, i) => (found[i] ? [{ path, width: found[i]!.width, height: found[i]!.height, face: found[i]!.face }] : []));
      if (added.length < paths.length) onError("scenes:photo");
      setPhotos((ps) => [...ps, ...added.filter((a) => !ps.some((x) => x.path === a.path))]);
    } catch (e) {
      onError(e);
    }
  }
  async function pickAudio(set: (v: Voice) => void) {
    const [path] = await pick(t("nfAudio"), AUDIO_EXT, false);
    if (!path) return;
    try {
      set({ path, seconds: await seconds(path) });
    } catch {
      onError("scenes:audio");
    }
  }
  async function pickCover() {
    const [path] = await pick(t("nfPhotos"), PHOTO_EXT, false);
    if (path) setCover(path);
  }
  async function takeRecording(take: ScreenTake) {
    try {
      // Length and size from the file itself (a recording may have no sound);
      // the recorder's own clock when the file does not say its length.
      const info = await sceneApi.video(take.path);
      const length = recordingSeconds(info.seconds, take.seconds);
      if (!length) throw new Error("no length");
      setScreen({ path: take.path, width: info.width || take.width, height: info.height || take.height, seconds: length });
    } catch {
      onError("scenes:video");
    }
  }
  async function pickRecording() {
    const [path] = await pick(t("nfKindScreen"), VIDEO_EXT, false);
    if (path) await takeRecording({ path, width: 0, height: 0 });
  }
  async function openPdf() {
    const [path] = await pick("PDF", ["pdf"], false);
    if (!path) return;
    setBusy("pdf");
    try {
      const doc = await pdfApi.read(path);
      const [first] = await pdfApi.pages(path, [1]).catch(() => [null]);
      setPdf({ path, doc, first: first ?? null });
      setRange("");
    } catch (e) {
      onError(e);
    } finally {
      setBusy(null);
    }
  }

  async function pickCsv() {
    const [path] = await pick(t("nfCsvName"), ["csv", "tsv", "txt"], false);
    if (!path) return;
    try {
      setNumbers(await drawApi.readTable(path));
      setFromCsv(true);
    } catch (e) {
      onError(e);
    }
  }
  async function pickBoard(path: string | null = board?.path ?? null, level = detail) {
    const picked = path ?? (await pick(t("nfPhotos"), PHOTO_EXT, false))[0];
    if (!picked) return;
    setBusy("board");
    try {
      const art = await drawApi.lines(picked, level);
      if (live.current) setBoard({ path: picked, art });
    } catch (e) {
      onError(e);
    } finally {
      if (live.current) setBusy(null);
    }
  }

  // ---- The ad: the ad maker's rules write it, then check it ----

  async function writeAd() {
    if (!product.trim()) return;
    setBusy("ad");
    try {
      const card = await adsApi.readText(product);
      card.images = photos.map((ph) => ph.path);
      const brief: AdBrief = { ...defaultBrief(scriptLang), usedIt, answered: ["usedIt"] };
      const plan = await adsApi.plan(card, brief, scriptLang);
      const angle = plan.angles[0];
      const base = angle?.scripts.find((s) => s.seconds === 15) ?? angle?.scripts[0];
      if (!angle || !base) throw new Error("ads:noPlan");
      setAdPlan({ card, brief, script: finalScript(base, angle.hooks[0] ?? null, {}) });
      setEdits({});
    } catch (e) {
      onError(e);
    } finally {
      setBusy(null);
    }
  }
  const adScript = useMemo(() => {
    if (!adPlan) return null;
    const beats = adPlan.script.beats.map((b, i) => (edits[i] !== undefined ? { ...b, spoken: edits[i], onScreen: edits[i] } : b));
    return { ...adPlan.script, beats };
  }, [adPlan, edits]);
  const beats: AdBeat[] = useMemo(() => (adScript ? adBeats(adScript, scriptLang, usedIt) : []), [adScript, scriptLang, usedIt]);
  // The check reads the ad as it will be made: its parts, or a person's own lines over audio.
  useEffect(() => {
    if (!isAd || !adPlan || !adScript) {
      setIssues(null);
      return;
    }
    let live = true;
    setIssues(null);
    setCheckFailed(false);
    const extra = kind === "lyrics" ? splitLines(lines) : [];
    const script = extra.length ? { ...adScript, beats: [...adScript.beats, ...scriptFrom(extra, adScript.seconds).beats] } : adScript;
    const brief = { ...adPlan.brief, usedIt };
    adsApi
      .check(adPlan.card, brief, script, [], { caption: null, paidTag: false, lengthS: 0, placements: brief.placements })
      .then(
        (found) => live && setIssues(sortIssues(found)),
        () => live && setCheckFailed(true),
      );
    return () => {
      live = false;
    };
  }, [isAd, adPlan, adScript, usedIt, kind, lines, onError]);
  const blocking = issues?.filter((i) => i.blocks).length ?? 0;

  // ---- What it will be made from ----

  const scriptText = isAd && kind !== "lyrics" && kind !== "audiogram" ? adLines(beats).join("\n") : text;
  const cardTexts = useMemo(() => {
    if (kind === "kinetic") return scriptLines(scriptText);
    if (kind === "list") {
      if (isAd) return beats.map((b) => b.onScreen);
      if (isQuote(text)) return [parseQuote(text).quote];
      const l = parseList(text);
      return [l.heading, ...l.items].filter(Boolean);
    }
    if (kind === "photoStory") return isAd ? beats.map((b) => b.onScreen) : splitLines(lines).slice(0, photos.length);
    if (kind === "product") return beats.map((b) => b.spoken || b.onScreen);
    return [];
  }, [kind, scriptText, text, lines, beats, isAd, photos.length]);

  const table = useMemo(() => parseTable(numbers, fromCsv), [numbers, fromCsv]);
  const chart: ChartSpec = useMemo(
    () => ({ kind: chartKind, table, title: chartTitle.trim() || table.title, source, digits: chartDigits, lang: scriptLang, colours: chartColours([look.colours.top, look.colours.bottom], brand) }),
    [chartKind, table, chartTitle, source, chartDigits, scriptLang, look, brand],
  );
  const problem = chartProblem(table, chartKind);
  const boardLook = boardLooks(brand).find((b) => b.id === look.id) ?? boardLooks(brand)[0];
  const boardShape = board ? board.art.width / Math.max(1, board.art.height) : 1;
  const boardLines = isAd ? adLines(beats) : scriptLines(text);

  // Too much to say over one drawing: said before any voice is made.
  const boardTooLong =
    kind === "whiteboard" && (voiceId === OWN ? !!own && own.seconds + 1 > LONGEST_DRAWN : voiceId !== NONE && sayingSeconds(boardLines, scriptLang) > LONGEST_DRAWN - 10);

  const ready = (() => {
    if (isAd && (!adPlan || issues === null || checkFailed || blocking > 0)) return false;
    if (kind === "kinetic" || kind === "list") return cardTexts.length > 0 && (voiceId !== OWN || !!own);
    if (kind === "photoStory") return photos.length > 0;
    if (kind === "audiogram") return !!audio;
    if (kind === "lyrics") return !!audio && splitLines(lines).length > 0;
    if (kind === "product") return photos.length > 0 && beats.length > 0;
    if (kind === "screen") return !!screen;
    if (kind === "slides") return !!pdf;
    // An ad says where its numbers are from.
    if (kind === "chart") return problem === null && (!isAd || source.trim().length > 0);
    if (kind === "whiteboard") return !!board && board.art.strokes.length > 0 && (voiceId !== OWN || !!own) && !boardTooLong;
    return false;
  })();

  const pages = pdf ? pageRange(range, pdf.doc.pages) : [];
  const pageWords = pdf ? pageScripts(pages.map((n) => pdf.doc.texts[n - 1] ?? ""), notes) : [];

  /** Reads the cards aloud with the computer voice picked (null: no reading). */
  async function readAloud(texts: string[]): Promise<(Voice | null)[] | null> {
    if (voiceId === NONE || voiceId === OWN || texts.length === 0) return null;
    setReading(0);
    const cards = texts.map((s) => ({ kind: "fix" as const, spoken: s, onScreen: s }));
    const read: (IdeaReadCard | null)[] = await ideaApi.readCards({ cards, voice: voiceId, speed: 1, background: 0, lang: scriptLang });
    const out: (Voice | null)[] = [];
    for (const r of read) out.push(r ? { path: r.path, seconds: await seconds(r.path), mark: r.mark } : null);
    setReading(null);
    return out;
  }

  // The pages drawn as pictures, made just before the plan.
  let slidePaths: string[] = [];
  function buildPlan(voicesRead: (Voice | null)[] | null, place: ScenePlace): ScenePlan {
    let plan = buildKind(voicesRead, place);
    // Pictures found online behind the words (idea kinds only).
    if ((kind === "kinetic" || kind === "list") && stock.length) plan = withStock(plan, stock, look);
    // A moving icon over the scenes, in the top corner.
    const back = kind === "whiteboard" ? boardLook.back : look.colours.top;
    return icon ? withIcons(plan, [sceneIcon(icon, iconMotion, iconColour(brand, back), planSeconds(plan), scriptLang === "ar")]) : plan;
  }
  function buildKind(voicesRead: (Voice | null)[] | null, place: ScenePlace): ScenePlan {
    const c = { lang: scriptLang, place };
    const voices = voicesRead ?? undefined;
    switch (kind) {
      case "kinetic":
        return kinetic({ ...c, lines: cardTexts, look, photo: photos[0]?.path ?? null, voices, own: voiceId === OWN ? own : null });
      case "list": {
        if (isAd) return listCards({ ...c, heading: cardTexts[0] ?? "", items: cardTexts.slice(1), look, voices });
        if (isQuote(text)) {
          const q = parseQuote(text);
          return listCards({ ...c, heading: "", items: [q.quote], look, voices, quoteBy: q.by });
        }
        const l = parseList(text);
        return listCards({ ...c, heading: l.heading, items: l.items, look, voices });
      }
      case "photoStory":
        return photoStory({ ...c, photos: cyclePhotos(photos, cardTexts.length), look, frame, lines: cardTexts, voices });
      case "audiogram": {
        const plan = audiogram({ ...c, audio: audio!, cover, look });
        return isAd ? { ...plan, titles: beatTitles(beats, audio!.seconds) } : plan;
      }
      case "lyrics": {
        const plan = lyrics({ ...c, audio: audio!, lines: splitLines(lines), cover, look, digits });
        return isAd ? { ...plan, titles: [...plan.titles, ...beatTitles(beats.filter((b) => b.kind === "cta"), audio!.seconds).map((x) => ({ ...x, start: Math.max(0, audio!.seconds - 3), seconds: 3 }))] } : plan;
      }
      case "screen": {
        const plan = screenPlan({ ...c, video: { path: screen!.path, seconds: screen!.seconds }, shape: screen!.width / Math.max(1, screen!.height), look, frame, title: screenTitle, muted: !!broll && over === "top" });
        return isAd ? { ...plan, titles: [...plan.titles, ...beatTitles(beats, screen!.seconds)] } : plan;
      }
      case "slides": {
        const plan = slidesPlan({ ...c, pages: slidePaths, look, zoom, voices, seconds: pageSeconds });
        return isAd ? { ...plan, titles: beatTitles(beats, planSeconds(plan)) } : plan;
      }
      case "chart": {
        const plan = chartPlan({ ...c, chart, look, seconds: chartSecs ?? undefined });
        return isAd ? { ...plan, titles: beatTitles(beats, planSeconds(plan)) } : plan;
      }
      case "whiteboard": {
        const strokes = board?.art.strokes ?? [];
        const plan = boardPlan({
          ...c, strokes, look: boardLook, box: boardBox(frame, boardShape), pen, photo: reveal ? (board?.path ?? null) : null,
          lines: boardLines, voices, own: voiceId === OWN ? own : null, seconds: boardSecs ?? boardSeconds(strokes, scriptLang),
        });
        return isAd ? { ...plan, titles: [...plan.titles, ...beatTitles(beats, planSeconds(plan))] } : plan;
      }
      case "product": {
        const plan = productAd({ ...c, photos: photos.map((ph) => ph.path), beats, look, voices });
        return cutout && matteReady ? { ...plan, scenes: plan.scenes.map((s) => (s.background.kind === "framed" ? { ...s, cutout: true, background: { ...s.background, top: s.background.bottom } } : s)) } : plan;
      }
    }
  }

  // Depth motion: each photo moved through in 3D on this computer (photo
  // stories and product ads, when that part is downloaded).
  const depthWanted = depthOn && (kind === "photoStory" || kind === "product") && partReady(makeState, "depth");
  async function moveInDepth(plan: ScenePlan): Promise<ScenePlan> {
    const long = new Map<string, number>();
    for (const s of plan.scenes) {
      const b = s.background;
      if (!s.clip && (b.kind === "photo" || b.kind === "blur" || b.kind === "framed")) long.set(b.path, Math.max(long.get(b.path) ?? 0, s.seconds));
    }
    const moved: Record<string, Made> = {};
    let i = 0;
    const un = listen<{ kind: string; stage: string; progress: number }>("make-progress", (e) => {
      if (e.payload.kind === "depth" && e.payload.stage === "make") setDepthDone((i + e.payload.progress) / Math.max(1, long.size));
    });
    try {
      for (const [path, seconds] of long) {
        if (!live.current) break;
        const ph = photos.find((x) => x.path === path);
        // A story fills the frame; a product shot keeps its own shape and
        // moves only gently (the real product, never bent). A little longer
        // than its scene, so it never runs out and starts again.
        const fit = Math.min(1, 1080 / Math.max(1, ph?.width ?? 1080, ph?.height ?? 1080));
        const [w, h] = kind === "product" && ph ? [Math.round((ph.width * fit) / 2) * 2, Math.round((ph.height * fit) / 2) * 2] : [frame.w, frame.h];
        moved[path] = await makeApi.depth(path, depthMove, Math.max(1, seconds) + 0.25, w, h, ph?.face ?? null, kind === "product");
        i += 1;
      }
    } finally {
      un.then((f) => f());
      setDepthDone(null);
    }
    return withDepth(plan, moved, frame);
  }

  async function make() {
    if (!ready) return;
    setBusy("make");
    try {
      // The slow part first: a Stop or a failure leaves no empty project behind.
      if (kind === "slides" && pdf) slidePaths = await pdfApi.pages(pdf.path, pages);
      if (!live.current) return;
      const toRead = kind === "slides" ? (pageWords.some(Boolean) ? pageWords : []) : kind === "screen" || kind === "chart" ? [] : kind === "whiteboard" ? boardLines : cardTexts;
      const voicesRead = kind === "photoStory" && !cardTexts.some(Boolean) ? null : await readAloud(toRead);
      if (!live.current) return;
      let plan = buildPlan(voicesRead, broll ? brollPlace(over, 0, null, 0) : NEW_VIDEO);
      if (depthWanted) {
        plan = await moveInDepth(plan);
        if (!live.current) return;
      }
      if (broll) {
        plan = brollFit(plan, brollPlace(over, broll.playhead / TICKS_PER_SECOND, broll.stretch, planSeconds(plan)), !!broll.stretch);
        // Charts and drawings are drawn now, at their final length.
        plan = await drawScenes(plan, frame, () => live.current, setDrawing);
        if (!live.current) return;
        const drawnB = drawnPaths(plan);
        const snap = await sceneApi.place(plan).catch(async (e) => {
          await forgetDrawn(drawnB);
          throw e;
        });
        // Closed meanwhile: the scenes come off again, and the editor shows that.
        if (!live.current) {
          p.onOpen(await api.undo());
          return;
        }
        if (plan.scenes.some((s) => s.cutout)) api.prepareBackground().catch(onError);
        setBusy(null);
        p.onOpen(snap);
        return;
      }
      plan = await drawScenes(plan, frame, () => live.current, setDrawing);
      setDrawing(null);
      if (!live.current) {
        await forgetDrawn(drawnPaths(plan));
        return;
      }
      const drawn = drawnPaths(plan);
      const name = sceneName(
        (kind === "chart" ? chart.title : "") || text || product || lines || screenTitle || (board ? fileName(board.path) : "") || (pdf ? fileName(pdf.path).replace(/\.pdf$/i, "") : "") || photos.map((ph) => fileName(ph.path)).join(", ") || (audio ? fileName(audio.path) : screen ? fileName(screen.path) : ""),
        t("nfDraftName"),
      );
      // The video is made with its scenes in it, so a failure leaves no empty one.
      let snap = await sceneApi.place(plan, { format, name }).catch(async (e) => {
        await forgetDrawn(drawn);
        throw e;
      });
      if (kind === "photoStory" && music && !voicesRead) {
        // Music made for the video, and the cuts moved onto its beat (not
        // when words sit on the photos: they would be left behind).
        snap = await api.addMusic("upbeat", 1).catch((e) => {
          onError(e);
          return snap;
        });
        if (beatCutOk(plan)) snap = (await api.cutToBeats().catch(() => ({ snap }))).snap;
      }
      if (!live.current) {
        // Closed meanwhile: the video stays in the library, unopened.
        await api.closeProject().catch(() => {});
        return;
      }
      if (plan.scenes.some((s) => s.cutout)) api.prepareBackground().catch(onError);
      setBusy(null);
      p.onOpen(snap);
    } catch (e) {
      if (!live.current) return;
      setReading(null);
      setDrawing(null);
      setBusy(null);
      onError(e);
    }
  }

  // ---- Layout ----

  const voiceChips = (allowOwn: boolean) => (
    <div className="ad-q">
      <div className="field-label strong">{t("nfVoice")}</div>
      <div className="chips" role="radiogroup" aria-label={t("nfVoice")}>
        {offered.map((v) => (
          <button key={v.id} role="radio" aria-checked={voiceId === v.id} className={`chip${voiceId === v.id ? " on" : ""}`} onClick={() => setVoiceId(v.id)} data-testid="nf-tts-voice">
            <bdi>{v.name}</bdi>
          </button>
        ))}
        {allowOwn && (
          <button role="radio" aria-checked={voiceId === OWN} className={`chip${voiceId === OWN ? " on" : ""}`} onClick={() => setVoiceId(OWN)} data-testid="nf-own-voice">
            {t("nfMyRecording")}
          </button>
        )}
        <button role="radio" aria-checked={voiceId === NONE} className={`chip${voiceId === NONE ? " on" : ""}`} onClick={() => setVoiceId(NONE)} data-testid="nf-no-voice">
          {t("nfNoVoice")}
        </button>
      </div>
      {voiceId === OWN && (
        <div className="ad-row">
          <button className="soft" onClick={() => pickAudio(setOwn)} data-testid="nf-pick-own">
            {t("nfPickRecording")}
          </button>
          {own && <bdi className="ad-clip">{fileName(own.path)}</bdi>}
        </div>
      )}
      {offered.some((v) => v.id === voiceId) && <p className="panel-note">{t("nfAiVoiceNote")}</p>}
    </div>
  );

  const photoList = (label: Key) => (
    <div className="ad-q">
      <div className="ad-row">
        <button className="soft" onClick={addPhotos} data-testid="nf-add-photos">
          {t(label)}
        </button>
        <span className="panel-note">{photos.length > 0 ? t("nfPhotoCount", { n: photos.length }) : t("nfPhotosNone")}</span>
      </div>
      {photos.length > 0 && (
        <div className="chips">
          {photos.map((ph) => (
            <span key={ph.path} className="ad-clip" data-testid="nf-photo">
              <bdi>{fileName(ph.path)}</bdi>
              <button className="ghost mini-btn" onClick={() => setPhotos((ps) => ps.filter((x) => x.path !== ph.path))} aria-label={t("adRemove")}>
                ✕
              </button>
            </span>
          ))}
        </div>
      )}
    </div>
  );

  const haveButton = (h: Have) => {
    const Icon = HAVE_ICONS[h];
    return (
      <button key={h} className="nf-have" onClick={() => choose(h)} data-testid={`nf-have-${h}`}>
        <span className="nf-have-icon"><Icon size={30} /></span>
        <span className="nf-have-name">{t(HAVE_KEYS[h].name)}</span>
        <span className="panel-note">{t(HAVE_KEYS[h].hint)}</span>
      </button>
    );
  };
  /** What a look's card shows instead of words: the chart or the drawing in that look. */
  const lookArt = (l: SceneLook): ReactNode => {
    if (kind === "chart" && problem === null) return <ChartPreview spec={{ ...chart, colours: chartColours([l.colours.top, l.colours.bottom], brand) }} frame={frame} />;
    if (kind === "whiteboard" && board) {
      const bl = boardLooks(brand).find((b) => b.id === l.id) ?? boardLooks(brand)[0];
      return <BoardPreview strokes={board.art.strokes} look={bl} frame={frame} box={boardBox(frame, boardShape)} rtl={scriptLang === "ar"} />;
    }
    return null;
  };
  const sample = cardTexts.find(Boolean) ?? (kind === "lyrics" ? splitLines(lines)[0] : "") ?? "";
  const previewPhoto = kind === "chart" || kind === "whiteboard" ? null : kind === "audiogram" || kind === "lyrics" ? cover : kind === "slides" ? (pdf?.first ?? null) : kind === "screen" ? null : (stock[0] && !stock[0].seconds ? stock[0].path : photos[0]?.path ?? null);

  return (
    <div className="ad-maker no-filming" role="dialog" aria-label={t("nfTitle")} data-testid="no-filming" data-step={step} data-broll={broll ? "yes" : "no"}>
      <header className="ad-top">
        <div className="modal-title">{broll ? t("nfBrollTitle") : t("nfTitle")}</div>
        <span className="grow" />
        <button
          className="ghost"
          onClick={() => {
            if (reading !== null) api.ttsCancel().catch(() => {});
            p.onClose();
          }}
          data-testid="nf-close"
        >
          {t("close")}
        </button>
      </header>

      <main className="ad-main">
        {step === "have" && (
          <section className="ad-page">
            <h2 className="ad-h">{t("nfWhatHave")}</h2>
            <p className="panel-note">{broll ? t("nfBrollIntro") : t("nfIntro")}</p>
            <div className="nf-haves">{HAVES.filter((h) => h !== "screen" || deviceOffers("nf-screen")).map(haveButton)}</div>
            {/* Less used answers wait here, so the page stays at six. */}
            <MoreOptions id="nf-more-ways" label="nfMoreWays" hint="nfMoreWaysHint">
              <div className="nf-haves">
                {MORE_HAVES.map(haveButton)}
                {p.onStage3d && (
                  <button className="nf-have" onClick={() => p.onStage3d?.(format)} data-testid="nf-have-stage3d">
                    <span className="nf-have-icon"><FilmIcon size={30} /></span>
                    <span className="nf-have-name">{t("nfHaveStage3d")}</span>
                    <span className="panel-note">{t("nfHaveStage3dHint")}</span>
                  </button>
                )}
              </div>
            </MoreOptions>
            <label className="check-row" data-testid="nf-ad-row">
              <input type="checkbox" checked={ad} onChange={(e) => setAd(e.target.checked)} data-testid="nf-ad" />
              <span>{t("nfIsAd")}</span>
            </label>
            {!broll && p.onIdea && (
              <p className="panel-note">
                {t("nfNeedIdea")}{" "}
                <button className="link" onClick={p.onIdea} data-testid="nf-from-idea">
                  {t("nfFromIdea")}
                </button>
              </p>
            )}
          </section>
        )}

        {step === "make" && (
          <section className="ad-page" data-kind={kind}>
            <h2 className="ad-h">{t(HAVE_KEYS[have].name)}</h2>
            {KINDS[have].length > 1 && (
              <div className="chips" role="radiogroup" aria-label={t("nfKind")}>
                {KINDS[have].map((k) => (
                  <button key={k} role="radio" aria-checked={kind === k} className={`chip${kind === k ? " on" : ""}`} onClick={() => { setKind(k); setLookId(null); }} data-testid={`nf-kind-${k}`}>
                    {t(KIND_KEYS[k])}
                  </button>
                ))}
              </div>
            )}

            {/* What they have */}
            {have === "idea" && !isAd && (
              <textarea className="text-input" dir="auto" rows={5} value={text} onChange={(e) => setText(e.target.value)} placeholder={t(kind === "list" ? "nfListHint" : "nfTextHint")} aria-label={t("nfText")} data-testid="nf-text" />
            )}
            {have === "photos" && photoList("nfAddPhotos")}
            {have === "product" && photoList("nfAddProductPhotos")}
            {have === "audio" && (
              <div className="ad-q">
                <div className="ad-row">
                  <button className="soft" onClick={() => pickAudio(setAudio)} data-testid="nf-pick-audio">
                    {t("nfPickAudio")}
                  </button>
                  {audio && <bdi className="ad-clip" data-testid="nf-audio">{fileName(audio.path)}</bdi>}
                </div>
                <div className="ad-row">
                  <button className="soft" onClick={pickCover} data-testid="nf-pick-cover">
                    {t("nfPickCover")}
                  </button>
                  {cover && <bdi className="ad-clip">{fileName(cover)}</bdi>}
                </div>
                <p className="panel-note">{t("nfOwnAudioNote")}</p>
              </div>
            )}
            {have === "screen" && (
              <div className="ad-q">
                {screen ? (
                  <div className="ad-row">
                    <bdi className="ad-clip" data-testid="nf-screen-take">
                      {t("nfScreenDone", { time: recordClock(screen.seconds) })}
                    </bdi>
                    <button className="ghost" onClick={() => setScreen(null)}>
                      {t("adRemove")}
                    </button>
                  </div>
                ) : (
                  <ScreenRecorder withVoice={withVoice} onDone={takeRecording} onError={onError} />
                )}
                <input className="text-input" dir="auto" value={screenTitle} onChange={(e) => setScreenTitle(e.target.value)} placeholder={t("nfScreenTitle")} aria-label={t("nfScreenTitle")} data-testid="nf-screen-title" />
              </div>
            )}
            {have === "pdf" && (
              <div className="ad-q">
                <div className="ad-row">
                  <button className="soft" onClick={openPdf} disabled={busy === "pdf"} data-testid="nf-open-pdf">
                    {t("nfOpenPdf")}
                  </button>
                  <span className="panel-note" data-testid="nf-pdf-pages">
                    {pdf ? <><bdi>{fileName(pdf.path)}</bdi> · {t(pagesKey(pages.length), { n: pages.length })}</> : t("nfPdfNone")}
                  </span>
                </div>
                {pdf && pageRange(range, pdf.doc.pages, Infinity).length > MAX_PDF_PAGES && (
                  <p className="panel-note" role="status" data-testid="nf-pdf-most">
                    {t("nfPdfMost", { n: MAX_PDF_PAGES })}
                  </p>
                )}
              </div>
            )}
            {have === "numbers" && (
              <div className="ad-q" data-testid="nf-numbers-part">
                <div className="chips" role="radiogroup" aria-label={t("nfChartKind")}>
                  {CHART_KINDS.map((k) => (
                    <button key={k} role="radio" aria-checked={chartKind === k} className={`chip${chartKind === k ? " on" : ""}`} onClick={() => setChartKind(k)} data-testid={`nf-chart-${k}`}>
                      {t(CHART_KEYS[k])}
                    </button>
                  ))}
                </div>
                <textarea className="text-input" dir="auto" rows={5} value={numbers} onChange={(e) => { setNumbers(e.target.value); setFromCsv(false); }} placeholder={t("nfNumbersHint")} aria-label={t("nfNumbers")} data-testid="nf-numbers" />
                <div className="ad-row">
                  <button className="soft" onClick={pickCsv} data-testid="nf-pick-csv">
                    {t("nfPickCsv")}
                  </button>
                  <span className="panel-note" data-testid="nf-chart-rows">
                    {table.rows.length > 0 ? t("nfChartRows", { n: table.rows.length }) : ""}
                  </span>
                </div>
                {numbers.trim() && problem && <p className="panel-note warn" role="status" data-testid="nf-chart-problem">{t(problem)}</p>}
                {table.unread.slice(0, 2).map((n) => <p key={n} className="panel-note warn">{t("nfChartUnread", { n })}</p>)}
                {rowsLeftOut(numbers, fromCsv) > 0 && <p className="panel-note warn">{t("nfChartLeftOut", { n: MAX_ROWS })}</p>}
                <div className="field-label strong">{t("nfSource")}</div>
                <input className="text-input" dir="auto" value={source} onChange={(e) => setSource(e.target.value)} maxLength={MAX_SOURCE} placeholder={t("nfSourceHint")} aria-label={t("nfSource")} data-testid="nf-source" />
                <p className={`panel-note${isAd && !source.trim() ? " warn" : ""}`} data-testid="nf-source-note">{isAd ? t("nfSourceAd") : t("nfSourceShown")}</p>
              </div>
            )}
            {have === "whiteboard" && (
              <div className="ad-q" data-testid="nf-board-part">
                <div className="ad-row">
                  <button className="soft" onClick={() => pickBoard(null)} disabled={busy === "board"} data-testid="nf-pick-board">
                    {t("nfPickPicture")}
                  </button>
                  <span className="panel-note" data-testid="nf-board-lines">
                    {board ? <><bdi>{fileName(board.path)}</bdi> · {board.art.strokes.length ? t("nfBoardLines", { n: board.art.strokes.length }) : t("nfBoardNoLines")}</> : t("nfBoardNone")}
                  </span>
                </div>
                {board && board.art.strokes.length > 0 && (
                  <span className="nf-board-live" style={{ aspectRatio: `${frame.w} / ${frame.h}` }}>
                    <BoardPreview strokes={board.art.strokes} look={boardLook} frame={frame} box={boardBox(frame, boardShape)} rtl={scriptLang === "ar"} moving testId="nf-board-preview" />
                  </span>
                )}
                {!isAd && (
                  <textarea className="text-input" dir="auto" rows={3} value={text} onChange={(e) => setText(e.target.value)} placeholder={t("nfBoardWordsHint")} aria-label={t("nfBoardWords")} data-testid="nf-board-words" />
                )}
                {boardTooLong && (
                  <p className="panel-note warn" data-testid="nf-board-too-long">
                    {t("nfBoardTooLong", { n: mostBoardWords(scriptLang) })}
                  </p>
                )}
              </div>
            )}
            {kind === "lyrics" && (
              <textarea className="text-input" dir="auto" rows={5} value={lines} onChange={(e) => setLines(e.target.value)} placeholder={t("nfLyricsHint")} aria-label={t("nfLyrics")} data-testid="nf-lyrics" />
            )}

            {/* The ad: written by the ad maker's rules, then checked */}
            {isAd && (
              <div className="ad-q" data-testid="nf-ad-part">
                <div className="field-label strong">{t("nfSelling")}</div>
                <textarea className="text-input" dir="auto" rows={3} value={product} onChange={(e) => setProduct(e.target.value)} placeholder={t("nfSellingHint")} aria-label={t("nfSelling")} data-testid="nf-product" />
                <div className="ad-row">
                  <button className="soft" onClick={writeAd} disabled={!product.trim() || busy === "ad"} data-testid="nf-write-ad">
                    {adPlan ? t("nfWriteAgain") : t("nfWriteAd")}
                  </button>
                </div>
                {adScript && (
                  <ol className="ad-beats">
                    {adScript.beats.map((b, i) => (
                      <li key={i} className="ad-beat" data-testid="nf-beat">
                        <span className="ad-beat-kind">{t(BEAT_KEYS[b.kind])}</span>
                        <textarea className="text-input ad-beat-said" dir="auto" rows={2} value={b.spoken} onChange={(e) => setEdits((m) => ({ ...m, [i]: e.target.value }))} aria-label={t(BEAT_KEYS[b.kind])} />
                      </li>
                    ))}
                  </ol>
                )}
                {adPlan && (
                  <div className="ad-issues" data-testid="nf-issues" data-blocking={blocking}>
                    {checkFailed ? (
                      <p className="panel-note warn" data-testid="nf-check-failed">
                        {t("nfCheckFailed")}
                      </p>
                    ) : (
                      issues === null && <p className="panel-note">{t("adChecking")}</p>
                    )}
                    {issues?.length === 0 && <p className="panel-note ok">{t("adAllClear")}</p>}
                    {issues?.map((is, i) => (
                      <div key={i} className={`ad-issue${is.blocks ? " blocks" : ""}`} data-code={is.code}>
                        <span className={`ad-badge ${is.blocks ? "must" : "check"}`}>{t(is.blocks ? "adMustFix" : "adCheckIt")}</span>
                        <span className="grow">{is.text[lang]}</span>
                      </div>
                    ))}
                  </div>
                )}
                <p className="panel-note">{t("nfAdRules")}</p>
              </div>
            )}

            {(kind === "kinetic" || kind === "list" || kind === "product" || kind === "slides" || (kind === "whiteboard" && boardLines.length > 0)) && voiceChips(ownOffered)}
            {kind === "slides" && voiceId !== NONE && <p className="panel-note">{t("nfPdfReadNote")}</p>}
            {stockOn && (kind === "kinetic" || kind === "list") && (
              <StockPicker words={stockQuery(isAd ? scriptText : text)} clips={stockClips} picked={stock} onPicked={setStock} onError={onError} />
            )}
            {partReady(makeState, "picture") && (kind === "kinetic" || kind === "list") && (
              <MadePicker
                words={isAd ? "" : (pictureWords(splitLines(text), 1)[0] ?? "")}
                ad={isAd ? adGuard(product, adPlan?.card.name?.text, adPlan?.card.brand?.text) : null}
                state={makeState} frame={frame} picked={stock} onPicked={setStock} onError={onError}
              />
            )}

            {/* Looks, made from what they gave */}
            <div className="ad-q">
              <div className="field-label strong">{t("nfLooks")}</div>
              <div className="nf-looks" role="radiogroup" aria-label={t("nfLooks")}>
                {looks.map((l, i) => (
                  <LookCard key={l.id} art={lookArt(l)} look={l} kind={kind} photo={previewPhoto} face={photos[0]?.face ?? null} text={kind === "screen" ? screenTitle : kind === "slides" ? "" : sample} frame={frame} on={l.id === look.id} n={i + 1} onPick={() => setLookId(l.id)} screenShape={screen ? screen.width / Math.max(1, screen.height) : 16 / 9} />
                ))}
              </div>
            </div>

            <MoreOptions id="no-filming" hint={kind === "screen" ? "nfMoreHintScreen" : kind === "slides" ? "nfMoreHintPdf" : kind === "chart" ? "nfMoreHintChart" : kind === "whiteboard" ? "nfMoreHintBoard" : "nfMoreHint"}>
              {!broll && (
                <div className="ad-q">
                  <div className="field-label">{t("nfShape")}</div>
                  <div className="chips">
                    {(["vertical", "landscape", "square"] as const).map((f) => (
                      <button key={f} className={`chip${format === f ? " on" : ""}`} aria-pressed={format === f} onClick={() => setFormat(f)} data-testid={`nf-format-${f}`}>
                        {t(f)}
                      </button>
                    ))}
                  </div>
                </div>
              )}
              {kind === "photoStory" && (
                <>
                  {!isAd && (
                    <textarea className="text-input" dir="auto" rows={3} value={lines} onChange={(e) => setLines(e.target.value)} placeholder={t("nfPhotoWordsHint")} aria-label={t("nfPhotoWords")} data-testid="nf-photo-words" />
                  )}
                  {voiceChips(false)}
                  {!broll && (
                    <label className="check-row">
                      <input type="checkbox" checked={music} onChange={(e) => setMusic(e.target.checked)} data-testid="nf-music" />
                      <span>{t("nfMusic")}</span>
                    </label>
                  )}
                </>
              )}
              {(kind === "kinetic") && have === "idea" && photos.length === 0 && (
                <button className="soft" onClick={addPhotos}>{t("nfAddBackPhoto")}</button>
              )}
              {kind === "screen" && (
                <>
                  <label className="check-row">
                    <input type="checkbox" checked={withVoice} onChange={(e) => setWithVoice(e.target.checked)} data-testid="nf-with-voice" />
                    <span>{t("nfWithVoice")}</span>
                  </label>
                  <button className="soft" onClick={pickRecording} data-testid="nf-pick-recording">
                    {t("nfUseRecording")}
                  </button>
                </>
              )}
              {kind === "slides" && (
                <>
                  <div className="ad-q">
                    <div className="field-label">{t("nfPdfRange")}</div>
                    <input className="text-input" dir="ltr" value={range} onChange={(e) => setRange(e.target.value)} placeholder={t("nfPdfRangeHint")} aria-label={t("nfPdfRange")} data-testid="nf-pdf-range" />
                  </div>
                  <textarea className="text-input" dir="auto" rows={4} value={notes} onChange={(e) => setNotes(e.target.value)} placeholder={t("nfPdfNotesHint")} aria-label={t("nfPdfNotes")} data-testid="nf-pdf-notes" />
                  <label className="check-row">
                    <input type="checkbox" checked={zoom} onChange={(e) => setZoom(e.target.checked)} data-testid="nf-pdf-zoom" />
                    <span>{t("nfPdfZoom")}</span>
                  </label>
                  {voiceId === NONE && (
                    <label className="check-row">
                      <span>{t("nfPdfSeconds")}</span>
                      <input type="number" min={1} max={30} className="text-input mini" value={pageSeconds} onChange={(e) => setPageSeconds(Math.min(30, Math.max(1, Number(e.target.value) || 4)))} data-testid="nf-pdf-seconds" />
                    </label>
                  )}
                </>
              )}
              {kind === "lyrics" && (
                <div className="ad-q">
                  <div className="field-label">{t("nfVerseNumbers")}</div>
                  <div className="chips">
                    {(["none", "arabic", "western"] as const).map((d) => (
                      <button key={d} className={`chip${digits === d ? " on" : ""}`} aria-pressed={digits === d} onClick={() => setDigits(d)} data-testid={`nf-digits-${d}`}>
                        {t(d === "none" ? "nfDigitsNone" : d === "arabic" ? "nfDigitsArabic" : "nfDigitsWestern")}
                      </button>
                    ))}
                  </div>
                </div>
              )}
              {kind === "chart" && (
                <>
                  <input className="text-input" dir="auto" value={chartTitle} onChange={(e) => setChartTitle(e.target.value)} placeholder={table.title || t("nfChartTitle")} aria-label={t("nfChartTitle")} data-testid="nf-chart-title" />
                  <div className="ad-q">
                    <div className="field-label">{t("nfChartDigits")}</div>
                    <div className="chips">
                      {(["western", "arabic"] as const).map((d) => (
                        <button key={d} className={`chip${chartDigits === d ? " on" : ""}`} aria-pressed={chartDigits === d} onClick={() => setChartDigits(d)} data-testid={`nf-chart-digits-${d}`}>
                          {t(d === "arabic" ? "nfDigitsArabic" : "nfDigitsWestern")}
                        </button>
                      ))}
                    </div>
                  </div>
                  <label className="check-row">
                    <span>{t("nfChartSeconds")}</span>
                    <input type="number" min={2} max={30} className="text-input mini" value={chartSecs ?? ""} placeholder={t("nfChartSecondsAuto")} onChange={(e) => setChartSecs(e.target.value ? Math.min(30, Math.max(2, Number(e.target.value) || 5)) : null)} data-testid="nf-chart-seconds" />
                  </label>
                  <p className="panel-note">{t("nfChartHonest")}</p>
                </>
              )}
              {kind === "whiteboard" && (
                <>
                  <label className="check-row">
                    <input type="checkbox" checked={pen} onChange={(e) => setPen(e.target.checked)} data-testid="nf-board-pen" />
                    <span>{t("nfBoardPen")}</span>
                  </label>
                  <label className="check-row">
                    <input type="checkbox" checked={reveal} onChange={(e) => setReveal(e.target.checked)} data-testid="nf-board-reveal" />
                    <span>{t("nfBoardReveal")}</span>
                  </label>
                  <div className="ad-q">
                    <div className="field-label">{t("nfBoardDetail")}</div>
                    <div className="chips">
                      {([0.15, 0.5, 0.9] as const).map((d, i) => (
                        <button key={d} className={`chip${detail === d ? " on" : ""}`} aria-pressed={detail === d} disabled={busy === "board"} onClick={() => { setDetail(d); if (board) pickBoard(board.path, d); }} data-testid={`nf-board-detail-${i}`}>
                          {i === 0 ? t("nfBoardFewer") : i === 1 ? "•" : t("nfBoardMore")}
                        </button>
                      ))}
                    </div>
                  </div>
                  {boardLines.length === 0 && (
                    <label className="check-row">
                      <span>{t("nfBoardSeconds")}</span>
                      <input type="number" min={3} max={60} className="text-input mini" value={boardSecs ?? ""} placeholder={board ? String(boardSeconds(board.art.strokes, scriptLang)) : "8"} onChange={(e) => setBoardSecs(e.target.value ? Math.min(60, Math.max(3, Number(e.target.value) || 8)) : null)} data-testid="nf-board-seconds" />
                    </label>
                  )}
                </>
              )}
              <div className="ad-q">
                <div className="field-label">{t("nfIcon")}</div>
                <IconPicker value={icon} onPick={setIcon} motion={iconMotion} onMotion={setIconMotion} allowNone most={12} />
              </div>
              {(kind === "photoStory" || kind === "product") && partReady(makeState, "depth") && (
                <div className="ad-q">
                  <label className="check-row">
                    <input type="checkbox" checked={depthOn} onChange={(e) => setDepthOn(e.target.checked)} data-testid="nf-depth" />
                    <span>{t("nfDepth")}</span>
                  </label>
                  {depthOn && (
                    <div className="chips" role="radiogroup" aria-label={t("nfDepth")}>
                      {DEPTH_MOVES.map((m) => (
                        <button key={m} role="radio" aria-checked={depthMove === m} className={`chip${depthMove === m ? " on" : ""}`} onClick={() => setDepthMove(m)} data-testid={`nf-depth-${m}`}>
                          {t(`nfDepthMove_${m}`)}
                        </button>
                      ))}
                    </div>
                  )}
                  {depthOn && <p className="panel-note">{t("nfDepthNote")}</p>}
                </div>
              )}
              {kind === "product" && matteReady && (
                <label className="check-row">
                  <input type="checkbox" checked={cutout} onChange={(e) => setCutout(e.target.checked)} data-testid="nf-cutout" />
                  <span>{t("nfCutout")}</span>
                </label>
              )}
              {isAd && (
                <label className="check-row">
                  <input type="checkbox" checked={usedIt} onChange={(e) => setUsedIt(e.target.checked)} data-testid="nf-used-it" />
                  <span>{t("nfUsedIt")}</span>
                </label>
              )}
            </MoreOptions>

            {depthDone !== null && (
              <p className="panel-note" data-testid="nf-depth-making">
                {t("nfDepthMaking", { n: String(Math.round(depthDone * 100)) })}
              </p>
            )}
            {reading !== null && (
              <p className="panel-note" data-testid="nf-reading">
                {t("ideaReading", { p: String(Math.round(reading * 100)) })}{" "}
                <button className="link" onClick={() => api.ttsCancel().catch(onError)}>
                  {t("ideaStop")}
                </button>
              </p>
            )}
          </section>
        )}
        <footer className="ad-bar">
          {step === "make" && (
            <button className="ghost" onClick={() => setStep("have")} disabled={busy === "make"} data-testid="nf-back">
              {t("adBack")}
            </button>
          )}
          <span className="grow" />
          {step === "make" && broll && (
            <div className="chips" role="radiogroup" aria-label={t("nfWhere")}>
              {(["top", "instead"] as const).map((o) => (
                <button key={o} role="radio" aria-checked={over === o} className={`chip${over === o ? " on" : ""}`} onClick={() => setOver(o)} data-testid={`nf-over-${o}`} title={t(o === "top" ? "nfOnTopHint" : "nfInsteadHint")}>
                  {t(o === "top" ? "nfOnTop" : "nfInstead")}
                </button>
              ))}
            </div>
          )}
          {/* A greyed-out button always says what it is waiting for. */}
          {step === "make" && !ready && busy === null && !isAd && (
            <span className="panel-note ad-bar-why" data-testid="nf-why">
              {t("nfErrEmpty")}
            </span>
          )}
          {step === "make" && (
            <button className="primary" onClick={make} disabled={!ready || busy !== null} title={isAd && blocking > 0 ? t("adFixFirst") : undefined} data-testid="nf-make">
              {busy === "make" ? (drawing !== null ? t("nfDrawing", { n: Math.round(drawing * 100) }) : t("nfMaking")) : broll ? t("nfAddToVideo") : t("nfMakeIt")}
            </button>
          )}
        </footer>
      </main>
    </div>
  );
}

/** One look, shown with their own photo (or the look's colours) and words. */
function LookCard(p: { look: SceneLook; kind: SceneKind; photo: string | null; face: [number, number] | null; text: string; frame: Frame; on: boolean; n: number; onPick: () => void; screenShape: number; art?: ReactNode }) {
  const t = useT();
  const ref = useRef<HTMLCanvasElement>(null);
  const w = 120;
  const h = Math.round((w * p.frame.h) / p.frame.w);
  const background: Background = useMemo(() => {
    const c = p.look.colours;
    if (!p.photo) return { kind: "gradient", ...c };
    if (p.kind === "audiogram" || p.kind === "lyrics") {
      if (p.look.photo === "fill") return { kind: "gradient", ...c };
      return p.look.photo === "whole" ? { kind: "art", path: p.photo, size: 0.5, y: 0.3 } : { kind: "blur", path: p.photo };
    }
    if (p.look.photo === "blur") return { kind: "blur", path: p.photo };
    if (p.look.photo === "whole") return { kind: "framed", path: p.photo, ...c, size: 0.8, y: 0.45 };
    return { kind: "photo", path: p.photo };
  }, [p.look, p.photo, p.kind]);
  useEffect(() => {
    if (background.kind === "gradient") return;
    let live = true;
    sceneApi
      .preview(background, p.face, w * 2, h * 2)
      .then((img) => {
        const c = ref.current;
        if (!live || !c) return;
        c.width = img.width;
        c.height = img.height;
        c.getContext("2d")?.putImageData(img, 0, 0);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [background, p.face, h]);
  const lineStyle = p.look.words === "card" ? "nf-words card" : p.look.words === "line" ? "nf-words line" : "nf-words word";
  return (
    <button role="radio" aria-checked={p.on} className={`nf-look${p.on ? " on" : ""}`} onClick={p.onPick} data-testid="nf-look" data-look={p.look.id}>
      <span className="nf-look-frame" style={{ width: w, height: h, background: cssFade(p.look.colours) }}>
        {background.kind !== "gradient" && !p.art && <canvas ref={ref} />}
        {p.art}
        {p.kind === "audiogram" && <span className="nf-wave" aria-hidden />}
        {p.kind === "screen" && <ScreenBoxPreview frame={p.frame} shape={p.screenShape} full={p.look.photo === "fill"} />}
        {!p.art && p.kind !== "chart" && p.kind !== "whiteboard" && (p.kind !== "slides" && (p.kind !== "screen" || p.text)) && (
          <bdi className={lineStyle} dir="auto">
            {p.text || t("nfSampleWords")}
          </bdi>
        )}
      </span>
      <span className="panel-note">{t("nfLookN", { n: p.n })}</span>
    </button>
  );
}

/** Where a screen recording sits in a look: its box, or the whole frame. */
function ScreenBoxPreview(p: { frame: Frame; shape: number; full: boolean }) {
  const b = p.full ? { x: 0, y: 0, w: 1, h: 1 } : screenBox(p.frame, p.shape);
  return <span className="nf-screen-box" aria-hidden style={{ left: `${b.x * 100}%`, top: `${b.y * 100}%`, width: `${b.w * 100}%`, height: `${b.h * 100}%`, borderRadius: p.full ? 0 : 4 }} />;
}
