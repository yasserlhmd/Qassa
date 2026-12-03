import { useCallback, useContext, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type CaptionLine, type CaptionsDone, type CaptionsProgress } from "../api";
import { LangContext, useT, type Key } from "../i18n";
import type { CaptionLook, CaptionPlace, CaptionStyle, Command, Snapshot, Time } from "../types";
import { formatClock } from "../types";
import { CaptionsIcon } from "./Icons";

interface Props {
  snap: Snapshot;
  playhead: Time;
  onSnap: (s: Snapshot) => void;
  onRun: (c: Command) => void;
  onSeek: (t: Time) => void;
  onError: (e: unknown) => void;
  onClose: () => void;
}

const LOOKS: { look: CaptionLook; label: Key }[] = [
  { look: "pop", label: "lookPop" },
  { look: "boxed", label: "lookBoxed" },
  { look: "yellow", label: "lookYellow" },
];
const PLACES: { place: CaptionPlace; label: Key }[] = [
  { place: "top", label: "placeTop" },
  { place: "middle", label: "placeMiddle" },
  { place: "bottom", label: "placeBottom" },
];
const SIZES: { size: number; label: Key }[] = [
  { size: 0.8, label: "sizeSmall" },
  { size: 1, label: "sizeMedium" },
  { size: 1.3, label: "sizeLarge" },
];
type Spoken = "ar" | "en" | "auto";

/** One caption's words. Saved on Enter or when left, once: a line's word
 * positions change after a save, so saving it twice would edit the wrong words. */
function LineInput(p: { line: CaptionLine; onFocus: () => void; onCommit: (text: string) => void }) {
  const done = useRef(false);
  const commit = (text: string) => {
    if (done.current || text.trim() === p.line.text.trim()) return;
    done.current = true;
    p.onCommit(text);
  };
  return (
    <input
      className="line-text"
      defaultValue={p.line.text}
      dir="auto"
      onFocus={p.onFocus}
      onBlur={(e) => commit(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          commit(e.currentTarget.value);
          e.currentTarget.blur();
        } else if (e.key === "Escape") {
          e.currentTarget.value = p.line.text;
          e.currentTarget.blur();
        }
      }}
    />
  );
}

