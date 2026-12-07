import { useEffect, useState } from "react";
import { stockApi, type StockState } from "../api";
import { useT } from "../i18n";
import { MoreOptions } from "./MoreOptions";

/** Settings > Free pictures online: off until turned on here. Openverse and
 * Wikimedia Commons need no key; Pexels and Pixabay only with the person's
 * own key, kept in the system keychain like the AI service's key. */
export function StockSettings(p: { onClose: () => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [state, setState] = useState<StockState | null>(null);
  const [keys, setKeys] = useState({ pexels: "", pixabay: "" });
  useEffect(() => {
    stockApi.state().then(setState, p.onError);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function saveKey(site: "pexels" | "pixabay", key: string) {
    try {
      setState(await stockApi.setKey(site, key));
      setKeys((k) => ({ ...k, [site]: "" }));
    } catch (e) {
      p.onError(e);
    }
  }

  return (
    <div className="modal-backdrop" onClick={p.onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()} role="dialog" aria-label={t("stockTitle")} data-testid="stock-settings">
        <div className="modal-title">{t("stockTitle")}</div>
        <p className="panel-note">{t("stockIntro")}</p>
        <label className="check-row">
          <input type="checkbox" checked={!!state?.on} disabled={!state} onChange={(e) => stockApi.set(e.target.checked).then(setState, p.onError)} data-testid="stock-on" />
          <span>{t("stockOn")}</span>
        </label>
        <p className="panel-note">{t("stockRules")}</p>
        <MoreOptions id="stock-keys" hint="stockKeysHint">
          {(["pexels", "pixabay"] as const).map((site) => (
            <div className="ad-q" key={site}>
              <div className="field-label">
                {t(site === "pexels" ? "stockPexels" : "stockPixabay")} {state?.[site] ? `· ${t("stockKeySaved")}` : ""}
              </div>
              <div className="ad-row">
                <input
                  className="text-input grow"
                  type="password"
                  autoComplete="off"
                  value={keys[site]}
                  placeholder={state?.[site] ? "••••••••" : t("stockKeyHint")}
                  onChange={(e) => setKeys((k) => ({ ...k, [site]: e.target.value }))}
                  data-testid={`stock-key-${site}`}
                />
                <button className="soft" onClick={() => saveKey(site, keys[site])} disabled={!keys[site].trim()}>
                  {t("stockSave")}
                </button>
                {state?.[site] && (
                  <button className="ghost" onClick={() => saveKey(site, "")}>
                    {t("stockForget")}
                  </button>
                )}
              </div>
            </div>
          ))}
        </MoreOptions>
        <div className="modal-row">
          <span className="grow" />
          <button className="primary" onClick={p.onClose} data-testid="stock-done">
            {t("stockDone")}
          </button>
        </div>
      </div>
    </div>
  );
}
