import { useEffect, useState } from "react";
import { api, type AiModelsState } from "../api";
import { useT, type Key } from "../i18n";

const JOBS: { job: string; title: Key; intro: Key }[] = [
  { job: "captions", title: "aiJobCaptions", intro: "aiJobCaptionsIntro" },
  { job: "shorts", title: "aiJobShorts", intro: "aiJobShortsIntro" },
  { job: "background", title: "aiJobBackground", intro: "aiJobBackgroundIntro" },
];

const NAMES: Record<string, { name: Key; note: Key }> = {
  "whisper-turbo": { name: "aiBest", note: "aiTurboNote" },
  "whisper-small": { name: "aiLighter", note: "aiSmallNote" },
  "qwen3-4b": { name: "aiBest", note: "aiQwen4Note" },
  "qwen3-1.7b": { name: "aiLighter", note: "aiQwen17Note" },
  rvm: { name: "aiOnly", note: "aiRvmNote" },
};

export function size(bytes: number): string {
  return bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`;
}

/** Which AI model each job uses, what is on this computer, and deleting
 * models to free space. Everything here runs on this computer. */
export function AiModels(p: { onClose: () => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [state, setState] = useState<AiModelsState | null>(null);
  const { onError } = p;
  useEffect(() => {
    api.aiModels().then(setState, onError);
  }, [onError]);

  const act = (f: () => Promise<AiModelsState>) => f().then(setState, onError);
  const used = state?.models.filter((m) => m.ready).reduce((s, m) => s + m.bytes, 0) ?? 0;

  return (
    <div className="modal-backdrop" onClick={p.onClose}>
      <div className="modal ai-modal" onClick={(e) => e.stopPropagation()} data-testid="ai-models" role="dialog" aria-label={t("aiModels")}>
        <div className="modal-title">{t("aiModels")}</div>
        <p className="panel-note">{t("aiIntro")}</p>
        {state && (
          <p className="ai-machine" data-testid="ai-machine">
            {state.memoryGb ? t(state.suggestLight ? "aiMemoryLight" : "aiMemoryBest", { gb: Math.round(state.memoryGb) }) : t("aiMemoryUnknown")}
          </p>
        )}
        {state &&
          JOBS.map((j) => {
            const rows = state.models.filter((m) => m.job === j.job);
            return (
              <section key={j.job} className="ai-job">
                <div className="field-label strong">{t(j.title)}</div>
                <p className="panel-note">{t(j.intro)}</p>
                <div className="ai-choices">
                  {rows.map((m) => (
                    <div key={m.id} className={m.chosen ? "ai-choice on" : "ai-choice"} data-model={m.id}>
                      <button
                        className="ai-pick"
                        onClick={() => !m.chosen && act(() => api.aiUse(m.id))}
                        disabled={rows.length < 2}
                        aria-pressed={m.chosen}
                        data-testid="ai-pick"
                      >
                        <span className="ai-radio" aria-hidden />
                        <span className="ai-name">
                          {t(NAMES[m.id]?.name ?? "aiBest")}
                          {m.light === state.suggestLight && rows.length > 1 && <span className="ai-tag">{t("aiSuggested")}</span>}
                        </span>
                        <span className="ai-note">{t(NAMES[m.id]?.note ?? "aiBest")}</span>
                      </button>
                      <span className="ai-file">
                        <bdi dir="ltr">{size(m.bytes)}</bdi> ·{" "}
                        {m.ready ? t("aiOnComputer") : m.partial > 0 ? t("aiPartly", { n: Math.round((m.partial / m.bytes) * 100) }) : t("aiNotYet")}
                        {(m.ready || m.partial > 0) && (
                          <button className="ghost ai-delete" onClick={() => act(() => api.aiDelete(m.id))} data-testid="ai-delete">
                            {t("aiDelete")}
                          </button>
                        )}
                      </span>
                    </div>
                  ))}
                </div>
              </section>
            );
          })}
        <div className="modal-row">
          <span className="panel-note">{t("aiUsed", { size: size(used) })}</span>
          <button className="primary" onClick={p.onClose} data-testid="ai-done">
            {t("close")}
          </button>
        </div>
      </div>
    </div>
  );
}