/** Side panel: make captions automatically, fix their words, pick a look. */
export function CaptionsPanel(p: Props) {
  const t = useT();
  const { lang } = useContext(LangContext);
  const tl = p.snap.timeline;
  const has = Object.keys(tl.transcripts ?? {}).length > 0;
  const [spoken, setSpoken] = useState<Spoken>(lang === "ar" ? "ar" : "en");
  const [model, setModel] = useState<{ ready: boolean; bytes: number } | null>(null);
  const [job, setJob] = useState<CaptionsProgress | null>(null);
  const [lines, setLines] = useState<CaptionLine[]>([]);
  const { onSnap, onError } = p;

  useEffect(() => {
    api.captionsModel().then(setModel, onError);
  }, [onError]);

  useEffect(() => {
    if (!has) return setLines([]);
    api.captionLines().then(setLines, onError);
  }, [has, p.snap.revision, onError]);

  useEffect(() => {
    const unProgress = listen<CaptionsProgress>("captions-progress", (e) => setJob(e.payload));
    const unDone = listen<CaptionsDone>("captions-done", async (e) => {
      setJob(null);
      if (e.payload.error) onError(e.payload.error);
      if (!e.payload.cancelled) onSnap(await api.getProject());
      api.captionsModel().then(setModel, () => {});
    });
    return () => {
      unProgress.then((f) => f());
      unDone.then((f) => f());
    };
  }, [onSnap, onError]);

  const start = useCallback(async () => {
    setJob({ stage: model?.ready ? "listen" : "download", progress: 0 });
    try {
      await api.addCaptions(spoken === "auto" ? null : spoken);
    } catch (e) {
      setJob(null);
      onError(e);
    }
  }, [spoken, model, onError]);

  const style = tl.captions;
  const setStyle = (change: Partial<CaptionStyle>) => p.onRun({ command: "setCaptionStyle", style: { ...style, ...change } });

  async function editLine(line: CaptionLine, text: string) {
    if (text.trim() === line.text.trim()) return;
    try {
      onSnap(await api.editCaptionLine(line.asset, line.first, line.count, text));
    } catch (e) {
      onError(e);
    }
  }

  const pct = job ? Math.round(job.progress * 100) : 0;
  return (
    <aside className="side-panel" data-testid="captions-panel" aria-label={t("captions")}>
      <div className="panel-head">
        <span className="panel-title icon-text">
          <CaptionsIcon />
          {t("captions")}
        </span>
        <button className="ghost icon-only" onClick={p.onClose} title={t("close")}>
          ✕
        </button>
      </div>

      {job ? (
        <div className="panel-body">
          <div>{job.stage === "download" ? t("downloadingModel", { pct }) : t("listening", { pct })}</div>
          <div className="progress">
            <div className="progress-bar" style={{ width: `${pct}%` }} />
          </div>
          <button className="soft" onClick={() => api.cancelCaptions()}>
            {t("cancel")}
          </button>
        </div>
      ) : !has ? (
        <div className="panel-body">
          <p className="panel-text">{t("captionsIntro")}</p>
          <div className="field-label">{t("spokenLanguage")}</div>
          <div className="chips" role="radiogroup">
            {(["ar", "en", "auto"] as Spoken[]).map((s) => (
              <button
                key={s}
                role="radio"
                aria-checked={spoken === s}
                className={spoken === s ? "chip on" : "chip"}
                onClick={() => setSpoken(s)}
              >
                {t(s === "ar" ? "langArabic" : s === "en" ? "langEnglish" : "langDetect")}
              </button>
            ))}
          </div>
          {model && !model.ready && (
            <p className="panel-note">{t("firstDownload", { mb: Math.round(model.bytes / 1_000_000) })}</p>
          )}
          <button className="primary" onClick={start} data-testid="add-captions">
            {t("addCaptions")}
          </button>
        </div>
      ) : (
        <div className="panel-body">
          <label className="switch">
            <input type="checkbox" checked={style.enabled} onChange={(e) => setStyle({ enabled: e.target.checked })} />
            <span>{t("showCaptions")}</span>
          </label>
          <div className="field-label">{t("captionLook")}</div>
          <div className="chips">
            {LOOKS.map((l) => (
              <button
                key={l.look}
                className={`chip look-${l.look}${style.look === l.look ? " on" : ""}`}
                onClick={() => setStyle({ look: l.look })}
                data-look={l.look}
              >
                {t(l.label)}
              </button>
            ))}
          </div>
          <div className="field-row">
            <div>
              <div className="field-label">{t("captionPlace")}</div>
              <div className="chips">
                {PLACES.map((x) => (
                  <button key={x.place} className={style.place === x.place ? "chip on" : "chip"} onClick={() => setStyle({ place: x.place })}>
                    {t(x.label)}
                  </button>
                ))}
              </div>
            </div>
            <div>
              <div className="field-label">{t("captionSize")}</div>
              <div className="chips">
                {SIZES.map((x) => (
                  <button key={x.size} className={style.size === x.size ? "chip on" : "chip"} onClick={() => setStyle({ size: x.size })}>
                    {t(x.label)}
                  </button>
                ))}
              </div>
            </div>
          </div>
          <div className="field-label">{t("fixWords")}</div>
          <ol className="caption-lines" data-testid="caption-lines">
            {lines.map((line) => {
              const now = p.playhead >= line.start && p.playhead < line.end;
              return (
                <li key={`${line.asset}:${line.first}:${line.text}`} className={now ? "now" : undefined}>
                  <button className="ghost line-time" dir="ltr" onClick={() => p.onSeek(line.start)}>
                    {formatClock(line.start)}
                  </button>
                  <LineInput line={line} onFocus={() => p.onSeek(line.start)} onCommit={(text) => editLine(line, text)} />
                </li>
              );
            })}
          </ol>
          <button className="ghost" onClick={() => p.onRun({ command: "removeCaptions" })}>
            {t("removeCaptions")}
          </button>
        </div>
      )}
    </aside>
  );
}
