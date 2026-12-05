import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, type CaptionLine, type ThinkState } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { niceSize } from "../shortsMath";
import { languageName, TRANSLATE_LANGS } from "../langNames";
import type { CaptionAnimation, CaptionLook, CaptionPlace, CaptionStyle, Command, Snapshot, Time } from "../types";
import { formatClock } from "../types";
import { CaptionsIcon } from "./Icons";
import { ListenBox } from "./Listen";
import { MoreOptions } from "./MoreOptions";
import { FontPicker } from "./FontPicker";
import { projectIsArabic } from "../fontMath";
// Script-true captions
import { ScriptCheck } from "./ScriptCheck";

interface Props {
  snap: Snapshot;
  playhead: Time;
  onSnap: (s: Snapshot) => void;
  onRun: (c: Command) => void;
  onSeek: (t: Time) => void;
  onError: (e: unknown) => void;
  onClose: () => void;
}

const ANIMATIONS: { animation: CaptionAnimation; label: Key; hint: Key }[] = [
  { animation: "none", label: "animNone", hint: "animNoneHint" },
  { animation: "pop", label: "animPop", hint: "animPopHint" },
  { animation: "words", label: "animWords", hint: "animWordsHint" },
];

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

/** "In another language": translate what was said, then switch between the two. */
function Translate(p: { snap: Snapshot; onSnap: (s: Snapshot) => void; onRun: (c: Command) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const { lang } = useLang();
  const tl = p.snap.timeline;
  const spoken = Object.values(tl.transcripts ?? {})[0]?.language ?? "en";
  const translated = Object.values(tl.translations ?? {})[0]?.language ?? null;
  const [to, setTo] = useState<string>(translated ?? (spoken === "ar" ? "en" : "ar"));
  const [job, setJob] = useState<{ stage: "download" | "translate"; progress: number } | null>(null);
  const [model, setModel] = useState<ThinkState | null>(null);
  const [justDone, setJustDone] = useState(false);
  const { onSnap, onError } = p;

  useEffect(() => {
    api.shortsModel().then(setModel, () => {});
    const unP = listen<{ stage: "download" | "translate"; progress: number }>("translate-progress", (e) => setJob(e.payload));
    const unD = listen<{ error: string | null; cancelled: boolean }>("translate-done", async (e) => {
      setJob(null);
      if (e.payload.error) return onError(e.payload.error);
      if (e.payload.cancelled) return;
      setJustDone(true);
      setModel((m) => (m ? { ...m, ready: true } : m));
      onSnap(await api.getProject());
    });
    return () => {
      unP.then((f) => f());
      unD.then((f) => f());
    };
  }, [onSnap, onError]);

  async function start() {
    setJustDone(false);
    setJob({ stage: model?.ready ? "translate" : "download", progress: 0 });
    try {
      await api.translateCaptions(to);
    } catch (e) {
      setJob(null);
      onError(e);
    }
  }
  const show = (on: boolean) => p.onRun({ command: "setTranslations", translations: [], show: on });
  const pct = (x: number) => Math.round(x * 100);

  return (
    <div className="translate" data-testid="translate">
      <div className="field-label">{t("translateTitle")}</div>
      {translated && (
        <div className="chips">
          <button className={!tl.captions.translated ? "chip on" : "chip"} onClick={() => show(false)} data-caption-text="spoken">
            {t("captionTextSpoken")}
          </button>
          <button className={tl.captions.translated ? "chip on" : "chip"} onClick={() => show(true)} data-caption-text="translated">
            {t("captionTextTranslated", { lang: languageName(translated, lang) })}
          </button>
        </div>
      )}
      <div className="field-row translate-row">
        <label className="inline-field">
          <span>{t("translateTo")}</span>
          <select className="mini-select" value={to} onChange={(e) => setTo(e.target.value)} disabled={job !== null} data-testid="translate-to">
            {TRANSLATE_LANGS.filter((l) => l !== spoken).map((l) => (
              <option key={l} value={l}>
                {languageName(l, lang)}
              </option>
            ))}
          </select>
        </label>
        {job ? (
          <button className="ghost" onClick={() => api.cancelTranslate().catch(onError)}>
            {t("cancel")}
          </button>
        ) : (
          <button className="primary" onClick={start} data-testid="translate-captions">
            {t("translateButton")}
          </button>
        )}
      </div>
      {job ? (
        <>
          <div className="progress" aria-hidden>
            <div className="progress-bar" style={{ width: `${pct(job.progress)}%` }} />
          </div>
          <p className="panel-note" data-testid="translate-progress">
            {t(job.stage === "download" ? "translateDownloading" : "translating", { n: pct(job.progress) })}
          </p>
        </>
      ) : justDone ? (
        <p className="panel-note" data-testid="translate-done">{t("translateDone")}</p>
      ) : model?.own ? (
        <p className="panel-note">{t("translateOwnHint")}</p>
      ) : model && !model.ready ? (
        <p className="panel-note">{t("translateHint", { size: niceSize(model.bytes) })}</p>
      ) : null}
    </div>
  );
}

/** Side panel: make captions automatically, fix their words, pick a look. */
export function CaptionsPanel(p: Props) {
  const t = useT();
  const tl = p.snap.timeline;
  const has = Object.keys(tl.transcripts ?? {}).length > 0;
  const [lines, setLines] = useState<CaptionLine[]>([]);
  const { onSnap, onError } = p;
  const [savedFile, setSavedFile] = useState<string | null>(null);
  async function saveFile(format: "srt" | "vtt") {
    try {
      setSavedFile(await api.saveCaptions(format));
    } catch (e) {
      onError(e);
    }
  }

  async function importFile() {
    const hook = (window as { __qassaPickFile?: () => string }).__qassaPickFile;
    const picked = hook ? hook() : await open({ multiple: false, filters: [{ name: t("subsFiles"), extensions: ["srt", "vtt"] }] });
    if (typeof picked !== "string") return;
    try {
      onSnap(await api.importSubtitles(picked));
    } catch (e) {
      onError(e);
    }
  }

  useEffect(() => {
    if (!has) return setLines([]);
    api.captionLines().then(setLines, onError);
  }, [has, p.snap.revision, onError]);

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

      {!has ? (
        <>
          <ListenBox intro="captionsIntro" button="addCaptions" testId="add-captions" onSnap={onSnap} onError={onError} />
          <p className="panel-note subs-import">
            {t("subsHave")}{" "}
            <button className="link" onClick={importFile} data-testid="import-subs">
              {t("subsImport")}
            </button>
          </p>
        </>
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
          <MoreOptions id="captions" hint="captionsMoreHint">
            <Translate snap={p.snap} onSnap={onSnap} onRun={p.onRun} onError={onError} />
            <ScriptCheck snap={p.snap} onSnap={onSnap} onError={onError} />
            <FontPicker font={style.font} arabic={projectIsArabic(tl)} onPick={(font) => setStyle({ font })} onError={onError} />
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
            <div className="field-label">{t("captionMotion")}</div>
            <div className="chips">
              {ANIMATIONS.map((x) => (
                <button
                  key={x.animation}
                  className={(style.animation ?? "none") === x.animation ? "chip on" : "chip"}
                  onClick={() => setStyle({ animation: x.animation })}
                  title={t(x.hint)}
                  data-animation={x.animation}
                >
                  {t(x.label)}
                </button>
              ))}
            </div>
            <label className="switch">
              <input type="checkbox" checked={Boolean(style.keywords)} onChange={(e) => setStyle({ keywords: e.target.checked })} data-testid="caption-keywords" />
              <span>{t("captionKeywords")}</span>
            </label>
            <label className="switch">
              <input type="checkbox" checked={Boolean(style.emoji)} onChange={(e) => setStyle({ emoji: e.target.checked })} data-testid="caption-emoji" />
              <span>{t("captionEmoji")}</span>
            </label>
            <div className="field-label">{t("captionFile")}</div>
            <div className="chips">
              <button className="chip" onClick={() => saveFile("srt")} data-testid="save-srt">SRT</button>
              <button className="chip" onClick={() => saveFile("vtt")} data-testid="save-vtt">VTT</button>
              <button className="chip" onClick={importFile} data-testid="import-subs" title={t("subsReplace")}>
                {t("subsImport")}
              </button>
            </div>
            {savedFile ? (
              <p className="panel-note" data-testid="caption-file-saved">
                {t("captionFileSaved", { name: savedFile.split(/[\\/]/).pop() ?? savedFile })}{" "}
                <button className="link desktop-only" onClick={() => revealItemInDir(savedFile).catch(onError)}>{t("showInFolder")}</button>
              </p>
            ) : (
              <p className="panel-note">{t("captionFileHint")}</p>
            )}
            <button className="ghost" onClick={() => p.onRun({ command: "removeCaptions" })}>
              {t("removeCaptions")}
            </button>
          </MoreOptions>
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
        </div>
      )}
    </aside>
  );
}
