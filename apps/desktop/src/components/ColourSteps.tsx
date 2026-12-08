import { useEffect, useState } from "react";
import { useT, type Key } from "../i18n";
import { MAX_NODES, STEP_FIELDS, STEP_RANGE, STEP_TARGETS, clampStep, newStep, stepTarget, type StepField } from "../advancedMath";
import type { GradeNode, Look } from "../types";

const PLAIN: Look = { light: 0, contrast: 0, colour: 0, warmth: 0, fade: 0 };

/** Colour steps ("nodes"): after the main look, small grades one after the
 * other, each on the whole picture or on one colour (skin, sky, greens),
 * the dark parts or the bright parts. Each change is one undo step. */
export function ColourSteps(p: { look: Look | null; onCommit: (look: Look | null) => void }) {
  const t = useT();
  const nodes = p.look?.nodes ?? [];
  // Slider values while dragging, by "step:field"; written when let go.
  const [draft, setDraft] = useState<Record<string, number>>({});
  const key = JSON.stringify(nodes);
  useEffect(() => setDraft({}), [key]);

  const save = (next: GradeNode[]) => p.onCommit({ ...(p.look ?? PLAIN), nodes: next.length ? next : undefined });
  const commit = (i: number, f: StepField) => {
    const v = draft[`${i}:${f}`];
    if (v === undefined) return;
    save(nodes.map((n, j) => (j === i ? clampStep(n, f, v) : n)));
  };
  const show = (f: StepField, v: number) => (f === "hue" ? `${Math.round(v)}°` : f === "exposure" ? `${v > 0 ? "+" : ""}${v.toFixed(2)}` : `${Math.round(v * 100)}`);

  return (
    <div className="colour-steps" data-testid="colour-steps">
      {nodes.map((n, i) => {
        const target = stepTarget(n);
        return (
          <div key={i} className={n.off ? "colour-step off" : "colour-step"} data-step={i}>
            <div className="colour-step-head">
              <span className="colour-step-name">{t("stepN", { n: i + 1 })} · {t(`stepOn_${target}` as Key)}</span>
              <button className="ghost" onClick={() => save(nodes.map((x, j) => (j === i ? { ...x, off: !x.off || undefined } : x)))} aria-pressed={!n.off} data-step-toggle={i}>
                {n.off ? t("stepTurnOn") : t("stepTurnOff")}
              </button>
              <button className="ghost" onClick={() => save(nodes.filter((_, j) => j !== i))} data-step-remove={i}>
                {t("stepRemove")}
              </button>
            </div>
            {STEP_FIELDS.map((f) => {
              const [min, max, step] = STEP_RANGE[f];
              const v = draft[`${i}:${f}`] ?? n[f];
              return (
                <label key={f} className="motion-row">
                  <span>{t(`step_${f}` as Key)}</span>
                  <input
                    type="range"
                    min={min}
                    max={max}
                    step={step}
                    value={v}
                    dir="ltr"
                    onChange={(e) => setDraft((d) => ({ ...d, [`${i}:${f}`]: Number(e.target.value) }))}
                    onPointerUp={() => commit(i, f)}
                    onKeyUp={() => commit(i, f)}
                    onBlur={() => commit(i, f)}
                    data-step-slider={`${i}:${f}`}
                  />
                  <span className="motion-value" dir="ltr">
                    {show(f, v)}
                  </span>
                </label>
              );
            })}
          </div>
        );
      })}
      {nodes.length < MAX_NODES && (
        <>
          <div className="field-label">{t("stepAdd")}</div>
          <div className="chips">
            {STEP_TARGETS.map((x) => (
              <button key={x} className="chip" onClick={() => save([...nodes, newStep(x)])} data-step-add={x}>
                {t(`stepOn_${x}` as Key)}
              </button>
            ))}
          </div>
        </>
      )}
      <p className="panel-note">{t("stepsNote")}</p>
    </div>
  );
}
