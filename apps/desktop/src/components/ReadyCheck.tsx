import { type CSSProperties, useContext, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, checksApi } from "../api";
import { LangContext, useT, type Key } from "../i18n";
import { num } from "../adsMath";
import { creditText, creditsNeeded, fixesCurrent, licenceItem, readyCheckOff, setReadyCheckOff, shareAlikeItem, sortItems, stockUsed } from "../checkMath";
import type { LibraryItem, PostItem, PostReport, Snapshot, Time } from "../types";
import { CheckIcon } from "./Icons";

/**
 * Ready to post: a checklist shown beside the preview before export. Each
 * line passes or says what to look at, most with a one-click fix (one undo
 * step). It is advice: Export is always there.
 */
export function ReadyCheckPanel(p: {
  snap: Snapshot;
  /** The export's "Where is it going?" choice. */
  whereTo: string;
  onSnap: (s: Snapshot) => void;
  onSeek: (t: Time) => void;
  onReport: (r: PostReport | null) => void;
  onExport: () => void;
  onClose: () => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const { lang } = useContext(LangContext);
  const [report, setReport] = useState<PostReport | null>(null);
  // The version of the video (as this window knows it) the report was asked for.
  const [checkedAt, setCheckedAt] = useState(-1);
  const [progress, setProgress] = useState(0);
  const [library, setLibrary] = useState<LibraryItem[]>([]);
  const [off, setOff] = useState(() => readyCheckOff(p.snap.projectPath));
  const [copied, setCopied] = useState(false);
  const onReport = useRef(p.onReport);
  onReport.current = p.onReport;

  useEffect(() => {
    let live = true;
    api.library().then((l) => live && setLibrary(l.items), () => {});
    const un = listen<number>("post-check-progress", (e) => setProgress(e.payload));
    return () => {
      live = false;
      un.then((f) => f());
    };
  }, []);

  // Checked again shortly after each change (a fix, or an edit meanwhile).
  useEffect(() => {
    let live = true;
    const asked = p.snap.revision;
    const id = window.setTimeout(() => {
      checksApi.postCheck(p.whereTo).then(
        (r) => {
          if (!live) return;
          setReport(r);
          setCheckedAt(asked);
          onReport.current(r);
        },
        (e) => live && !String(e).includes("stopped") && p.onError(e),
      );
    }, 250);
    return () => {
      live = false;
      window.clearTimeout(id);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.snap.revision, p.whereTo]);
  useEffect(() => () => onReport.current(null), []);

  const sa = shareAlikeItem(p.snap.timeline);
  const items = report ? sortItems([...report.items, licenceItem(p.snap.timeline, library), ...(sa ? [sa] : [])]) : [];
  // Fixes are worked out from the checked version: after an edit they wait
  // for the check to catch up, so they never put older words back.
  const current = report !== null && fixesCurrent(checkedAt, p.snap.revision);
  const warnings = items.filter((i) => !i.ok).length;

  async function fix(item: PostItem) {
    try {
      if (item.code === "licences") {
        await navigator.clipboard?.writeText(creditText(creditsNeeded(p.snap.timeline, library), lang, stockUsed(p.snap.timeline)));
        setCopied(true);
        return;
      }
      // The engine refuses too when the project changed since the check (report.revision).
      if (item.fix && report && fixesCurrent(checkedAt, p.snap.revision)) p.onSnap(await checksApi.executeAll(item.fix.label, item.fix.commands, report.revision));
    } catch (e) {
      // Changed meanwhile: the check runs again by itself.
      if (!String(e).includes("checks:stale")) p.onError(e);
    }
  }

  function text(i: PostItem): string {
    const key = `ready_${i.code}_${i.reason}` as Key;
    let v: string | number = i.value ?? "";
    if (i.code === "length" && i.reason === "videoLong" && i.value) v = Math.round(i.value / 60);
    if (typeof v === "number") v = v < 0 ? `−${num(lang, -v)}` : num(lang, v);
    // The example keeps its own direction inside the sentence.
    return t(key, { n: num(lang, i.count), v, sample: i.sample ? `\u2068${i.sample}\u2069` : "" });
  }

  return (
    <aside className="side-panel ready-panel" data-testid="ready-check" aria-label={t("readyTitle")}>
      <div className="panel-head">
        <span className="panel-title icon-text">
          <CheckIcon />
          {t("readyTitle")}
        </span>
        <button className="ghost icon-only" onClick={p.onClose} title={t("close")} aria-label={t("close")}>
          ✕
        </button>
      </div>
      <div className="panel-body">
        <p className="panel-note">{t("readyIntro")}</p>
        {!report && (
          <div className="progress" aria-label={t("readyChecking", { pct: num(lang, Math.round(progress * 100)) })}>
            <div className="progress-bar" style={{ width: `${Math.round(progress * 100)}%` }} />
          </div>
        )}
        {report && (
          <p className={warnings ? "ready-sum" : "ready-sum ok"} data-testid="ready-summary">
            {warnings ? t("readyWarnCount", { n: num(lang, warnings) }) : t("readyAllGood")}
          </p>
        )}
        <ul className="ready-list">
          {items.map((i) => (
            <li key={i.code} className={i.ok ? "ready-item ok" : "ready-item warn"} data-testid="ready-item" data-code={i.code} data-ok={i.ok ? "yes" : "no"}>
              <span className="ready-mark" aria-hidden>
                {i.ok ? "✓" : "!"}
              </span>
              <div className="grow">
                <div className="ready-text" dir="auto">
                  {text(i)}
                </div>
                {i.code === "licences" && !i.ok && (
                  <ul className="ready-credits">
                    {creditText(creditsNeeded(p.snap.timeline, library), lang, stockUsed(p.snap.timeline))
                      .split("\n")
                      .filter(Boolean)
                      .map((line) => (
                        <li key={line} dir="auto" data-testid="ready-credit">
                          <bdi>{line}</bdi>
                        </li>
                      ))}
                  </ul>
                )}
                {!i.ok && (
                  <div className="ready-actions">
                    {(i.fix || i.code === "licences") && (
                      <button className="soft" onClick={() => fix(i)} disabled={i.code !== "licences" && !current} data-testid="ready-fix">
                        {i.code === "licences" && copied ? t("readyCopied") : t(`readyFix_${i.code}` as Key)}
                      </button>
                    )}
                    {i.at !== null && (
                      <button className="ghost" onClick={() => p.onSeek(i.at as Time)} data-testid="ready-show">
                        {t("readyShow")}
                      </button>
                    )}
                  </div>
                )}
              </div>
            </li>
          ))}
        </ul>
      </div>
      <div className="ready-foot">
        <label className="switch">
          <input
            type="checkbox"
            checked={off}
            onChange={(e) => {
              setOff(e.target.checked);
              setReadyCheckOff(p.snap.projectPath, e.target.checked);
            }}
            data-testid="ready-dont-show"
          />
          <span>{t("readyDontShow")}</span>
        </label>
        <button className="primary" onClick={p.onExport} data-testid="ready-export">
          {warnings ? t("readyExportAnyway") : t("readyExport")}
        </button>
      </div>
    </aside>
  );
}

/** The safe area over the preview: the parts the app's buttons and caption
 * cover are shaded, the rest outlined. */
export function SafeAreaOverlay(p: { rect: { left: number; top: number; width: number; height: number }; safe: [number, number, number, number] }) {
  const [x, y, w, h] = p.safe;
  const r = p.rect;
  const box = { left: r.left + x * r.width, top: r.top + y * r.height, width: w * r.width, height: h * r.height };
  const shade = (s: CSSProperties) => <div className="safe-shade" style={s} />;
  return (
    <div className="safe-area" aria-hidden data-testid="safe-area">
      {shade({ left: r.left, top: r.top, width: r.width, height: box.top - r.top })}
      {shade({ left: r.left, top: box.top + box.height, width: r.width, height: r.top + r.height - box.top - box.height })}
      {shade({ left: r.left, top: box.top, width: box.left - r.left, height: box.height })}
      {shade({ left: box.left + box.width, top: box.top, width: r.left + r.width - box.left - box.width, height: box.height })}
      <div className="safe-box" style={box} />
    </div>
  );
}

/** Fetches the safe area for the current place and frame. */
export function useSafeArea(on: boolean, whereTo: string, width: number, height: number, fromReport: [number, number, number, number] | null | undefined) {
  const [safe, setSafe] = useState<[number, number, number, number] | null>(null);
  useEffect(() => {
    if (!on || fromReport !== undefined) return;
    let live = true;
    checksApi.safeArea(whereTo, width, height).then((s) => live && setSafe(s), () => {});
    return () => {
      live = false;
    };
  }, [on, whereTo, width, height, fromReport]);
  return fromReport !== undefined ? fromReport : safe;
}
