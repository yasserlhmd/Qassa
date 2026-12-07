import { useEffect, useRef, useState } from "react";
import { MoreOptions } from "./MoreOptions";
import { useT, type Key } from "../i18n";
import { PRESETS, changeHere, isStill, keyHere, motionAt, preset, toSource, toTimeline, withEase, withoutKey, type Preset } from "../motionMath";
import type { Clip, Command, Motion, MotionKey, Time } from "../types";
import { MotionIcon } from "./Icons";
import { useDismiss } from "../hooks";

type Field = "scale" | "x" | "y" | "opacity" | "rotate";
const EASES = ["smooth", "linear", "hold"] as const;
const FIELDS: { f: Field; name: Key; min: number; max: number; step: number }[] = [
  { f: "scale", name: "motionZoom", min: 0.5, max: 2.5, step: 0.01 },
  { f: "x", name: "motionSide", min: -0.5, max: 0.5, step: 0.005 },
  { f: "y", name: "motionUpDown", min: -0.5, max: 0.5, step: 0.005 },
  { f: "opacity", name: "motionSolid", min: 0, max: 1, step: 0.01 },
  { f: "rotate", name: "motionTurn", min: -180, max: 180, step: 1 },
];

/** "Motion" for one clip: a preset in one click (each one undo step), or
 * change zoom, position and fade at the playhead to add a moment there.
 * The picture moves smoothly from one moment to the next. */
export function MotionControl(p: { clip: Clip | null; hasWords: boolean; playhead: Time; onRun: (c: Command) => void; onSeek: (t: Time) => void }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const c = p.clip;
  const m = c?.motion ?? null;
  const src = c ? toSource(c, Math.min(Math.max(p.playhead, c.start), c.start + c.duration)) : 0;
  const now = motionAt(m, src);
  // Slider values while dragging; written when let go.
  const [draft, setDraft] = useState<Partial<Record<Field, number>>>({});
  useEffect(() => setDraft({}), [c?.id, p.playhead, m]);
  useEffect(() => {
    if (!c) setOpen(false);
  }, [c]);
  useDismiss(open, box, () => setOpen(false));

  const set = (motion: Motion | null) => c && p.onRun({ command: "setMotion", clip: c.id, motion: motion && !isStill(motion) ? motion : null });
  const commit = (f: Field) => {
    const v = draft[f];
    if (!c || v === undefined) return;
    set(changeHere(m, c, p.playhead, { [f]: v } as Partial<Omit<MotionKey, "at">>));
  };
  const here = c ? keyHere(m, c, p.playhead) : null;
  const keys = m?.keys ?? [];
  const times = c ? keys.map((k) => toTimeline(c, k.at)) : [];
  const prev = [...times].reverse().find((x) => x < p.playhead - 1);
  const next = times.find((x) => x > p.playhead + 1);
  const moving = !isStill(m);

  return (
    <div className="volume" ref={box}>
      <button
        className={open || moving ? "soft icon-text active" : "soft icon-text"}
        onClick={() => setOpen((o) => !o)}
        disabled={!c}
        title={t("motionHint")}
        aria-expanded={open}
        data-testid="motion"
      >
        <MotionIcon />
        <span>{t("motion")}</span>
      </button>
      {open && c && (
        <div className="volume-pop motion-pop" role="dialog" aria-label={t("motion")} data-testid="motion-pop">
          <button className="soft auto-zoom" onClick={() => p.onRun({ command: "autoZoom" })} disabled={!p.hasWords} title={p.hasWords ? t("autoZoomHint") : t("autoZoomNeedsWords")} data-testid="auto-zoom">
            {t("autoZoom")}
          </button>
          <div className="chips">
            {PRESETS.map((x: Preset) => (
              <button key={x} className="chip" onClick={() => set(preset(x, c, p.playhead, m))} data-preset={x}>
                {t(`motion_${x}` as Key)}
              </button>
            ))}
          </div>
          <MoreOptions id="motion" label="motionByHand" hint="motionByHandHint">
            <div className="motion-here">
              <span className="motion-label">{here ? t("motionThisMoment") : t("motionChangeHere")}</span>
              {FIELDS.map(({ f, name, min, max, step }) => {
                const value = draft[f] ?? now[f] ?? 0;
                return (
                  <label key={f} className="motion-row">
                    <span>{t(name)}</span>
                    <input
                      type="range"
                      min={min}
                      max={max}
                      step={step}
                      value={value}
                      dir="ltr"
                      onChange={(e) => setDraft((d) => ({ ...d, [f]: Number(e.target.value) }))}
                      onPointerUp={() => commit(f)}
                      onKeyUp={() => commit(f)}
                      onBlur={() => commit(f)}
                      data-field={f}
                    />
                    <span className="motion-value" dir="ltr">
                      {f === "rotate" ? `${Math.round(value)}°` : f === "scale" || f === "opacity" ? `${Math.round(value * 100)}%` : `${Math.round(value * 100)}`}
                    </span>
                  </label>
                );
              })}
            </div>
            {here && m && (
              <div className="motion-ease">
                <span className="motion-label">{t("motionEase")}</span>
                <div className="chips">
                  {EASES.map((e) => (
                    <button
                      key={e}
                      className={(here.ease ?? "smooth") === e ? "chip on" : "chip"}
                      onClick={() => set(withEase(m, here.at, e))}
                      aria-pressed={(here.ease ?? "smooth") === e}
                      data-ease={e}
                    >
                      {t(`ease_${e}`)}
                    </button>
                  ))}
                </div>
              </div>
            )}
            <div className="motion-keys">
              <button className="ghost" disabled={prev === undefined} onClick={() => prev !== undefined && p.onSeek(prev)} title={t("motionPrev")} aria-label={t("motionPrev")}>
                ◂
              </button>
              <span className="motion-count" data-testid="motion-count">
                <span className="diamond" aria-hidden /> {t("motionMoments", { n: keys.length })}
              </span>
              <button className="ghost" disabled={next === undefined} onClick={() => next !== undefined && p.onSeek(next)} title={t("motionNext")} aria-label={t("motionNext")}>
                ▸
              </button>
              {here && (
                <button className="ghost" onClick={() => m && set(withoutKey(m, here.at))} data-testid="motion-remove-key">
                  {t("motionRemoveMoment")}
                </button>
              )}
              {keys.length > 0 && (
                <button className="ghost" onClick={() => set(null)} data-testid="motion-clear">
                  {t("motionClear")}
                </button>
              )}
            </div>
          </MoreOptions>
          <p className="panel-note">{t("motionNote")}</p>
        </div>
      )}
    </div>
  );
}
