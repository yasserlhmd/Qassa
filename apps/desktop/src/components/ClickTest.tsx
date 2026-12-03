import { useContext, useEffect, useRef, useState } from "react";
import { api } from "../api";
import { LangContext, useT } from "../i18n";
import { TASKS, describeTarget, isRight, score, type Click, type ClickResult } from "../clickTest";

/** The first-click test, run over the real editor. A clear layer sits over
 * the app while a task is shown: the click is recorded, not carried out, so
 * every task starts from the same screen. Ctrl+Shift+T starts it. */
export function ClickTest({ onClose }: { onClose: () => void }) {
  const t = useT();
  const { lang } = useContext(LangContext);
  const [step, setStep] = useState(-1); // -1: intro, TASKS.length: results
  const [clicks, setClicks] = useState<Click[]>([]);
  const [saved, setSaved] = useState<string | null>(null);
  const shownAt = useRef(0);
  const layer = useRef<HTMLDivElement>(null);

  useEffect(() => {
    shownAt.current = performance.now();
  }, [step]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const done = step >= TASKS.length;
  useEffect(() => {
    if (!done) return;
    const result: ClickResult = {
      when: new Date().toISOString(),
      lang,
      window: { width: window.innerWidth, height: window.innerHeight },
      clicks,
      score: score(clicks),
    };
    api.saveClickTest(JSON.stringify(result, null, 2)).then(setSaved, () => setSaved(null));
  }, [done, clicks, lang]);

  function record(e: React.PointerEvent) {
    const task = TASKS[step];
    // What is under the clear layer at that point.
    const under = document.elementsFromPoint(e.clientX, e.clientY).find((el) => !layer.current?.contains(el)) ?? null;
    const target = describeTarget(under);
    setClicks((c) => [
      ...c,
      {
        task: task.id,
        target,
        right: isRight(task, target),
        ms: Math.round(performance.now() - shownAt.current),
        x: +(e.clientX / window.innerWidth).toFixed(3),
        y: +(e.clientY / window.innerHeight).toFixed(3),
      },
    ]);
    setStep((s) => s + 1);
  }

  if (step < 0)
    return (
      <div className="modal-backdrop ct-backdrop">
        <div className="modal ct-card" data-testid="click-test">
          <div className="modal-title">{t("ctTitle")}</div>
          <p className="panel-note">{t("ctIntro", { n: TASKS.length })}</p>
          <div className="modal-row">
            <button className="ghost" onClick={onClose}>
              {t("cancel")}
            </button>
            <button className="primary" onClick={() => setStep(0)} data-testid="ct-start">
              {t("ctStart")}
            </button>
          </div>
        </div>
      </div>
    );

  if (done) {
    const right = clicks.filter((c) => c.right).length;
    return (
      <div className="modal-backdrop ct-backdrop">
        <div className="modal ct-card" data-testid="click-test-done">
          <div className="modal-title">{t("ctDone")}</div>
          <p className="ct-score" data-testid="ct-score">
            <bdi dir="ltr">
              {right} / {clicks.length}
            </bdi>{" "}
            {t("ctRightFirst")}
          </p>
          <ol className="ct-list">
            {clicks.map((c, i) => (
              <li key={i} className={c.right ? "ct-right" : "ct-wrong"}>
                <span aria-hidden="true">{c.right ? "✓" : "✗"}</span> {t(TASKS[i].ask)}{" "}
                <bdi dir="ltr" className="ct-time">
                  {(c.ms / 1000).toFixed(1)} s
                </bdi>
              </li>
            ))}
          </ol>
          <p className="panel-note">{saved ? t("ctSaved", { path: saved }) : t("ctNotSaved")}</p>
          <div className="modal-row">
            <button className="soft" onClick={() => navigator.clipboard?.writeText(JSON.stringify(clicks)).catch(() => {})}>
              {t("copyText")}
            </button>
            <button className="primary" onClick={onClose} data-testid="ct-close">
              {t("close")}
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <>
      <div className="ct-layer" ref={layer} onPointerDown={record} data-testid="ct-layer" />
      <div className="ct-ask" role="status" data-testid="ct-ask">
        <span className="ct-count">
          <bdi dir="ltr">
            {step + 1} / {TASKS.length}
          </bdi>
        </span>
        <strong>{t(TASKS[step].ask)}</strong>
        <span className="ct-hint">{t("ctHint")}</span>
      </div>
    </>
  );
}
