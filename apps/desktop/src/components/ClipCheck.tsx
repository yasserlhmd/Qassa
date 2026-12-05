import { useContext, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, checksApi } from "../api";
import { LangContext, useT, type Key } from "../i18n";
import { num } from "../adsMath";
import { CLIP_FIX_TURN_LABEL, clipFixCommands, clipsOf, uncheckedVideos } from "../checkMath";
import type { ClipFix, ClipIssue, ClipReport, Id, Snapshot } from "../types";

/** A check asked for from the More menu: these files (all when empty). */
export interface ClipCheckAsk { assets: Id[]; n: number }

/**
 * The clip check: when video files come in (or when asked), a quick look
 * finds clips that are too dark, shaky, sideways, too quiet, distorted or
 * with a face cut off. A small card lists them with a one-click fix each;
 * it never blocks and goes away with ✕.
 */
export function ClipCheckCard(p: { snap: Snapshot; ask: ClipCheckAsk | null; onSnap: (s: Snapshot) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const { lang } = useContext(LangContext);
  const tl = p.snap.timeline;
  const [reports, setReports] = useState<ClipReport[]>([]);
  const [progress, setProgress] = useState<number | null>(null);
  const [open, setOpen] = useState(false);
  const [done, setDone] = useState<ReadonlySet<string>>(new Set());
  const [allGood, setAllGood] = useState(false);
  const known = useRef<Set<Id>>(new Set());
  const project = useRef<string | null | undefined>(undefined);
  const inFlight = useRef<Id[]>([]);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);

  useEffect(() => {
    const un = listen<{ progress: number }>("clip-check-progress", (e) => setProgress(e.payload.progress));
    return () => {
      un.then((f) => f());
    };
  }, []);

  async function check(ids: Id[], asked: boolean) {
    const all = [...new Set([...inFlight.current, ...ids])];
    inFlight.current = all;
    setOpen(true);
    setAllGood(false);
    setProgress(0);
    try {
      const found = await checksApi.clipCheck(all);
      if (!live.current) return;
      inFlight.current = [];
      setProgress(null);
      setReports((old) => [...old.filter((r) => !found.some((f) => f.asset === r.asset)), ...found]);
      const bad = found.some((r) => r.issues.length > 0);
      if (!bad) {
        setAllGood(asked || found.length > 0);
        if (!asked) setOpen(false);
      }
    } catch (e) {
      // A newer check took over (it checks these files too).
      if (String(e).includes("stopped")) return;
      setProgress(null);
      p.onError(e);
    }
  }

  // New video files: check them. A project just opened counts its files as
  // known, unless they came in with it (opened from files: undo has them).
  useEffect(() => {
    if (project.current !== p.snap.projectPath) {
      project.current = p.snap.projectPath;
      known.current = new Set(p.snap.canUndo ? [] : Object.keys(tl.assets));
      setReports([]);
      setDone(new Set());
      setOpen(false);
    }
    const fresh = uncheckedVideos(tl, known.current);
    if (fresh.length === 0) return;
    fresh.forEach((id) => known.current.add(id));
    check(fresh, false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.snap.revision, p.snap.projectPath]);

  useEffect(() => {
    if (p.ask) check(p.ask.assets, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.ask?.n]);

  async function fix(asset: Id, issue: ClipIssue, f: ClipFix) {
    const clips = clipsOf(tl, asset);
    try {
      if (f.kind === "brighten") {
        const each = await Promise.all(clips.map((c) => api.autoLook(c)));
        p.onSnap(await api.execute({ command: "setLook", clips, look: null, each }));
      } else if (f.kind === "makeVertical") {
        await api.makeVertical();
      } else {
        const commands = clipFixCommands(f, clips, tl);
        if (commands.length === 0) return;
        // Several clips turned are still one undo step.
        p.onSnap(commands.length === 1 ? await api.execute(commands[0]) : await checksApi.executeAll(CLIP_FIX_TURN_LABEL, commands));
        if (f.kind === "steady") api.prepareSteady().catch(p.onError);
      }
      setDone((d) => new Set(d).add(`${asset}:${issue.code}`));
    } catch (e) {
      p.onError(e);
    }
  }

  const shown = reports.filter((r) => r.issues.length > 0 && tl.assets[r.asset]);
  if (!open || (progress === null && shown.length === 0 && !allGood)) return null;
  const tall = tl.settings.height > tl.settings.width;
  const issueText = (i: ClipIssue): Key => {
    if (i.code === "shape") return tall ? "clipIssue_shapeWide" : "clipIssue_shapeTall";
    if (i.code === "dark" && i.filmAgain) return "clipIssue_darkAgain";
    if (i.code === "quiet" && i.filmAgain) return "clipIssue_quietAgain";
    return `clipIssue_${i.code}` as Key;
  };
  const fixText = (f: ClipFix): Key => (f.kind === "makeVertical" ? (tall ? "clipFix_fill" : "clipFix_vertical") : (`clipFix_${f.kind}` as Key));

  return (
    <section className="clip-check" role="status" aria-label={t("clipCheckTitle")} data-testid="clip-check">
      <div className="clip-check-head">
        <strong>{t("clipCheckTitle")}</strong>
        <button className="ghost icon-only" onClick={() => setOpen(false)} aria-label={t("close")} title={t("close")} data-testid="clip-check-close">
          ✕
        </button>
      </div>
      {progress !== null && <p className="panel-note">{t("clipChecking", { pct: num(lang, Math.round(progress * 100)) })}</p>}
      {progress === null && shown.length === 0 && allGood && (
        <p className="panel-note ok" data-testid="clip-check-good">
          {t("clipCheckAllGood")}
        </p>
      )}
      <div className="clip-check-list">
        {shown.map((r) => (
          <div key={r.asset} className="clip-check-clip" data-asset={r.asset}>
            <div className="clip-check-name" dir="auto">
              {r.name}
            </div>
            {r.issues.map((i) => {
              const fixed = done.has(`${r.asset}:${i.code}`);
              return (
                <div key={i.code} className="clip-check-issue" data-testid="clip-issue" data-code={i.code}>
                  <span className="grow">
                    {t(issueText(i))}
                    {i.filmAgain && <span className="ad-badge check clip-again">{t("clipFilmAgain")}</span>}
                  </span>
                  {i.fix &&
                    (fixed ? (
                      <span className="clip-fixed">✓ {t("clipFixed")}</span>
                    ) : (
                      <button className="soft clip-fix" onClick={() => fix(r.asset, i, i.fix as ClipFix)} data-testid="clip-fix" data-fix={i.fix.kind}>
                        {t(fixText(i.fix))}
                      </button>
                    ))}
                </div>
              );
            })}
            {r.noFaces && <p className="panel-note">{t("clipNoFaces")}</p>}
          </div>
        ))}
      </div>
    </section>
  );
}
