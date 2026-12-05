import { useRef, useState } from "react";
import { MoreOptions } from "./MoreOptions";
import { useT, type Key } from "../i18n";
import { api, type ExportPlan } from "../api";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ExportIcon } from "./Icons";
import { useDismiss } from "../hooks";
// Try two hooks
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { MAX_TRIES, hookLetter, savedTries, startTries, triesToMake, type HookTry } from "../hookMath";
import { fileName } from "../types";

/** End-to-end tests answer the file picker themselves. */
async function pickClip(name: string): Promise<string | null> {
  const hook = (window as { __qassaPickFiles?: () => string[] }).__qassaPickFiles;
  if (hook) return hook()[0] ?? null;
  const picked = await openDialog({ multiple: false, filters: [{ name, extensions: ["mp4", "mov", "m4v", "webm", "mkv", "jpg", "jpeg", "png", "webp"] }] });
  return typeof picked === "string" ? picked : null;
}

type Where = "tiktok" | "reels" | "shorts" | "youtube" | "any";
type Shape = "9:16" | "1:1" | "16:9";

const WHERE: { id: Where; label: Key }[] = [
  { id: "tiktok", label: "whereTiktok" },
  { id: "reels", label: "whereReels" },
  { id: "shorts", label: "whereShorts" },
  { id: "youtube", label: "whereYoutube" },
  { id: "any", label: "whereAny" },
];
const SIZES: { px: number; label: string }[] = [
  { px: 720, label: "720p" },
  { px: 1080, label: "1080p" },
  { px: 2160, label: "4K" },
];
/** Most megabytes per video, and where that limit comes from. */
const TARGETS: { mb: number | null; label: Key; hint?: Key }[] = [
  { mb: null, label: "targetAny" },
  { mb: 10, label: "target10", hint: "target10Hint" },
  { mb: 25, label: "target25", hint: "target25Hint" },
  { mb: 50, label: "target50" },
  { mb: 100, label: "target100" },
];
/** Project files other editors open, and which editors. */
const HANDOFF: { format: "fcpxml" | "mlt" | "otio"; label: Key }[] = [
  { format: "fcpxml", label: "handoffFcpxml" },
  { format: "mlt", label: "handoffMlt" },
  { format: "otio", label: "handoffOtio" },
];
const SHAPES: { id: Shape; label: Key }[] = [
  { id: "9:16", label: "shapeTall" },
  { id: "1:1", label: "shapeSquare" },
  { id: "16:9", label: "shapeWide" },
];

export function shapeOf(w: number, h: number): Shape {
  const r = w / Math.max(1, h);
  return Math.abs(r - 1) < 0.05 ? "1:1" : r < 1 ? "9:16" : "16:9";
}

/** What a place to post wants: its shape at 1080p. */
export function presetFor(where: Where, own: Shape): { size: number; shapes: Shape[] } {
  const want: Shape | null = where === "youtube" ? "16:9" : where === "any" ? null : "9:16";
  return { size: 1080, shapes: want && want !== own ? [want] : [] };
}

interface Choice {
  where: Where;
  size: number;
  shapes: Shape[];
  audio: boolean;
  gif: boolean;
  cover: boolean;
  captions: boolean;
  targetMb: number | null;
}

const KEY = "qassa.export";
function remembered(): Partial<Choice> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}");
  } catch {
    return {};
  }
}

/** The Export button and its choices: where it goes, how big, and what else
 * to make in the same go. One click on "Export" makes them all. */
