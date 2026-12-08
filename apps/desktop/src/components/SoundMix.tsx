import { useEffect, useState } from "react";
import { MoreOptions } from "./MoreOptions";
import { useT } from "../i18n";
import { MAX_EQ_DB, MAX_FADE_S, TICKS, keyGain, sourceAt, withGainHere, withSound, withoutGainKeys } from "../proMath";
import type { Clip, Sound, Time } from "../types";

type Field = "fadeIn" | "fadeOut" | "pan" | "bass" | "treble";
const FIELDS: { f: Field; min: number; max: number; step: number }[] = [
  { f: "fadeIn", min: 0, max: MAX_FADE_S, step: 0.1 },
  { f: "fadeOut", min: 0, max: MAX_FADE_S, step: 0.1 },
  { f: "pan", min: -1, max: 1, step: 0.05 },
  { f: "bass", min: -MAX_EQ_DB, max: MAX_EQ_DB, step: 0.5 },
  { f: "treble", min: -MAX_EQ_DB, max: MAX_EQ_DB, step: 0.5 },
];

const shown = (s: Sound | null | undefined, f: Field) => (f === "fadeIn" || f === "fadeOut" ? (s?.[f] ?? 0) / TICKS : (s?.[f] ?? 0));

/** "Mix", behind More options in Volume: fades in and out, left/right
 * balance, bass and treble, and the volume at the playhead (for the
 * rubber-band dips pro editors draw). Each change is one undo step. */
export function SoundMix(p: { clips: Clip[]; playhead: Time; onSet: (sound: Sound | null) => void }) {
  const t = useT();
  const first = p.clips[0];
  const current = first?.sound ?? null;
  const [draft, setDraft] = useState<Partial<Record<Field, number>>>({});
  const key = JSON.stringify(current);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => setDraft({}), [key, p.clips.map((c) => c.id).join()]);
  const commit = (f: Field) => {
    const v = draft[f];
    if (v === undefined) return;
    p.onSet(withSound(current, { [f]: f === "fadeIn" || f === "fadeOut" ? Math.round(v * TICKS) : v }));
  };
  const one = p.clips.length === 1 ? first : null;
  const inside = one && p.playhead >= one.start && p.playhead < one.start + one.duration;
  const gainNow = one ? keyGain(current?.keys, sourceAt(one, Math.min(Math.max(p.playhead, one.start), one.start + one.duration))) : 1;
  const [gain, setGain] = useState(gainNow);
  useEffect(() => setGain(gainNow), [gainNow]);
  const keys = current?.keys?.length ?? 0;
  const label = (f: Field, v: number) =>
    f === "fadeIn" || f === "fadeOut" ? t("seconds", { n: v.toFixed(1) }) : f === "pan" ? (Math.abs(v) < 0.01 ? "C" : v < 0 ? `L${Math.round(-v * 100)}` : `R${Math.round(v * 100)}`) : `${v > 0 ? "+" : ""}${v} dB`;
  return (
    <MoreOptions id="sound-mix" label="soundMix" hint="soundMixHint">
      {FIELDS.map(({ f, min, max, step }) => {
        const v = draft[f] ?? shown(current, f);
        return (
          <label key={f} className="mix-row">
            <span>{t(f)}</span>
            <input
              type="range"
              dir="ltr"
              min={min}
              max={max}
              step={step}
              value={v}
              onChange={(e) => setDraft((d) => ({ ...d, [f]: Number(e.target.value) }))}
              onPointerUp={() => commit(f)}
              onKeyUp={() => commit(f)}
              onBlur={() => commit(f)}
              onDoubleClick={() => p.onSet(withSound(current, { [f]: 0 }))}
              data-mix={f}
            />
            <span className="mix-value" dir="ltr">
              {label(f, v)}
            </span>
          </label>
        );
      })}
      {one && (
        <>
          <label className="mix-row">
            <span>{t("gainHere")}</span>
            <input
              type="range"
              dir="ltr"
              min={0}
              max={200}
              step={5}
              value={Math.round(gain * 100)}
              disabled={!inside}
              onChange={(e) => setGain(Number(e.target.value) / 100)}
              onPointerUp={() => p.onSet(withGainHere(current, one, p.playhead, gain))}
              onKeyUp={() => p.onSet(withGainHere(current, one, p.playhead, gain))}
              data-mix="gain"
            />
            <span className="mix-value" dir="ltr">
              {Math.round(gain * 100)}%
            </span>
          </label>
          <div className="motion-keys">
            <span className="motion-count" data-testid="gain-count">
              <span className="diamond" aria-hidden /> {t("gainMoments", { n: keys })}
            </span>
            {keys > 0 && (
              <button className="ghost" onClick={() => p.onSet(withoutGainKeys(current))} data-testid="gain-clear">
                {t("gainClear")}
              </button>
            )}
          </div>
        </>
      )}
      {current && (
        <button className="ghost" onClick={() => p.onSet(null)} data-testid="sound-reset">
          {t("soundReset")}
        </button>
      )}
    </MoreOptions>
  );
}
