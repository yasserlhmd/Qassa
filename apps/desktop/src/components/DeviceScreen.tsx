import { useEffect, useState } from "react";
import { api, type DeviceView, type Level } from "../api";
import { useT, type Key } from "../i18n";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

const LEVEL: Record<Level, { label: Key; cls: string }> = {
  fast: { label: "devFast", cls: "fast" },
  slower: { label: "devSlower", cls: "slower" },
  lighter: { label: "devLighter", cls: "lighter" },
  notHere: { label: "devNotHere", cls: "not-here" },
};

const FEATURE: Record<string, Key> = {
  export: "devExport",
  preview4k: "devPreview4k",
  captions: "devCaptions",
  shorts: "devShorts",
  background: "devBackground",
  voice: "devVoice",
  steady: "devSteady",
  translate: "devTranslate",
  readAloud: "devReadAloud",
  yourVoice: "devYourVoice",
  presenter: "devPresenter",
};

const TIP: Record<string, Key> = { plugIn: "devTipPlugIn", nvidiaDriver: "devTipNvidia", freeMemory: "devTipMemory", lowDisk: "devTipDisk" };

const COMING = ["yourVoice"];

/** Why a feature is slower or missing here, and the way out. */
function reason(feature: string, level: Level, phone = false): Key | null {
  // On a phone the way out is a paired computer, or the person's own AI key.
  if (phone && level === "notHere") return feature === "shorts" || feature === "translate" ? "devWhyPhoneKey" : "devWhyPhone";
  // Not made yet: say what it will need, without telling anyone to buy a computer.
  if (COMING.includes(feature)) return level === "fast" ? null : "devWhyComing";
  // v1.10: the presenter needs a graphics card PyTorch can use.
  if (feature === "presenter") return level === "notHere" ? "devWhyPresenter" : level === "slower" ? "devWhyPresenterSlow" : null;
  if (level === "notHere") return "devWhyMemory";
  if (level === "lighter") return "devWhyLighter";
  if (level === "slower") return feature === "export" ? "devWhyExport" : "devWhySlower";
  return null;
}

/** "What this device can do": one verdict, a row per feature, true tips,
 * and the details behind it. Measured once on this device; nothing is sent. */
export function DeviceScreen(p: { onClose: () => void; onError: (e: unknown) => void; onModels?: () => void }) {
  const t = useT();
  const [view, setView] = useState<DeviceView | null>(null);
  const [busy, setBusy] = useState(true);
  const { onError } = p;
  const load = (again: boolean) => {
    setBusy(true);
    api
      .deviceProfile(again)
      .then(setView, onError)
      .finally(() => setBusy(false));
  };
  useEffect(() => {
    load(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const f = view?.profile.facts;
  // A phone: no presenter row (voice only), and its own verdict.
  const phone = f?.os === "android" || f?.os === "ios";
  const details = f
    ? [
        `${t("devCpu")}: ${f.cpu} (${f.cores})`,
        `${t("devMemory")}: ${Math.round(f.memoryGb)} GB`,
        ...f.gpus.map((g) => `${t("devGpu")}: ${g.name}${g.memoryGb ? ` (${g.memoryGb.toFixed(0)} GB)` : ""}`),
        `${t("devEncoder")}: ${view!.profile.encoder}`,
        `${t("devSpeed")}: ${Math.round(view!.profile.speed.encodeFps)} / ${Math.round(view!.profile.speed.decodeFps)} fps (1080p)`,
        ...(view!.profile.failed.length ? [`${t("devSafeMode")}: ${view!.profile.failed.join(", ")}`] : []),
        `${t("devMeasured")}: ${new Date(view!.profile.madeAt * 1000).toLocaleString()}`,
      ]
    : [];
  return (
    <div className="modal-backdrop" onClick={p.onClose}>
      <div className="modal device-modal" onClick={(e) => e.stopPropagation()} data-testid="device-screen" role="dialog" aria-label={t("devTitle")}>
        <div className="modal-title">{t("devTitle")}</div>
        {!view && <p className="panel-note">{t("devMeasuring")}</p>}
        {view && (
          <>
            <p className="device-verdict" data-testid="device-verdict" data-tier={view.tier}>
              {t(phone ? "devVerdictPhone" : view.weak === 0 ? "devVerdictAll" : "devVerdictSome", { tier: t(`devTier_${view.tier}` as Key) })}
            </p>
            <ul className="device-rows">
              {view.verdicts.filter((v) => !(phone && v.feature === "presenter")).map((v) => {
                const why = reason(v.feature, v.level, phone);
                return (
                  <li key={v.feature} data-feature={v.feature} data-level={v.level}>
                    <span className="device-name">{t(FEATURE[v.feature] ?? "devExport")}</span>
                    <span className={`device-chip ${LEVEL[v.level].cls}`}>{t(LEVEL[v.level].label)}</span>
                    {v.minutesPer10 !== null && v.level !== "notHere" && <span className="device-time">{t("devMinutes", { n: v.minutesPer10 })}</span>}
                    {why && <span className="device-why">{t(why)}</span>}
                  </li>
                );
              })}
            </ul>
            {view.tips.length > 0 && (
              <div className="device-tips">
                <div className="field-label strong">{t("devTips")}</div>
                {view.tips.map((tip) => (
                  <p key={tip} className="panel-note" data-tip-id={tip}>
                    {t(TIP[tip] ?? "devTipMemory")}
                  </p>
                ))}
              </div>
            )}
            <details className="device-details">
              <summary>{t("devDetails")}</summary>
              <ul>
                {details.map((d) => (
                  <li key={d}>
                    <bdi>{d}</bdi>
                  </li>
                ))}
              </ul>
            </details>
          </>
        )}
        <CrashLog onError={onError} />
        <div className="modal-row">
          <span className="device-actions">
            <button className="soft" disabled={busy} onClick={() => load(true)} data-testid="device-again">
              {busy ? t("devMeasuring") : t("devTestAgain")}
            </button>
            {p.onModels && (
              <button className="soft" onClick={p.onModels} data-testid="device-models">
                {t("devUseInstead")}
              </button>
            )}
            <button className="ghost" disabled={busy || !view} onClick={() => api.deviceReset().then(setView, onError)} data-testid="device-reset">
              {t("devReset")}
            </button>
          </span>
          <button className="primary" onClick={p.onClose} data-testid="device-done">
            {t("close")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** "Show crash log": shows the crash log in its folder, or says nothing has crashed. */
function CrashLog(p: { onError: (e: unknown) => void }) {
  const t = useT();
  // undefined: still asking; null: no crashes recorded.
  const [log, setLog] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    api.crashLog().then(setLog, () => setLog(null));
  }, []);
  if (log === undefined) return null;
  return (
    <div className="crash-log" data-testid="crash-log">
      {log ? (
        <button className="link desktop-only" onClick={() => revealItemInDir(log).catch(p.onError)} title={t("crashLogHint")} data-testid="crash-log-show">
          {t("crashLogShow")}
        </button>
      ) : (
        <span className="panel-note" title={t("crashLogHint")} data-testid="crash-log-none">
          {t("crashLogNone")}
        </span>
      )}
    </div>
  );
}