export function ExportButton(p: {
  disabled: boolean;
  busy: boolean;
  width: number;
  height: number;
  hasWords: boolean;
  /** `where` is the "Where is it going?" choice (for the ready-to-post check). */
  onExport: (plan: Omit<ExportPlan, "at">, where: Where) => void;
  onError?: (e: unknown) => void;
  /** Try two hooks: the video's own hook words, and the project (for hooks saved by Make an ad). */
  hookText?: string;
  projectPath?: string | null;
}) {
  const t = useT();
  const own = shapeOf(p.width, p.height);
  const [open, setOpen] = useState(false);
  const [c, setC] = useState<Choice>(() => ({ where: "any", size: Math.min(p.width, p.height) >= 2000 ? 2160 : 1080, shapes: [], audio: false, gif: false, cover: false, captions: false, targetMb: null, ...remembered() }));
  const box = useRef<HTMLDivElement>(null);
  useDismiss(open, box, () => setOpen(false));
  const [handedOff, setHandedOff] = useState<string | null>(null);
  async function handoff(format: "fcpxml" | "mlt" | "otio") {
    try {
      setHandedOff(await api.exportHandoff(format));
    } catch (e) {
      p.onError?.(e);
    }
  }

  const set = (change: Partial<Choice>) => setC((o) => ({ ...o, ...change }));
  const toggleShape = (s: Shape) => set({ shapes: c.shapes.includes(s) ? c.shapes.filter((x) => x !== s) : [...c.shapes, s] });
  const shapes = c.shapes.filter((s) => s !== own);
  // Try two hooks: one video per hook when on.
  const [tries, setTries] = useState<HookTry[] | null>(null);
  const hookVideos = tries ? Math.max(1, triesToMake(tries).length) : 1;
  const count = hookVideos + shapes.length + [c.audio, c.gif, c.cover, c.captions && p.hasWords].filter(Boolean).length;
  const setTry = (i: number, change: Partial<HookTry>) => setTries((all) => all && all.map((h, j) => (j === i ? { ...h, ...change } : h)));
  async function pickOpening(i: number) {
    try {
      const path = await pickClip(t("hookOpening"));
      if (path) setTry(i, { opening: path });
    } catch (e) {
      p.onError?.(e);
    }
  }

  function go() {
    try {
      localStorage.setItem(KEY, JSON.stringify(c));
    } catch {
      /* storage unavailable */
    }
    setOpen(false);
    p.onExport({ video: true, size: c.size, shapes, audio: c.audio, gif: c.gif, cover: c.cover, captions: c.captions && p.hasWords, targetMb: c.targetMb ?? null, hooks: tries ? triesToMake(tries) : [] }, c.where);
  }

  return (
    <div className="volume export-choices" ref={box}>
      <button className="primary icon-text" onClick={() => setOpen((o) => !o)} disabled={p.disabled || p.busy} aria-expanded={open} data-tip="export" data-testid="export">
        <ExportIcon />
        <span>{t("export")}</span>
      </button>
      {open && (
        <div className="volume-pop export-pop" role="dialog" aria-label={t("export")} data-testid="export-pop">
          <div className="field-label">{t("whereGoing")}</div>
          <div className="chips">
            {WHERE.map((w) => (
              <button
                key={w.id}
                className={c.where === w.id ? "chip on" : "chip"}
                onClick={() => set({ where: w.id, ...presetFor(w.id, own) })}
                data-where={w.id}
              >
                {t(w.label)}
              </button>
            ))}
          </div>
          <button className="primary export-go" onClick={go} data-testid="export-go">
            {count > 1 ? t("exportFiles", { n: count }) : t("exportVideo")}
          </button>
          <MoreOptions id="export" hint="exportMoreHint">
            <div className="field-label">{t("exportSize")}</div>
            <div className="chips">
              {SIZES.map((s) => (
                <button key={s.px} className={c.size === s.px ? "chip on" : "chip"} onClick={() => set({ size: s.px })} data-size={s.px}>
                  {s.label}
                </button>
              ))}
            </div>
            <div className="field-label">{t("exportTarget")}</div>
            <div className="chips">
              {TARGETS.map((x) => (
                <button
                  key={x.mb ?? 0}
                  className={(c.targetMb ?? null) === x.mb ? "chip on" : "chip"}
                  onClick={() => set({ targetMb: x.mb })}
                  title={x.hint ? t(x.hint) : undefined}
                  data-target={x.mb ?? 0}
                >
                  {t(x.label)}
                </button>
              ))}
            </div>
            {c.targetMb ? <p className="panel-note">{t("targetNote")}</p> : null}
            <div className="field-label">{t("exportShapes")}</div>
            <div className="export-list">
              {SHAPES.map((s) => (
                <label key={s.id} className="switch">
                  <input
                    type="checkbox"
                    checked={s.id === own || c.shapes.includes(s.id)}
                    disabled={s.id === own}
                    onChange={() => toggleShape(s.id)}
                    data-shape-out={s.id}
                  />
                  <span>
                    {t(s.label)} <span className="muted">{s.id}</span>
                    {s.id === own ? <span className="muted"> · {t("shapeYours")}</span> : null}
                  </span>
                </label>
              ))}
            </div>
            {shapes.length > 0 && <p className="panel-note">{t("shapesNote")}</p>}
            <div className="field-label">{t("exportAlso")}</div>
            <div className="export-list">
              <label className="switch">
                <input type="checkbox" checked={c.audio} onChange={(e) => set({ audio: e.target.checked })} data-also="audio" />
                <span>{t("alsoAudio")}</span>
              </label>
              <label className="switch">
                <input type="checkbox" checked={c.gif} onChange={(e) => set({ gif: e.target.checked })} data-also="gif" />
                <span>{t("alsoGif")}</span>
              </label>
              <label className="switch">
                <input type="checkbox" checked={c.cover} onChange={(e) => set({ cover: e.target.checked })} data-also="cover" />
                <span>{t("alsoCover")}</span>
              </label>
              <label className="switch" title={p.hasWords ? undefined : t("autoZoomNeedsWords")}>
                <input type="checkbox" checked={c.captions && p.hasWords} disabled={!p.hasWords} onChange={(e) => set({ captions: e.target.checked })} data-also="captions" />
                <span>{t("alsoCaptions")}</span>
              </label>
            </div>
            <label className="switch">
              <input type="checkbox" checked={tries !== null} onChange={(e) => setTries(e.target.checked ? startTries(p.hookText ?? "", savedTries(p.projectPath ?? null)) : null)} data-also="hooks" />
              <span>{t("alsoHooks")}</span>
            </label>
            {tries && (
              <div className="hook-tries" data-testid="hook-tries">
                {tries.map((h, i) => (
                  <div key={i} className="hook-try">
                    <span className="hook-letter" aria-hidden="true">
                      {hookLetter(i)}
                    </span>
                    <input
                      className="text-input grow"
                      dir="auto"
                      value={h.text}
                      onChange={(e) => setTry(i, { text: e.target.value })}
                      placeholder={i === 0 ? t("hookTryOwn") : t("hookTryOther")}
                      aria-label={t("hookTryLabel", { letter: hookLetter(i) })}
                      data-testid={`hook-text-${i}`}
                    />
                    <button className="chip mini" onClick={() => (h.opening ? setTry(i, { opening: null }) : pickOpening(i))} title={h.opening ?? t("hookOpeningHint")} data-testid={`hook-opening-${i}`}>
                      {h.opening ? `${fileName(h.opening)} ✕` : t("hookOpening")}
                    </button>
                    {i >= 2 && (
                      <button className="ghost mini-btn" onClick={() => setTries((all) => all && all.filter((_, j) => j !== i))} aria-label={t("adRemove")}>
                        ✕
                      </button>
                    )}
                  </div>
                ))}
                {tries.length < MAX_TRIES && (
                  <button className="link hook-add" onClick={() => setTries((all) => all && [...all, { text: "", opening: null }])} data-testid="hook-add">
                    {t("hookAdd")}
                  </button>
                )}
                <p className="panel-note">{triesToMake(tries).length >= 2 ? t("hooksNote") : t("hooksNeedTwo")}</p>
              </div>
            )}
            <details className="handoff desktop-only" data-testid="handoff">
              <summary>{t("handoffTitle")}</summary>
              <div className="chips">
                {HANDOFF.map((h) => (
                  <button key={h.format} className="chip" onClick={() => handoff(h.format)} data-handoff={h.format}>
                    {t(h.label)}
                  </button>
                ))}
              </div>
              {handedOff ? (
                <p className="panel-note" data-testid="handoff-saved">
                  {t("handoffSaved", { name: handedOff.split(/[\\/]/).pop() ?? handedOff })}{" "}
                  <button className="link" onClick={() => revealItemInDir(handedOff).catch(p.onError)}>
                    {t("showInFolder")}
                  </button>
                </p>
              ) : (
                <p className="panel-note">{t("handoffNote")}</p>
              )}
            </details>
          </MoreOptions>
        </div>
      )}
    </div>
  );
}
