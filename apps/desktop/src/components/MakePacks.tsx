import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { makeApi } from "../api";
import { useT, type Key } from "../i18n";
import { downloadMinutes, eachTime, offeredParts, whyNot, type MakeKind, type MakeState } from "../makeMath";

function size(bytes: number): string {
  return bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`;
}

/**
 * "Make new things" on the AI models screen: the optional AI pack's parts,
 * each off until downloaded. Before a download it says how big it is and
 * about how long the download and each thing take; parts this computer
 * can't run are not offered, with one honest line saying why.
 */
export function MakePacks(p: { onError: (e: unknown) => void }) {
  const t = useT();
  const { onError } = p;
  const [state, setState] = useState<MakeState | null>(null);
  const [busy, setBusy] = useState<{ kind: MakeKind; progress: number } | null>(null);
  const refresh = useCallback(() => makeApi.state().then(setState, onError), [onError]);

  useEffect(() => {
    refresh();
    const a = listen<{ kind: MakeKind; stage: string; progress: number }>("make-progress", (e) => {
      if (e.payload.stage !== "make") setBusy({ kind: e.payload.kind, progress: e.payload.stage === "program" ? e.payload.progress * 0.05 : 0.05 + e.payload.progress * 0.95 });
    });
    const b = listen<{ kind: MakeKind; error: string | null; cancelled: boolean }>("make-installed", (e) => {
      setBusy(null);
      if (e.payload.error) onError(e.payload.error);
      refresh();
    });
    return () => {
      a.then((f) => f());
      b.then((f) => f());
    };
  }, [refresh, onError]);

  async function get(kind: MakeKind) {
    try {
      setBusy({ kind, progress: 0 });
      await makeApi.install(kind);
    } catch (e) {
      setBusy(null);
      onError(e);
    }
  }

  const { shown, hidden } = offeredParts(state);
  return (
    <section className="ai-job" data-testid="make-packs">
      <div className="field-label strong">{t("makeTitle")}</div>
      <p className="panel-note">{t("makeIntro")}</p>
      <div className="ai-choices">
        {shown.map((part) => {
          const going = busy?.kind === part.kind;
          const each = eachTime(part.fit.secondsEach);
          const bytes = part.plan?.downloadBytes ?? part.modelBytes;
          return (
            <div key={part.kind} className={part.installed ? "ai-choice on" : "ai-choice"} data-testid="make-part" data-kind={part.kind} data-installed={part.installed ? "yes" : "no"}>
              <span className="ai-pick static">
                <span className="ai-name">{t(`makePart_${part.kind}` as Key)}</span>
                <span className="ai-note">{t(`makeNote_${part.kind}` as Key)}</span>
                <span className="ai-note">
                  <bdi dir="ltr">{part.model}</bdi> · <bdi dir="ltr">{part.licence}</bdi>
                </span>
              </span>
              <span className="ai-file">
                {part.installed ? (
                  <>
                    {t("makeReady")} · <bdi dir="ltr">{size(part.bytes)}</bdi>
                    <button className="ghost ai-delete" onClick={() => makeApi.remove(part.kind).then(setState, onError)} disabled={!!busy} data-testid="make-remove">
                      {t("makeRemove")}
                    </button>
                  </>
                ) : going ? (
                  <>
                    <span className="make-bar" role="progressbar" aria-valuenow={Math.round(busy.progress * 100)} aria-valuemin={0} aria-valuemax={100}>
                      <span style={{ width: `${Math.round(busy.progress * 100)}%` }} />
                    </span>
                    {t("makeSettingUp", { n: Math.round(busy.progress * 100) })}
                    <button className="ghost ai-delete" onClick={() => makeApi.cancel().catch(onError)} data-testid="make-stop">
                      {t("makeStop")}
                    </button>
                  </>
                ) : (
                  <>
                    <span data-testid="make-size">
                      {t("makeSize", { size: size(bytes), n: downloadMinutes(bytes) })}, {t(each.unit === "seconds" ? "makeEachSeconds" : "makeEachMinutes", { n: each.n })}
                    </span>
                    <button className="soft ai-delete" onClick={() => get(part.kind)} disabled={!!busy} data-testid="make-get">
                      {t("makeGet")}
                    </button>
                  </>
                )}
              </span>
            </div>
          );
        })}
      </div>
      {hidden.length > 0 && (
        <p className="panel-note" data-testid="make-hidden">
          {t("makeHidden", { list: hidden.map((h) => `${t(`makePart_${h.kind}` as Key)} (${t(whyNot(h.problem))})`).join(", ") })}
        </p>
      )}
      <p className="panel-note">{t("makeMarked")}</p>
    </section>
  );
}
