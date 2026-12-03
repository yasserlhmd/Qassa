import { useCallback, useContext, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type CaptionsDone, type CaptionsProgress } from "../api";
import { LangContext, useT, type Key } from "../i18n";
import type { Snapshot } from "../types";

type Spoken = "ar" | "en" | "auto";

interface Props {
  intro: Key;
  button: Key;
  testId: string;
  note?: Key;
  onSnap: (s: Snapshot) => void;
  onError: (e: unknown) => void;
}

/** Asks which language is spoken, then listens to the video and writes down
 * the words (downloading the model the first time). Shared by the captions
 * and text panels: both need the words first. */
export function ListenBox(p: Props) {
  const t = useT();
  const { lang } = useContext(LangContext);
  const [spoken, setSpoken] = useState<Spoken>(lang === "ar" ? "ar" : "en");
  const [model, setModel] = useState<{ ready: boolean; bytes: number } | null>(null);
  const [job, setJob] = useState<CaptionsProgress | null>(null);
  const { onSnap, onError } = p;

  useEffect(() => {
    api.captionsModel().then(setModel, onError);
  }, [onError]);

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

  if (job) {
    const pct = Math.round(job.progress * 100);
    return (
      <div className="panel-body">
        <div>{job.stage === "download" ? t("downloadingModel", { pct }) : t("listening", { pct })}</div>
        <div className="progress">
          <div className="progress-bar" style={{ width: `${pct}%` }} />
        </div>
        <button className="soft" onClick={() => api.cancelCaptions()}>
          {t("cancel")}
        </button>
      </div>
    );
  }
  return (
    <div className="panel-body">
      <p className="panel-text">{t(p.intro)}</p>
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
      {model && !model.ready && <p className="panel-note">{t("firstDownload", { mb: Math.round(model.bytes / 1_000_000) })}</p>}
      {p.note && <p className="panel-note">{t(p.note)}</p>}
      <button className="primary" onClick={start} data-testid={p.testId}>
        {t(p.button)}
      </button>
    </div>
  );
}
