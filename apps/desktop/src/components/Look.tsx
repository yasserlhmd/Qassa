import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { FINISH_DEFAULT, PRESETS, SLIDERS, barsFit, colourIsPlain, isPlain, finishOf, keepFinish, presetOf, sliderValue, withFinish, withSlider, type Slider } from "../lookMath";
import { MoreOptions } from "./MoreOptions";
import { ColourSteps } from "./ColourSteps";
import type { Clip, Command, Look, Time } from "../types";
import { LookIcon } from "./Icons";
import { useDismiss } from "../hooks";
import { PRO_SLIDERS, lutName, scopes, withLut, type Scopes } from "../proMath";
import { pickFile } from "../pick";

const TILE = 72;

/** "Look": colours for the selected clips, or the whole video. Each
 * ready-made look is shown on your own frame, so you choose by seeing, not
 * by name. Sliders fine-tune; every choice is one undo step. */
export function LookButton(p: {
  clips: Clip[];
  /** The video's width and height: cinema bars are for wide videos only. */
  size: [number, number];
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

  // Back to the clip's own look when it changes or other clips are picked.
  const currentKey = JSON.stringify(current);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => setDraft(current), [currentKey, ids]);

  useDismiss(isOpen, box, () => setOpen(false));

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
    // Measured once each time the menu opens, not as the playhead moves.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, ids, onError]);

  // A ready-made look changes the colours; grain, edges and bars stay.
  async function choose(id: string) {
    const clips = p.clips.map((c) => c.id);
    if (id === "auto" && auto)
      await p.onRun({ command: "setLook", clips, look: null, each: auto.map((l, i) => keepFinish(l, p.clips[i]?.look) ?? l) });
    else await p.onRun({ command: "setLook", clips, look: keepFinish(PRESETS.find((x) => x.id === id)?.look ?? null, current) });
  }

  const [savedCube, setSavedCube] = useState<string | null>(null);
  async function saveCube() {
    if (!current) return;
    try {
      setSavedCube(await api.saveLookCube(current));
    } catch (e) {
      onError(e);
    }
  }
  const finish = finishOf(draft);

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
          <MoreOptions id="look" hint="lookMoreHint">
            {(["grain", "vignette"] as const).map((k) => (
              <div key={k} className="look-finish">
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={finish[k] > 0}
                    onChange={(e) => {
                      const next = withFinish(draft, { [k]: e.target.checked ? FINISH_DEFAULT[k] : 0 });
                      setDraft(next);
                      commit(next);
                    }}
                    data-testid={`look-${k}`}
                  />
                  <span>{t(k === "grain" ? "lookGrain" : "lookVignette")}</span>
                </label>
                {finish[k] > 0 && (
                  <input
                    type="range"
                    min={5}
                    max={100}
                    step={1}
                    value={Math.round(finish[k] * 100)}
                    aria-label={t(k === "grain" ? "lookGrain" : "lookVignette")}
                    onChange={(e) => setDraft(withFinish(draft, { [k]: Number(e.target.value) / 100 }))}
                    onPointerUp={() => commit(draft)}
                    onKeyUp={() => commit(draft)}
                    data-slider={k}
                    dir="ltr"
                  />
                )}
              </div>
            ))}
            <label className="switch">
              <input
                type="checkbox"
                checked={finish.letterbox}
                disabled={!finish.letterbox && !barsFit(p.size[0], p.size[1])}
                onChange={(e) => {
                  const next = withFinish(draft, { letterbox: e.target.checked });
                  setDraft(next);
                  commit(next);
                }}
                data-testid="look-letterbox"
              />
              <span>{t("lookLetterbox")}</span>
            </label>
            {!barsFit(p.size[0], p.size[1]) && <p className="panel-note">{t("lookLetterboxWideOnly")}</p>}
            <MoreOptions id="look-pro" label="lookPro" hint="lookProHint">
              {PRO_SLIDERS.map((k) => (
                <label className="look-slider" key={k}>
                  <span>{t(`look_${k}`)}</span>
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
              <div className="field-label">{t("lookLut")}</div>
              {draft?.lut ? (
                <div className="look-lut" data-testid="look-lut">
                  <span className="look-lut-name" dir="auto">{lutName(draft.lut)}</span>
                  <button
                    className="ghost"
                    onClick={() => {
                      const next = withLut(draft, null);
                      const plain = isPlain(next) ? null : next;
                      setDraft(plain);
                      commit(plain);
                    }}
                    data-testid="look-lut-remove"
                  >
                    {t("lookLutRemove")}
                  </button>
                  <label className="look-slider">
                    <span>{t("lookLutStrength")}</span>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      step={1}
                      value={Math.round((draft.lutMix ?? 1) * 100)}
                      onChange={(e) => setDraft(withLut(draft, draft.lut ?? null, Number(e.target.value) / 100))}
                      onPointerUp={() => commit(draft)}
                      onKeyUp={() => commit(draft)}
                      data-slider="lutMix"
                      dir="ltr"
                    />
                  </label>
                </div>
              ) : (
                <button
                  className="soft"
                  data-testid="look-lut-pick"
                  onClick={async () => {
                    try {
                      const picked = await pickFile({ filters: [{ name: "LUT", extensions: ["cube", "CUBE"] }] });
                      if (!picked) return;
                      const kept = await api.importLut(picked);
                      const next = withLut(draft, kept);
                      setDraft(next);
                      commit(next);
                    } catch (e) {
                      onError(e);
                    }
                  }}
                >
                  {t("lookLutPick")}
                </button>
              )}
              <p className="panel-note">{t("lookLutNote")}</p>
              <ScopesView clip={p.clips.find((c) => c.start <= p.time && p.time < c.start + c.duration) ?? p.clips[0]} time={p.time} look={draft} />
            </MoreOptions>
            <MoreOptions id="look-steps" label="stepsTitle" hint="stepsHint">
              <ColourSteps look={draft} onCommit={commit} />
            </MoreOptions>
            <div className="field-label">{t("lookOtherApps")}</div>
            <button className="soft" onClick={saveCube} disabled={colourIsPlain(current)} data-testid="look-save-cube" title={t("lookSaveCubeHint")}>
              {t("lookSaveCube")}
            </button>
            {savedCube ? (
              <p className="panel-note" data-testid="look-cube-saved">
                {t("lookCubeSaved", { name: savedCube.split(/[\\/]/).pop() ?? savedCube })}{" "}
                <button className="link desktop-only" onClick={() => revealItemInDir(savedCube).catch(onError)}>{t("showInFolder")}</button>
              </p>
            ) : (
              <p className="panel-note">{t("lookCubeNote")}</p>
            )}
          </MoreOptions>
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

/** Histogram and waveform of the frame under the playhead with the look as
 * it is being set, plus a plain-words warning about lost detail. */
function ScopesView(p: { clip?: Clip; time: Time; look: Look | null }) {
  const t = useT();
  const [s, setS] = useState<Scopes | null>(null);
  const hist = useRef<HTMLCanvasElement>(null);
  const wave = useRef<HTMLCanvasElement>(null);
  const lookKey = JSON.stringify(p.look);
  useEffect(() => {
    const c = p.clip;
    if (!c) return;
    let live = true;
    const at = c.start <= p.time && p.time < c.start + c.duration ? p.time : c.start + c.duration / 2;
    const timer = setTimeout(async () => {
      try {
        const [img] = await api.lookPreviews(at, 192, [c.id], [p.look]);
        if (live && img) setS(scopes(img.data, img.width, img.height));
      } catch {
        /* scopes are a help, never an error */
      }
    }, 120);
    return () => {
      live = false;
      clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.clip?.id, p.time, lookKey]);
  useEffect(() => {
    if (!s) return;
    const h = hist.current?.getContext("2d");
    if (h) {
      const { width: w, height: hh } = h.canvas;
      h.clearRect(0, 0, w, hh);
      h.globalCompositeOperation = "lighter";
      ["#ff5a5a", "#4cd964", "#4a90ff"].forEach((colour, ch) => {
        h.fillStyle = colour;
        h.globalAlpha = 0.55;
        s.histogram[ch].forEach((v, i) => h.fillRect((i * w) / 64, hh - v * hh, w / 64 + 0.5, v * hh));
      });
      h.globalCompositeOperation = "source-over";
      h.globalAlpha = 1;
    }
    const g = wave.current?.getContext("2d");
    if (g) {
      const { width: w, height: hh } = g.canvas;
      g.fillStyle = "#0d0f12";
      g.fillRect(0, 0, w, hh);
      s.waveform.forEach((col, x) =>
        col.forEach((v, y) => {
          if (v <= 0) return;
          g.fillStyle = `rgba(140, 255, 160, ${Math.min(1, 0.15 + v)})`;
          g.fillRect((x * w) / s.waveform.length, (y * hh) / col.length, w / s.waveform.length + 0.5, hh / col.length + 0.5);
        }),
      );
    }
  }, [s]);
  const pct = (v: number) => Math.round(v * 100);
  return (
    <div className="scopes" data-testid="scopes" title={t("scopesHint")}>
      <div className="field-label">{t("scopes")}</div>
      <div className="scopes-row">
        <figure>
          <canvas ref={hist} width={160} height={70} aria-label={t("scopesHistogram")} />
          <figcaption>{t("scopesHistogram")}</figcaption>
        </figure>
        <figure>
          <canvas ref={wave} width={160} height={70} aria-label={t("scopesWaveform")} />
          <figcaption>{t("scopesWaveform")}</figcaption>
        </figure>
      </div>
      {s && (
        <p className="panel-note" data-testid="scopes-verdict">
          {s.clipped > 0.02 ? t("scopesClipped", { n: pct(s.clipped) }) : s.crushed > 0.02 ? t("scopesCrushed", { n: pct(s.crushed) }) : t("scopesFine")}
        </p>
      )}
    </div>
  );
}
