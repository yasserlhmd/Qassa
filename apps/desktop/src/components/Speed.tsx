import { useEffect, useRef, useState } from "react";
import { useT } from "../i18n";
import { SPEEDS, speedLabel } from "../transitionMath";
import type { Clip } from "../types";
import { SpeedIcon } from "./Icons";
import { useDismiss } from "../hooks";

/** "Speed" for the selected clips: faster or slower, voices keep their pitch.
 * One choice is one undo step; later clips move up or back to keep the gaps. */
export function SpeedControl(p: { clips: Clip[]; onSet: (speed: number) => void; onReverse?: () => Promise<void>; canReverse?: boolean }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const [reversing, setReversing] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const speeds = new Set(p.clips.map((c) => c.speed ?? 1));
  const current = speeds.size === 1 ? [...speeds][0] : null;
  useEffect(() => {
    if (p.clips.length === 0) setOpen(false);
  }, [p.clips.length]);
  useDismiss(open, box, () => setOpen(false));
  const changed = current !== null && current !== 1;
  return (
    <div className="volume" ref={box}>
      <button
        className={open || changed ? "soft icon-text active keep-label" : "soft icon-text"}
        onClick={() => setOpen((o) => !o)}
        disabled={p.clips.length === 0}
        title={t("speedHint")}
        aria-expanded={open}
        data-testid="speed"
      >
        <SpeedIcon />
        <span>{changed ? speedLabel(current) : t("speed")}</span>
      </button>
      {open && (
        <div className="volume-pop speed-pop" role="dialog" aria-label={t("speed")} data-testid="speed-pop">
          <div className="chips" dir="ltr">
            {SPEEDS.map((s) => (
              <button key={s} className={current === s ? "chip on" : "chip"} onClick={() => p.onSet(s)} data-speed={s}>
                {speedLabel(s)}
              </button>
            ))}
          </div>
          {p.onReverse && (
            <button
              className="soft"
              disabled={!p.canReverse || reversing}
              title={p.canReverse ? t("reverseHint") : t("reverseOne")}
              onClick={async () => {
                setReversing(true);
                try {
                  await p.onReverse?.();
                } finally {
                  setReversing(false);
                }
              }}
              data-testid="reverse"
            >
              {reversing ? t("reverseWorking") : t("reverse")}
            </button>
          )}
          <p className="panel-note">{t("speedNote")}</p>
        </div>
      )}
    </div>
  );
}
