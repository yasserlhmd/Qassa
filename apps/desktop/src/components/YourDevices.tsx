import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type SyncDevice, type SyncView } from "../api";
import { ago, useLang, useT, type Key } from "../i18n";
import { deviceState, percent, readCode } from "../syncMath";
import { codeFromScan, isIos, isPhone } from "../platform";

const STATE: Record<ReturnType<typeof deviceState>, { label: Key; cls: string }> = {
  me: { label: "syncThisDevice", cls: "lighter" },
  synced: { label: "syncUpToDate", cls: "fast" },
  offline: { label: "syncNotReachable", cls: "not-here" },
  never: { label: "syncWaiting", cls: "slower" },
};

const OS: Record<string, Key> = { linux: "syncOsLinux", windows: "syncOsWindows", macos: "syncOsMac", android: "syncOsAndroid", ios: "syncOsIos" };

/** Keeps the status fresh while a screen shows it. */
export function useSyncStatus(): SyncView | null {
  const [view, setView] = useState<SyncView | null>(null);
  useEffect(() => {
    let live = true;
    const load = () => api.syncStatus().then((v) => live && setView(v), () => {});
    load();
    const timer = window.setInterval(load, 3000);
    const off = listen("sync-status", load);
    return () => {
      live = false;
      window.clearInterval(timer);
      off.then((f) => f());
    };
  }, []);
  return view;
}

/** "Your devices": pair a computer or phone with a nine-digit code, then
 * the brand kit, settings and videos stay the same on all of them. Devices
 * talk to each other directly or through an encrypted relay; nothing is
 * kept on a server. */
