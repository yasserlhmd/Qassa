import { useEffect, useState } from "react";
import { scriptApi, type ScriptLine, type ScriptTake } from "../api";
import { useLang, useT } from "../i18n";
import { fileName, type Snapshot } from "../types";
import { num } from "../adsMath";
import { keepScript, pastedScript, problemLines, refilm } from "../scriptMath";
import { Prompter } from "./Prompter";

/** Error codes from the script commands ("script:<code>"), in words. */
const ERRORS = { noScript: "scriptErrNoScript", noWords: "scriptErrNoWords", changed: "scriptErrChanged", notOnTimeline: "scriptErrPlace", takeOpen: "scriptErrTake", takeSound: "scriptErrTake", gone: "scriptErrPlace", noLines: "scriptErrNoLines" } as const;

/** "Match my script": captions in the script's words, the lines that were
 * skipped or unclear, and a new take of just those lines put in place. */
export function ScriptCheck(p: { snap: Snapshot; onSnap: (s: Snapshot) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const { lang } = useLang();
  const { onError: showError, onSnap } = p;
  const [takes, setTakes] = useState<ScriptTake[]>([]);
  const [asset, setAsset] = useState<string | null>(null);
  const [script, setScript] = useState("");
  const [lines, setLines] = useState<ScriptLine[] | null>(null);
  const [picked, setPicked] = useState<number[]>([]);
  const [filming, setFilming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [spliced, setSpliced] = useState(false);

  const onError = (e: unknown) => {
    const m = /^script:(\w+)/.exec(String(e));
    const key = m ? ERRORS[m[1] as keyof typeof ERRORS] : undefined;
    showError(key ? t(key) : e);
  };

  useEffect(() => {
    let live = true;
    scriptApi.takes().then((all) => {
      if (!live) return;
      const withWords = all.filter((x) => x.hasWords);
      setTakes(withWords);
      setAsset((a) => (a && withWords.some((x) => x.asset === a) ? a : (withWords.find((x) => x.script) ?? withWords[0])?.asset ?? null));
    }, showError);
    return () => {
      live = false;
    };
  }, [p.snap.revision, showError]);

  const take = takes.find((x) => x.asset === asset) ?? null;
  // The teleprompter's script for this take, else one pasted for it before.
  useEffect(() => {
    if (!take) return;
    setScript(take.script ?? pastedScript(take.path));
    setLines(null);
    setSpliced(false);
  }, [take?.asset, take?.script, take?.path]); // eslint-disable-line react-hooks/exhaustive-deps

  if (takes.length === 0) return null;
  const problems = lines ? problemLines(lines) : [];

  async function apply() {
    if (!take || !script.trim()) return;
    setBusy(true);
    try {
      if (!take.script) keepScript(take.path, script);
      const r = await scriptApi.captions(take.asset, script);
      setLines(r.lines);
      setPicked(problemLines(r.lines).map((l) => l.index));
      setSpliced(false);
      onSnap(r.snap);
    } catch (e) {
      onError(e);
    } finally {
      setBusy(false);
    }
  }

  async function putIn(path: string) {
    if (!take || !lines) return;
    setFilming(false);
    setBusy(true);
    try {
      onSnap(await scriptApi.splice(take.asset, refilm(lines, picked).splice, path));
      setLines(null);
      setSpliced(true);
    } catch (e) {
      onError(e);
    } finally {
      setBusy(false);
    }
  }

  return (
    <details className="script-check" data-testid="script-check" open={Boolean(take?.script)}>
      <summary>{t("scriptMatch")}</summary>
      <p className="panel-note">{t("scriptMatchIntro")}</p>
      {takes.length > 1 && (
        <select className="mini-select" value={asset ?? ""} onChange={(e) => setAsset(e.target.value)} aria-label={t("scriptWhichTake")} data-testid="script-take">
          {takes.map((x) => (
            <option key={x.asset} value={x.asset}>
              {fileName(x.path)}
            </option>
          ))}
        </select>
      )}
      {take?.script && <p className="panel-note ok">{t("scriptFromPrompter")}</p>}
      <textarea
        className="text-input script-text"
        dir="auto"
        rows={4}
        value={script}
        onChange={(e) => setScript(e.target.value)}
        placeholder={t("scriptPaste")}
        aria-label={t("scriptPaste")}
        data-testid="script-text"
      />
      <button className="soft" onClick={apply} disabled={busy || !script.trim()} data-testid="script-apply">
        {t("scriptUse")}
      </button>
      {spliced && (
        <p className="panel-note ok" data-testid="script-spliced">
          {t("scriptSpliced")}
        </p>
      )}
      {lines && problems.length === 0 && (
        <p className="panel-note ok" data-testid="script-all-good">
          {t("scriptAllGood")}
        </p>
      )}
      {problems.length > 0 && (
        <>
          <p className="panel-note warn" data-testid="script-problems">
            {t(problems.length === 1 ? "scriptProblemsOne" : "scriptProblems", { n: num(lang, problems.length) })}
          </p>
          <ul className="script-lines">
            {problems.map((l) => {
              const on = picked.includes(l.index);
              return (
                <li key={l.index} data-testid="script-line" data-status={l.status}>
                  <label className="ad-check-row">
                    <input type="checkbox" checked={on} onChange={() => setPicked((x) => (on ? x.filter((i) => i !== l.index) : [...x, l.index]))} />
                    <span className={`ad-badge ${l.status === "skipped" ? "must" : "check"}`}>{t(l.status === "skipped" ? "scriptSkipped" : "scriptUnclear")}</span>
                    <bdi dir="auto" className="grow">
                      {l.text}
                    </bdi>
                  </label>
                </li>
              );
            })}
          </ul>
          <button className="primary" onClick={() => setFilming(true)} disabled={picked.length === 0 || busy} data-testid="script-refilm">
            {t("scriptRefilm", { n: num(lang, picked.length) })}
          </button>
          <p className="panel-note">{t("scriptRefilmNote")}</p>
        </>
      )}
      {filming && lines && (
        <Prompter
          title={t("scriptRefilmTitle", { n: num(lang, picked.length) })}
          script={refilm(lines, picked).script}
          onClose={() => setFilming(false)}
          onError={onError}
          onSaved={(path) => void putIn(path)}
        />
      )}
    </details>
  );
}
