import { useEffect, useState } from "react";
import { useT, type Key } from "../i18n";

/** Four short first-use tips, each pointing at the real control, teaching
 * the whole layout: watch, pick a job, change a clip, or let Qassa do it. Shown once. */
const STEPS: { text: Key; target: string }[] = [
  { text: "tip1", target: "play" },
  { text: "tipRail", target: "rail" },
  { text: "tipClip", target: "clip-tools" },
  { text: "tipForMe", target: "for-me" },
];
const STORAGE_KEY = "qassa.tips.done";

function alreadySeen(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

export function Tips({ onDone }: { onDone?: () => void } = {}) {
  const t = useT();
  const [step, setStep] = useState(() => (alreadySeen() ? -1 : 0));

  // Highlight the control the current tip talks about.
  useEffect(() => {
    if (step < 0) return;
    const el = document.querySelector(`[data-tip="${STEPS[step].target}"]`);
    el?.classList.add("tip-target");
    return () => el?.classList.remove("tip-target");
  }, [step]);

  if (step < 0) return null;
  const last = step === STEPS.length - 1;
  const finish = () => {
    try {
      localStorage.setItem(STORAGE_KEY, "1");
    } catch {
      /* storage unavailable: tips may show again next time */
    }
    setStep(-1);
    onDone?.();
  };
  return (
    <div className="tip" role="dialog" data-testid="tip">
      <div className="tip-count" dir="ltr">
        {step + 1}/{STEPS.length}
      </div>
      <div className="tip-text">{t(STEPS[step].text)}</div>
      <div className="tip-actions">
        <button className="ghost" onClick={finish}>✕</button>
        <button className="primary" onClick={() => (last ? finish() : setStep(step + 1))}>
          {last ? t("tipDone") : t("tipNext")}
        </button>
      </div>
    </div>
  );
}