export function YourDevices(p: { onClose: () => void; onError: (e: unknown) => void }) {
  const t = useT();
  const { lang } = useLang();
  const view = useSyncStatus();
  const [typing, setTyping] = useState(false);
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [joined, setJoined] = useState<string | null>(null);
  // The device a scanned or typed code reached, waiting for "Join".
  const [asking, setAsking] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const { onError } = p;
  const phone = isPhone();
  const ios = isIos();

  const invite = useCallback(() => {
    setBusy(true);
    api
      .syncInvite()
      .catch(onError)
      .finally(() => setBusy(false));
  }, [onError]);

  async function join(scanned?: string) {
    const c = scanned ?? readCode(code);
    if (!c) return;
    setBusy(true);
    try {
      setAsking(await api.syncJoin(c));
      setTyping(false);
      setCode("");
    } catch (e) {
      onError(e);
    } finally {
      setBusy(false);
    }
  }

  /** "Join <name>?" answered: nothing is copied before a yes. */
  async function finish(yes: boolean) {
    setAsking(null);
    try {
      const name = await api.syncJoinFinish(yes);
      if (yes) setJoined(name);
    } catch (e) {
      onError(e);
    }
  }

  // A phone scans the code the computer shows (the barcode scanner plugin
  // exists only in the phone build, so it is loaded only here).
  async function scanCode() {
    try {
      const bs = await import("@tauri-apps/plugin-barcode-scanner");
      let perm = await bs.checkPermissions();
      if (perm !== "granted") perm = await bs.requestPermissions();
      if (perm !== "granted") {
        onError(t("syncScanNoCamera"));
        setTyping(true);
        return;
      }
      const found = await bs.scan({ formats: [bs.Format.QRCode], windowed: false });
      const c = codeFromScan(found.content);
      if (!c) {
        onError(t("syncScanBad"));
        setTyping(true);
        return;
      }
      await join(c);
    } catch {
      // No camera scanner on this phone (no Google Play services, or it
      // failed): typing the nine digits always works.
      onError(t("syncScanFailed"));
      setTyping(true);
    }
  }

  function close() {
    if (view?.invite) api.syncCancelInvite().catch(() => {});
    if (asking) api.syncJoinFinish(false).catch(() => {});
    p.onClose();
  }

  const others = view?.devices.filter((d) => !d.me) ?? [];
  const paired = !!view?.enabled && others.length > 0;
  const progress = view ? percent(view.got, view.toGet) : null;
  const allSynced = others.every((d) => deviceState(d) === "synced");

  const row = (d: SyncDevice) => {
    const s = deviceState(d);
    return (
      <li key={d.id} data-device={d.me ? "me" : "other"} data-state={s}>
        <span className="device-name">
          <bdi>{d.name}</bdi>
          <span className="sync-platform"> · {OS[d.platform] ? t(OS[d.platform]) : d.platform}</span>
        </span>
        <span className={`device-chip ${STATE[s].cls}`}>{t(STATE[s].label)}</span>
        {!d.me && d.lastSync && <span className="device-time">{t("syncLast", { when: ago(lang, d.lastSync) })}</span>}
        {!d.me && (
          <span className="sync-remove">
            {removing === d.id ? (
              <>
                <button className="danger" onClick={() => api.syncRemove(d.id).then(() => setRemoving(null), onError)} data-testid="sync-remove-yes">
                  {t("syncRemoveYes")}
                </button>
                <button className="ghost" onClick={() => setRemoving(null)}>
                  {t("cancel")}
                </button>
              </>
            ) : (
              <button className="ghost" onClick={() => setRemoving(d.id)} data-testid="sync-remove">
                {t("syncRemove")}
              </button>
            )}
          </span>
        )}
      </li>
    );
  };

  return (
    <div className="modal-backdrop" onClick={close}>
      <div className="modal device-modal sync-modal" onClick={(e) => e.stopPropagation()} data-testid="your-devices" role="dialog" aria-label={t("syncTitle")}>
        <div className="modal-title">{t("syncTitle")}</div>
        {!view && <p className="panel-note">{t("syncStarting")}</p>}

        {asking && (
          <div className="sync-confirm" role="alertdialog" aria-label={t("syncConfirmTitle", { name: asking })} data-testid="sync-confirm">
            <p className="sync-lead">
              <strong>{t("syncConfirmTitle", { name: asking })}</strong>
            </p>
            <p>{t("syncConfirmWhat", { name: asking })}</p>
            <p className="panel-note">{t("syncConfirmOwn")}</p>
            <div className="modal-row">
              <button className="ghost" onClick={() => finish(false)} data-testid="sync-confirm-no">
                {t("cancel")}
              </button>
              <button className="primary" onClick={() => finish(true)} data-testid="sync-confirm-yes">
                {t("syncJoin")}
              </button>
            </div>
          </div>
        )}

        {view && !paired && !view.invite && !typing && !asking && (
          <>
            <p className="sync-lead">{t("syncLead")}</p>
            <div className="sync-choices">
              {phone && (
                <button className="sync-choice" disabled={busy} onClick={scanCode} data-testid="sync-scan">
                  <span className="sync-choice-title">{t("syncScan")}</span>
                  <span className="sync-choice-hint">{t("syncScanHint")}</span>
                </button>
              )}
              <button className="sync-choice" disabled={busy} onClick={invite} data-testid="sync-add">
                <span className="sync-choice-title">{t("syncAdd")}</span>
                <span className="sync-choice-hint">{t("syncAddHint")}</span>
              </button>
              <button className="sync-choice" onClick={() => setTyping(true)} data-testid="sync-have-code">
                <span className="sync-choice-title">{t("syncHaveCode")}</span>
                <span className="sync-choice-hint">{t("syncHaveCodeHint")}</span>
              </button>
            </div>
          </>
        )}

        {view?.invite && (
          <div className="sync-invite" data-testid="sync-invite">
            {!phone && view.invite.qr && (
              <>
                <p>{t("syncShowQr")}</p>
                <img className="sync-qr" width={200} height={200} src={`data:image/svg+xml;utf8,${encodeURIComponent(view.invite.qr)}`} alt={view.invite.code} data-testid="sync-qr" />
              </>
            )}
            <p>{!phone && view.invite.qr ? t("syncOrType") : t("syncShowCode")}</p>
            <bdi dir="ltr" className="sync-code" data-testid="sync-code">
              {view.invite.code}
            </bdi>
            <p className="panel-note">{t("syncCodeLeft", { n: Math.max(1, Math.ceil(view.invite.secondsLeft / 60)) })}</p>
            <button className="ghost" onClick={() => api.syncCancelInvite().catch(onError)}>
              {t("cancel")}
            </button>
          </div>
        )}

        {typing && !view?.invite && !asking && (
          <div className="sync-type">
            <p>{t("syncTypeCode")}</p>
            <input
              className="sync-code-input"
              dir="ltr"
              inputMode="numeric"
              autoFocus
              value={code}
              placeholder="123 456 789"
              onChange={(e) => setCode(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && join()}
              aria-label={t("syncHaveCode")}
              data-testid="sync-code-input"
            />
            {busy && <p className="panel-note">{t("syncLooking")}</p>}
            <div className="modal-row">
              <button className="ghost" onClick={() => setTyping(false)}>
                {t("cancel")}
              </button>
              <button className="primary" disabled={busy || !readCode(code)} onClick={() => join()} data-testid="sync-join">
                {t("syncJoin")}
              </button>
            </div>
          </div>
        )}

        {joined && <p className="sync-done" role="status">{t("syncJoined", { name: joined })}</p>}

        {view && paired && !view.invite && !typing && (
          <>
            <p className="sync-lead">{view.syncing ? (progress !== null ? t("syncGetting", { n: progress }) : t("syncSyncing")) : allSynced ? t("syncPairedLead") : t("syncPairedLeadWaiting")}</p>
            <ul className="device-rows sync-rows" data-testid="sync-devices">
              {view.devices.map(row)}
            </ul>
            <div className="sync-what">
              <div className="field-label strong">{t("syncWhat")}</div>
              <p className="panel-note">{t("syncWhatList")}</p>
            </div>
            <label className="sync-toggle">
              <input type="checkbox" checked={!view.localOnly} onChange={(e) => api.syncSetLocalOnly(!e.target.checked).catch(onError)} data-testid="sync-internet" />
              <span>
                {t("syncInternet")}
                <span className="panel-note block">{t("syncInternetHint")}</span>
              </span>
            </label>
          </>
        )}

        <div className="modal-row">
          <span className="device-actions">
            {paired && !view?.invite && (
              <>
                <button className="soft" onClick={invite} disabled={busy} data-testid="sync-add-more">
                  {t("syncAdd")}
                </button>
                <button className="soft" onClick={() => api.syncNow().catch(onError)} data-testid="sync-now">
                  {t("syncNow")}
                </button>
              </>
            )}
          </span>
          <button className="primary" onClick={close} data-testid="sync-done">
            {t("close")}
          </button>
        </div>
        {/* iOS stops an app's networking soon after it leaves the screen. */}
        {ios && (
          <p className="panel-note sync-ios" data-testid="sync-ios-open">
            {t("syncIosOpen")}
          </p>
        )}
        <p className="panel-note sync-privacy">{t("syncPrivacy")}</p>
      </div>
    </div>
  );
}

/** "<Device> wants to join your devices": shown wherever the person is. */
export function JoinRequest() {
  const t = useT();
  const [asker, setAsker] = useState<string | null>(null);
  useEffect(() => {
    const off = listen<{ name: string }>("sync-join-request", (e) => setAsker(e.payload.name));
    // Answered elsewhere, timed out or cancelled: the question is gone.
    const ended = listen("sync-join-ended", () => setAsker(null));
    return () => {
      off.then((f) => f());
      ended.then((f) => f());
    };
  }, []);
  if (!asker) return null;
  const answer = (allow: boolean) => {
    api.syncAnswer(allow).catch(() => {});
    setAsker(null);
  };
  return (
    <div className="modal-backdrop">
      <div className="modal sync-ask" role="alertdialog" aria-label={t("syncAskTitle")} data-testid="sync-ask">
        <div className="modal-title">{t("syncAskTitle")}</div>
        <p>{t("syncAsk", { name: asker })}</p>
        <div className="modal-row">
          <button className="ghost" onClick={() => answer(false)}>
            {t("syncAskNo")}
          </button>
          <button className="primary" onClick={() => answer(true)} data-testid="sync-allow">
            {t("syncAskYes")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** "This video is open on <device>": asked before opening it here too. */
export function OpenElsewhere(p: { name: string; onOpen: () => void; onCancel: () => void }) {
  const t = useT();
  return (
    <div className="modal-backdrop" onClick={p.onCancel}>
      <div className="modal sync-ask" onClick={(e) => e.stopPropagation()} role="alertdialog" data-testid="sync-open-elsewhere">
        <div className="modal-title">{t("syncOpenTitle", { name: p.name })}</div>
        <p>{t("syncOpenBody")}</p>
        <div className="modal-row">
          <button className="ghost" onClick={p.onCancel}>
            {t("cancel")}
          </button>
          <button className="primary" onClick={p.onOpen} data-testid="sync-open-anyway">
            {t("syncOpenAnyway")}
          </button>
        </div>
      </div>
    </div>
  );
}
