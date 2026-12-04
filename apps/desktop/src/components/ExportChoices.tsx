import { useEffect, useRef, useState } from "react";
import { useT, type Key } from "../i18n";
import type { ExportPlan } from "../api";
import { ExportIcon } from "./Icons";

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
  onExport: (plan: Omit<ExportPlan, "at">) => void;
}) {
  const t = useT();
  const own = shapeOf(p.width, p.height);
  const [open, setOpen] = useState(false);
  const [c, setC] = useState<Choice>(() => ({ where: "any", size: Math.min(p.width, p.height) >= 2000 ? 2160 : 1080, shapes: [], audio: false, gif: false, cover: false, captions: false, ...remembered() }));
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("pointerdown", away);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("pointerdown", away);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);

  const set = (change: Partial<Choice>) => setC((o) => ({ ...o, ...change }));
  const toggleShape = (s: Shape) => set({ shapes: c.shapes.includes(s) ? c.shapes.filter((x) => x !== s) : [...c.shapes, s] });
  const shapes = c.shapes.filter((s) => s !== own);
  const count = 1 + shapes.length + [c.audio, c.gif, c.cover, c.captions && p.hasWords].filter(Boolean).length;

  function go() {
    try {
      localStorage.setItem(KEY, JSON.stringify(c));
    } catch {
      /* storage unavailable */
    }
    setOpen(false);
    p.onExport({ video: true, size: c.size, shapes, audio: c.audio, gif: c.gif, cover: c.cover, captions: c.captions && p.hasWords });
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
          <div className="field-label">{t("exportSize")}</div>
          <div className="chips">
            {SIZES.map((s) => (
              <button key={s.px} className={c.size === s.px ? "chip on" : "chip"} onClick={() => set({ size: s.px })} data-size={s.px}>
                {s.label}
              </button>
            ))}
          </div>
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
          <button className="primary export-go" onClick={go} data-testid="export-go">
            {count > 1 ? t("exportFiles", { n: count }) : t("exportVideo")}
          </button>
        </div>
      )}
    </div>
  );
}
