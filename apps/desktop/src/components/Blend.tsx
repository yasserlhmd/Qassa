import { useEffect, useState } from "react";
import { MoreOptions } from "./MoreOptions";
import { useT, type Key } from "../i18n";
import { BLENDS, NEW_MASK, SHAPES, centreMask, sizeMask, withLayer } from "../proMath";
import type { Clip, Command, Layer, Mask } from "../types";

type Slide = "cx" | "cy" | "w" | "h" | "feather";
const SLIDES: { s: Slide; name: Key; min: number; max: number }[] = [
  { s: "cx", name: "maskAcross", min: 0, max: 1 },
  { s: "cy", name: "maskUpDown", min: 0, max: 1 },
  { s: "w", name: "maskWidth", min: 0.05, max: 1.5 },
  { s: "h", name: "maskHeight", min: 0.05, max: 1.5 },
  { s: "feather", name: "maskSoft", min: 0, max: 0.5 },
];

const value = (m: Mask, s: Slide) => (s === "cx" ? m.x + m.w / 2 : s === "cy" ? m.y + m.h / 2 : m[s]);
function withSlide(m: Mask, s: Slide, v: number): Mask {
  if (s === "cx") return centreMask(m, v, m.y + m.h / 2);
  if (s === "cy") return centreMask(m, m.x + m.w / 2, v);
  if (s === "w") return sizeMask(m, v, m.h);
  if (s === "h") return sizeMask(m, m.w, v);
  return { ...m, feather: v };
}

/** "Blend and mask", behind More options in Layout: how the picked clips
 * mix with what is below (pro blend modes) and a shape mask to show only
 * part of the picture. */
export function BlendOptions(p: { clips: Clip[]; onTop: boolean; onRun: (c: Command) => void }) {
  const t = useT();
  const current: Layer | null = p.clips[0]?.layer ?? null;
  const [mask, setMask] = useState<Mask | null>(current?.mask ?? null);
  const key = JSON.stringify(current);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => setMask(current?.mask ?? null), [key]);
  const set = (layer: Layer | null) => p.onRun({ command: "setLayer", clips: p.clips.map((c) => c.id), layer });
  const blend = current?.blend ?? "normal";
  return (
    <MoreOptions id="blend" label="blend" hint="blendHint">
      <div className="blend-box" data-testid="blend-pop">
          <div className="field-label">{t("blendMode")}</div>
          <div className="chips">
            {BLENDS.map((b) => (
              <button
                key={b}
                className={blend === b ? "chip on" : "chip"}
                aria-pressed={blend === b}
                title={b in TIPS ? t(TIPS[b as keyof typeof TIPS]) : undefined}
                onClick={() => set(withLayer(current, { blend: b }))}
                data-blend={b}
              >
                {t(`blend_${b}`)}
              </button>
            ))}
          </div>
          {blend !== "normal" && !p.onTop && <p className="panel-note">{t("blendNeedsBelow")}</p>}
          <div className="field-label">{t("mask")}</div>
          <div className="chips">
            <button className={!current?.mask ? "chip on" : "chip"} onClick={() => set(withLayer(current, { mask: null }))} data-mask="none">
              {t("maskNone")}
            </button>
            {SHAPES.map((s) => (
              <button
                key={s}
                className={current?.mask?.shape === s ? "chip on" : "chip"}
                onClick={() => set(withLayer(current, { mask: { ...(current?.mask ?? NEW_MASK), shape: s } }))}
                data-mask={s}
              >
                {t(`mask_${s}`)}
              </button>
            ))}
          </div>
          {mask && (
            <>
              {SLIDES.map(({ s, name, min, max }) => (
                <label key={s} className="mix-row">
                  <span>{t(name)}</span>
                  <input
                    type="range"
                    dir="ltr"
                    min={min}
                    max={max}
                    step={0.01}
                    value={value(mask, s)}
                    onChange={(e) => setMask(withSlide(mask, s, Number(e.target.value)))}
                    onPointerUp={() => set(withLayer(current, { mask }))}
                    onKeyUp={() => set(withLayer(current, { mask }))}
                    data-mask-slide={s}
                  />
                  <span className="mix-value" dir="ltr">
                    {Math.round(value(mask, s) * 100)}
                  </span>
                </label>
              ))}
              <label className="switch">
                <input type="checkbox" checked={mask.invert} onChange={(e) => set(withLayer(current, { mask: { ...mask, invert: e.target.checked } }))} data-testid="mask-invert" />
                <span>{t("maskInvert")}</span>
              </label>
            </>
          )}
          {current && (
            <button className="ghost" onClick={() => set(null)} data-testid="blend-remove">
              {t("blendRemove")}
            </button>
          )}
          <p className="panel-note">{t("blendNote")}</p>
      </div>
    </MoreOptions>
  );
}

const TIPS = {
  multiply: "blendTip_multiply",
  screen: "blendTip_screen",
  overlay: "blendTip_overlay",
  add: "blendTip_add",
  difference: "blendTip_difference",
} as const;
