import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { PRESETS, SLIDERS, presetOf, sliderValue, withSlider, type Slider } from "../lookMath";
import type { Clip, Command, Look, Time } from "../types";
import { LookIcon } from "./Icons";

const TILE = 72;

/** "Look": colours for the selected clips, or the whole video. Each
 * ready-made look is shown on your own frame, so you choose by seeing, not
 * by name. Sliders fine-tune; every choice is one undo step. */
export function LookButton(p: {
  clips: Clip[];
  scope: "selected" | "all";
  time: Time;
  disabled: boolean;
  onRun: (c: Command) => Promise<void> | void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const [isOpen, setOpen] = useState(false);
  const [tiles, setTiles] = useState<ImageData[] | null>(null);
  const [auto, setAuto] = useState<Look[] | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const current = p.clips[0]?.look ?? null;
  const [draft, setDraft] = useState<Look | null>(current);
  const ids = p.clips.map((c) => c.id).join();
  const { onError } = p;

  useEffect(() => setDraft(current), [JSON.stringify(current), ids]);

  useEffect(() => {
    if (!isOpen) return;
    const away = (e: PointerEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("pointerdown", away);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("pointerdown", away);
      window.removeEventListener("keydown", esc);
    };
  }, [isOpen]);

  // Measure Auto fix for each clip, then draw every look on the frame under the playhead.
  useEffect(() => {
    if (!isOpen || p.clips.length === 0) return;
    let live = true;
    (async () => {
      try {
        const each = await Promise.all(p.clips.map((c) => api.autoLook(c.id)));
        if (!live) return;
        setAuto(each);
        const shown = p.clips.find((c) => c.start <= p.time && p.time < c.start + c.duration) ?? p.clips[0];
        const at = shown.start <= p.time && p.time < shown.start + shown.duration ? p.time : shown.start + shown.duration / 2;
        const autoShown = each[p.clips.indexOf(shown)];
        const looks = PRESETS.map((x) => (x.id === "auto" ? autoShown : x.look));
        const pics = await api.lookPreviews(at, TILE * 2, [shown.id], looks);
        if (live) setTiles(pics);
      } catch (e) {
        if (live) onError(e);
      }
    })();
    return () => {
      live = false;
    };
  }, [isOpen, ids, onError]);

  async function choose(id: string) {
    const clips = p.clips.map((c) => c.id);
    if (id === "auto" && auto) await p.onRun({ command: "setLook", clips, look: null, each: auto });
    else await p.onRun({ command: "setLook", clips, look: PRESETS.find((x) => x.id === id)?.look ?? null });
  }

  const commit = (look: Look | null) => {
    if (JSON.stringify(look) !== JSON.stringify(current)) p.onRun({ command: "setLook", clips: p.clips.map((c) => c.id), look });
  };
  const on = presetOf(current);
  const scope = p.scope === "all" ? t("bgForAll") : p.clips.length === 1 ? t("bgForOne") : t("bgFor", { n: p.clips.length });
  return (
    <div className="volume" ref={box}>
      <button
        className={isOpen || current ? "soft icon-text active" : "soft icon-text"}
        onClick={() => setOpen((o) => !o)}
        disabled={p.disabled}
        title={t("lookHint")}
        aria-expanded={isOpen}
        data-testid="look"
      >
        <LookIcon />
        <span>{t("look")}</span>
      </button>
      {isOpen && (
        <div className="volume-pop look-pop" role="dialog" aria-label={t("look")} data-testid="look-pop">
          <div className="field-label">{scope}</div>
          <div className="look-tiles">
            {PRESETS.map((x, i) => (
              <button
                key={x.id}
                className={on === x.id ? "look-tile on" : "look-tile"}
                onClick={() => choose(x.id)}
                disabled={x.id === "auto" && !auto}
                data-look={x.id}
                aria-pressed={on === x.id}
              >
                <Tile image={tiles?.[i]} />
                <span>{t(`look_${x.id}` as Parameters<typeof t>[0])}</span>
              </button>
            ))}
          </div>
          <div className="field-label">{t("lookFine")}</div>
          {SLIDERS.map((k: Slider) => (
            <label className="look-slider" key={k}>
              <span>{t(`look_${k}` as Parameters<typeof t>[0])}</span>
              <input
                type="range"
                min={-100}
                max={100}
                step={1}
                value={sliderValue(draft, k)}
                onChange={(e) => setDraft(withSlider(draft, k, Number(e.target.value)))}
                onPointerUp={() => commit(draft)}
                onKeyUp={() => commit(draft)}
                onDoubleClick={() => {
                  const next = withSlider(draft, k, 0);
                  setDraft(next);
                  commit(next);
                }}
                data-slider={k}
                dir="ltr"
              />
            </label>
          ))}
          <p className="panel-note">{t("lookNote")}</p>
        </div>
      )}
    </div>
  );
}

function Tile(p: { image?: ImageData }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current;
    if (!c || !p.image) return;
    c.width = p.image.width;
    c.height = p.image.height;
    c.getContext("2d")?.putImageData(p.image, 0, 0);
  }, [p.image]);
  return <canvas ref={ref} className={p.image ? "look-pic" : "look-pic loading"} />;
}
