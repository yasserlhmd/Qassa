import { useEffect, useRef, useState } from "react";
import { useT } from "../i18n";
import { SPEEDS, speedLabel } from "../transitionMath";
import { RAMP_PRESETS, rampPreset, rampShape } from "../advancedMath";
import { toSource } from "../motionMath";
import type { Key } from "../i18n";
import type { Clip, Ramp } from "../types";
import { MoreOptions } from "./MoreOptions";
import { SpeedIcon } from "./Icons";
import { useDismiss } from "../hooks";

/** "Speed" for the selected clips: faster or slower, voices keep their pitch.
 * One choice is one undo step; later clips move up or back to keep the gaps. */
export function SpeedControl(p: { clips: Clip[]; onSet: (speed: number) => void; onReverse?: () => Promise<void>; canReverse?: boolean; onRamp?: (ramp: Ramp | null) => void; canRamp?: boolean }) {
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
  const one = p.clips.length === 1 ? p.clips[0] : null;
  const ramp = one?.ramp && one.ramp.keys.length >= 2 ? one.ramp : null;
  const changed = (current !== null && current !== 1) || !!ramp;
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
        <span>{ramp ? t("rampOn") : changed && current !== null ? speedLabel(current) : t("speed")}</span>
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
          {p.onRamp && (
            <MoreOptions id="speed-curve" label="rampTitle" hint="rampHint">
              {!p.canRamp || !one ? (
                <p className="panel-note">{t("rampOne")}</p>
              ) : (
                <>
                  <div className="chips">
                    {RAMP_PRESETS.map((x) => (
                      <button key={x} className="chip" onClick={() => p.onRamp?.(rampPreset(x, one.sourceIn, toSource(one, one.start + one.duration)))} data-ramp={x}>
                        {t(`ramp_${x}` as Key)}
                      </button>
                    ))}
                  </div>
                  {ramp && <RampGraph ramp={ramp} />}
                  {ramp && (
                    <button className="ghost" onClick={() => p.onRamp?.(null)} data-testid="ramp-off">
                      {t("rampOff")}
                    </button>
                  )}
                </>
              )}
            </MoreOptions>
          )}
          <p className="panel-note">{t("speedNote")}</p>
        </div>
      )}
    </div>
  );
}

/** The speed curve drawn: up is faster (to 4×), the line at 1× is normal. */
function RampGraph({ ramp }: { ramp: Ramp }) {
  const pts = rampShape(ramp);
  const y = (v: number) => 40 - (Math.log2(Math.max(0.1, Math.min(8, v))) + 3.3) * (40 / 6.3);
  return (
    <svg className="ramp-graph" viewBox="0 0 100 40" preserveAspectRatio="none" data-testid="ramp-graph" aria-hidden>
      <line x1="0" x2="100" y1={y(1)} y2={y(1)} className="ramp-normal" />
      <polyline points={pts.map(([f, v]) => `${f * 100},${y(v)}`).join(" ")} className="ramp-line" />
    </svg>
  );
}
