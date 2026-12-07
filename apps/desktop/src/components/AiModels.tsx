import { useEffect, useState } from "react";
import { SERVICES, isLocal, missing, presetOf } from "../aiServices";
import { api, type AiModelsState } from "../api";
import { useT, type Key } from "../i18n";
import { MakePacks } from "./MakePacks";

const JOBS: { job: string; title: Key; intro: Key }[] = [
  { job: "captions", title: "aiJobCaptions", intro: "aiJobCaptionsIntro" },
  { job: "shorts", title: "aiJobShorts", intro: "aiJobShortsIntro" },
  { job: "background", title: "aiJobBackground", intro: "aiJobBackgroundIntro" },
  { job: "photos", title: "aiJobPhotos", intro: "aiJobPhotosIntro" },
];

const NAMES: Record<string, { name: Key; note: Key }> = {
  "whisper-turbo": { name: "aiBest", note: "aiTurboNote" },
  "whisper-small": { name: "aiLighter", note: "aiSmallNote" },
  "whisper-base": { name: "aiLightest", note: "aiBaseNote" },
  "qwen3-4b": { name: "aiBest", note: "aiQwen4Note" },
  "qwen3-1.7b": { name: "aiLighter", note: "aiQwen17Note" },
  "qwen3-0.6b": { name: "aiLightest", note: "aiQwen06Note" },
  rvm: { name: "aiOnly", note: "aiRvmNote" },
  "qwen3-vl-4b": { name: "aiBest", note: "aiVl4Note" },
  "qwen3-vl-2b": { name: "aiLighter", note: "aiVl2Note" },
};

export function size(bytes: number): string {
  return bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`;
}

/** Which AI model each job uses, what is on this computer, and deleting
 * models to free space. Everything here runs on this computer. */
export function AiModels(p: { onClose: () => void; onError: (e: unknown) => void; onDevice?: () => void }) {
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
            {t("aiTierNote", { tier: t(`devTier_${state.tier}` as Key) })}
            {p.onDevice && (
              <button className="link" onClick={p.onDevice} data-testid="ai-device">
                {t("devTitle")}
              </button>
            )}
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
                  {rows.map((row) => {
                    const m = j.job === "shorts" && state.ownChosen ? { ...row, chosen: false } : row;
                    return (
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
                          {m.suggested && rows.length > 1 && <span className="ai-tag">{t("aiSuggested")}</span>}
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
                    );
                  })}
                  {j.job === "shorts" && <OwnService state={state} onState={setState} onError={onError} />}
                </div>
              </section>
            );
          })}
        {state && <MakePacks onError={onError} />}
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

/** The third choice for Shorts: the person's own AI service and key. */
function OwnService(p: { state: AiModelsState; onState: (s: AiModelsState) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const saved = p.state.service;
  const [open, setOpen] = useState(false);
  const [baseUrl, setBaseUrl] = useState(saved?.baseUrl ?? SERVICES[0].baseUrl);
  const [model, setModel] = useState(saved?.model ?? "");
  const [key, setKey] = useState("");
  const [check, setCheck] = useState<{ busy: boolean; ok?: boolean; error?: string }>({ busy: false });
  const preset = presetOf(baseUrl);
  const local = isLocal(baseUrl);
  const need = missing(baseUrl, model, key, !!saved?.hasKey && saved.baseUrl === baseUrl);
  const form = () => ({ baseUrl, model, key: key.trim() ? key : undefined });

  async function test() {
    setCheck({ busy: true });
    try {
      await api.aiServiceTest(form());
      setCheck({ busy: false, ok: true });
    } catch (e) {
      setCheck({ busy: false, ok: false, error: String(e) });
    }
  }
  async function save() {
    try {
      p.onState(await api.aiServiceSave(form()));
      setKey("");
      setOpen(false);
    } catch (e) {
      p.onError(e);
    }
  }
  const on = p.state.ownChosen;
  return (
    <div className={on ? "ai-choice on" : "ai-choice"} data-model="own">
      <button
        className="ai-pick"
        onClick={() => (saved && !on ? api.aiUse("own").then(p.onState, p.onError) : setOpen((o) => !o))}
        aria-pressed={on}
        data-testid="ai-pick-own"
      >
        <span className="ai-radio" aria-hidden />
        <span className="ai-name">{t("aiOwn")}</span>
        <span className="ai-note">{saved ? t("aiOwnSaved", { service: presetOf(saved.baseUrl)?.name ?? saved.baseUrl, model: saved.model }) : t("aiOwnNote")}</span>
      </button>
      <span className="ai-file">
        {t(local || saved?.local ? "aiOwnPrivateLocal" : "aiOwnPrivate")}
        <button className="ghost ai-delete" onClick={() => setOpen((o) => !o)} data-testid="ai-own-edit">
          {saved ? t("aiOwnChange") : t("aiOwnSetUp")}
        </button>
      </span>
      {open && (
        <div className="ai-own-form" data-testid="ai-own-form">
          <div className="chips">
            {SERVICES.map((s) => (
              <button
                key={s.id}
                className={preset?.id === s.id ? "chip mini on" : "chip mini"}
                onClick={() => {
                  setBaseUrl(s.baseUrl);
                  if (s.model || !model) setModel(s.model);
                  setCheck({ busy: false });
                }}
                data-service={s.id}
              >
                {s.name}
              </button>
            ))}
          </div>
          <label className="field-label">
            {t("aiOwnAddress")}
            <input className="text-input" dir="ltr" value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} data-testid="ai-own-url" />
          </label>
          <label className="field-label">
            {t("aiOwnModel")}
            <input className="text-input" dir="ltr" value={model} placeholder={t("aiOwnModelHint")} onChange={(e) => setModel(e.target.value)} data-testid="ai-own-model" />
          </label>
          {!local && (
            <label className="field-label">
              {t("aiOwnKey")}
              <input
                className="text-input"
                dir="ltr"
                type="password"
                autoComplete="off"
                value={key}
                placeholder={saved?.hasKey ? t("aiOwnKeyKept") : "sk-..."}
                onChange={(e) => setKey(e.target.value)}
                data-testid="ai-own-key"
              />
              {preset?.keyUrl && (
                <span className="panel-note">
                  {t("aiOwnKeyWhere")} <bdi dir="ltr">{preset.keyUrl}</bdi>
                </span>
              )}
            </label>
          )}
          {check.ok && <p className="ai-check ok" data-testid="ai-own-ok">{t("aiOwnWorks")}</p>}
          {check.ok === false && <p className="ai-check bad" data-testid="ai-own-bad">{check.error}</p>}
          <div className="modal-row">
            {saved ? (
              <button className="ghost" onClick={() => api.aiServiceForget().then(p.onState, p.onError)} data-testid="ai-own-forget">
                {t("aiOwnForget")}
              </button>
            ) : (
              <span />
            )}
            <span className="ai-own-actions">
              <button className="soft" onClick={test} disabled={!!need || check.busy} data-testid="ai-own-test">
                {check.busy ? t("aiOwnTesting") : t("aiOwnTest")}
              </button>
              <button className="primary" onClick={save} disabled={!!need} data-testid="ai-own-save">
                {t("aiOwnSave")}
              </button>
            </span>
          </div>
          {need && <p className="panel-note">{t(need === "address" ? "aiNeedAddress" : need === "model" ? "aiNeedModel" : "aiNeedKey")}</p>}
        </div>
      )}
    </div>
  );
}
