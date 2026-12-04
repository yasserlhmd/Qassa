import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type ShortsDone, type ShortsProgress, type ThinkState } from "../api";
import { useT } from "../i18n";
import { momentSpan, niceSize, sortSignals, type Moment } from "../shortsMath";
import type { Snapshot, Time } from "../types";
import { SparkIcon } from "./Icons";
import { ListenBox } from "./Listen";

/** What the panel found, kept by the editor so closing the panel keeps it. */
export interface ShortsFound { moments: Moment[]; smart: boolean }

interface Props {
  snap: Snapshot;
  found: ShortsFound | null;
  onFound: (f: ShortsFound | null) => void;
  onSnap: (s: Snapshot) => void;
  onSeek: (t: Time) => void;
  onError: (e: unknown) => void;
  onClose: () => void;
}

/** Side panel: Qassa watches the video and suggests the moments that work as
 * shorts on their own, each with a title and an opening line. One click
 * turns a moment into its own vertical video. */
export function ShortsPanel(p: Props) {
  const t = useT();
  const tl = p.snap.timeline;
  const has = Object.keys(tl.transcripts ?? {}).length > 0;
  const [model, setModel] = useState<ThinkState | null>(null);
  const [job, setJob] = useState<ShortsProgress | null>(null);
  const [making, setMaking] = useState(false);
  const [copied, setCopied] = useState<number | null>(null);
  const { onSnap, onError, onFound } = p;

  useEffect(() => {
    api.shortsModel().then(setModel, onError);
  }, [onError]);

  useEffect(() => {
    const unProgress = listen<ShortsProgress>("shorts-progress", (e) => setJob(e.payload));
    const unDone = listen<ShortsDone>("shorts-done", (e) => {
      setJob(null);
      if (e.payload.error) onError(e.payload.error);
      else if (!e.payload.cancelled) onFound({ moments: e.payload.moments, smart: e.payload.smart });
      api.shortsModel().then(setModel, () => {});
    });
    return () => {
      unProgress.then((f) => f());
      unDone.then((f) => f());
    };
  }, [onError, onFound]);

  async function find(smart: boolean) {
    setJob({ stage: smart && !model?.ready ? "download" : "think", progress: 0 });
    try {
      await api.findShorts(smart);
    } catch (e) {
      setJob(null);
      onError(e);
    }
  }

  async function make(m: Moment) {
    if (making) return;
    setMaking(true);
    try {
      const snap = await api.makeShort(m);
      onSnap(snap);
      onFound(null);
      // Wide video becomes 9:16 following the face; progress shows on the Vertical button.
      const s = snap.timeline.settings;
      if (s.width >= s.height) await api.makeVertical();
    } catch (e) {
      onError(e);
    } finally {
      setMaking(false);
    }
  }

  function copy(i: number, text: string) {
    navigator.clipboard?.writeText(text).then(
      () => {
        setCopied(i);
        setTimeout(() => setCopied((c) => (c === i ? null : c)), 1500);
      },
      () => {},
    );
  }

  const found = p.found;
  return (
    <aside className="side-panel" data-testid="shorts-panel" aria-label={t("shorts")}>
      <div className="panel-head">
        <span className="panel-title icon-text">
          <SparkIcon />
          {t("shorts")}
        </span>
        <button className="ghost icon-only" onClick={p.onClose} title={t("close")}>
          ✕
        </button>
      </div>

      {!has ? (
        <ListenBox intro="shortsIntro" button="writeWords" testId="shorts-listen" onSnap={onSnap} onError={onError} />
      ) : job ? (
        <div className="panel-body">
          <p className="panel-note">
            {job.stage === "download"
              ? t("gettingBrain", { pct: Math.round(job.progress * 100) })
              : t("watchingForShorts", { pct: Math.round(job.progress * 100) })}
          </p>
          <div className="progress">
            <div className="progress-bar" style={{ width: `${Math.round(job.progress * 100)}%` }} />
          </div>
          {job.stage === "think" && job.progress > 0 && (
            <p className="panel-note" data-testid="think-device">
              {job.device ? t("onGpu", { name: job.device }) : t("onCpu")}
            </p>
          )}
          <button className="soft" onClick={() => api.cancelShorts()} data-testid="stop-shorts">
            {t("cancel")}
          </button>
        </div>
      ) : (
        <div className="panel-body">
          {!found && <p className="panel-note">{t("shortsHelp")}</p>}
          <div className="shorts-find">
            <button
              className="primary icon-text"
              onClick={() => find(true)}
              disabled={!model?.available}
              data-testid="find-shorts"
            >
              <SparkIcon />
              <span>{found ? t("findAgain") : t("findShorts")}</span>
            </button>
            <button className="soft" onClick={() => find(false)} data-testid="quick-shorts" title={t("quickPicksHint")}>
              {t("quickPicks")}
            </button>
          </div>
          {model?.own && <p className="panel-note" data-testid="shorts-own">{t("shortsOwnService")}</p>}
          {model && !model.available && <p className="panel-note">{t("noBrain")}</p>}
          {model && model.available && !model.ready && (
            <p className="panel-note">{t("brainDownload", { size: niceSize(model.bytes) })}</p>
          )}
          {found && found.moments.length === 0 && <p className="panel-note">{t("noShorts")}</p>}
          {found && found.moments.length > 0 && (
            <ol className="shorts-list" data-testid="shorts-list">
              {found.moments.map((m, i) => (
                <li key={`${m.start}-${i}`} className="short-card" data-testid="short-card">
                  <button className="short-main" onClick={() => p.onSeek(m.start)} title={t("watchMoment")}>
                    <span className="short-title" dir="auto">
                      {m.title}
                    </span>
                    <span className="short-hook" dir="auto">
                      “{m.hook}”
                    </span>
                    <span className="short-meta">
                      <bdi dir="ltr">{momentSpan(m, t("secondsShort"))}</bdi>
                      {m.why ? <span dir="auto"> · {m.why}</span> : null}
                    </span>
                  </button>
                  <Honest m={m} />
                  <div className="short-actions">
                    <button className="ghost" onClick={() => copy(i, `${m.title}\n${m.hook}`)} data-testid="copy-hook">
                      {copied === i ? t("copied") : t("copyText")}
                    </button>
                    <button className="primary" onClick={() => make(m)} disabled={making} data-testid="make-short">
                      {t("makeShort")}
                    </button>
                  </div>
                </li>
              ))}
            </ol>
          )}
          {found && !found.smart && found.moments.length > 0 && <p className="panel-note">{t("quickPicksNote")}</p>}
        </div>
      )}
    </aside>
  );
}

/** How sure Qassa is and why, in checks anyone can verify by watching. */
function Honest({ m }: { m: Moment }) {
  const t = useT();
  const { good, bad } = sortSignals(m.signals ?? []);
  const sure = m.sure ?? "medium";
  return (
    <div className="short-honest" data-testid="short-honest" data-sure={sure}>
      <div className="short-sure">
        <span className={`sure-dot sure-${sure}`} aria-hidden="true" />
        <strong>{t(sure === "high" ? "sureHigh" : sure === "low" ? "sureLow" : "sureMedium")}</strong>
        <span className="short-by">· {t(m.by === "ai" ? "pickedByAi" : "pickedByRules")}</span>
      </div>
      {(bad.length > 0 || good.length > 0) && (
        <ul className="short-signals">
          {bad.map((s) => (
            <li key={s} className="signal-bad" data-signal={s}>
              <span aria-hidden="true">!</span> {t(`sig:${s}` as Parameters<typeof t>[0])}
            </li>
          ))}
          {good.map((s) => (
            <li key={s} className="signal-good" data-signal={s}>
              <span aria-hidden="true">✓</span> {t(`sig:${s}` as Parameters<typeof t>[0])}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
