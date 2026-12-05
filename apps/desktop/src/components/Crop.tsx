import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import { useT, type Key } from "../i18n";
import { PLAIN, SHAPES, isPlain, mirror, shapeOf, shaped, turn, upsideDown, type Shape } from "../pictureMath";
import type { Asset, Clip, Command, Picture } from "../types";
import { CropIcon } from "./Icons";
import { useDismiss } from "../hooks";

/** "Crop" for the selected picture clips: turn, mirror, and cut to a shape.
 * Each click is one undo step; the first clip's settings are the ones shown. */
export function CropControl(p: {
  clips: Clip[];
  assets: Record<string, Asset>;
  onRun: (c: Command) => Promise<void> | void;
  onSteadied: () => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const first = p.clips[0];
  const pic: Picture = first?.picture ?? PLAIN;
  const asset = first ? p.assets[first.asset] : undefined;
  const shape = asset ? shapeOf(first?.picture, asset.width, asset.height) : "free";
  const changed = p.clips.some((c) => !isPlain(c.picture));
  useEffect(() => {
    if (p.clips.length === 0) setOpen(false);
  }, [p.clips.length]);
  useDismiss(open, box, () => setOpen(false));

  // Measuring the shake runs in the background; the preview updates when done.
  const [steadying, setSteadying] = useState<number | null>(null);
  const { onSteadied, onError } = p;
  useEffect(() => {
    const unP = listen<number>("steady-progress", (e) => setSteadying(e.payload));
    const unD = listen<{ error: string | null; cancelled: boolean }>("steady-done", (e) => {
      setSteadying(null);
      if (e.payload.error) onError(e.payload.error);
      else if (!e.payload.cancelled) onSteadied();
    });
    // A video opened with shake still to measure carries on by itself.
    api
      .steadyPending()
      .then((waiting) => {
        if (waiting) {
          setSteadying(0);
          api.prepareSteady().catch(onError);
        }
      })
      .catch(() => {});
    return () => {
      unP.then((f) => f());
      unD.then((f) => f());
    };
  }, [onSteadied, onError]);
  const video = p.clips.filter((c) => p.assets[c.asset]?.kind === "video");
  const steady = video.length > 0 && video.every((c) => c.steady);
  async function setSteady(on: boolean) {
    await p.onRun({ command: "setSteady", clips: video.map((c) => c.id), steady: on });
    if (on) {
      setSteadying(0);
      api.prepareSteady().catch(onError);
    }
  }
  const set = (next: Picture | null) => p.onRun({ command: "setPicture", clips: p.clips.map((c) => c.id), picture: next && !isPlain(next) ? next : null });
  const shapeTo = (s: Shape) => asset && set(shaped(pic, s, asset.width, asset.height));
  return (
    <div className="volume" ref={box}>
      <button
        className={open || changed ? "soft icon-text active" : "soft icon-text"}
        onClick={() => setOpen((o) => !o)}
        disabled={p.clips.length === 0}
        title={t("cropHint")}
        aria-expanded={open}
        data-testid="crop"
      >
        <CropIcon />
        <span>{t("crop")}</span>
      </button>
      {open && first && (
        <div className="volume-pop crop-pop" role="dialog" aria-label={t("crop")} data-testid="crop-pop">
          <div className="crop-turns">
            <button className="soft" onClick={() => set(turn(pic, -1))} data-testid="turn-left" title={t("turnLeft")}>
              ⟲ {t("turnLeft")}
            </button>
            <button className="soft" onClick={() => set(turn(pic, 1))} data-testid="turn-right" title={t("turnRight")}>
              ⟳ {t("turnRight")}
            </button>
            <button className="soft" onClick={() => set(mirror(pic))} data-testid="mirror">
              ⇋ {t("mirror")}
            </button>
            <button className="soft" onClick={() => set(upsideDown(pic))} data-testid="flip">
              ⇅ {t("upsideDown")}
            </button>
          </div>
          <span className="motion-label">{t("cropShape")}</span>
          <div className="chips" dir="ltr">
            {SHAPES.map((s) => (
              <button key={s} className={shape === s ? "chip on" : "chip"} onClick={() => shapeTo(s)} data-shape={s}>
                {s === "free" ? t("cropNone" as Key) : s}
              </button>
            ))}
          </div>
          {changed && (
            <button className="ghost" onClick={() => set(null)} data-testid="crop-reset">
              {t("cropReset")}
            </button>
          )}
          <p className="panel-note">{t("cropNote")}</p>
          {video.length > 0 && (
            <>
              <span className="motion-label">{t("steady")}</span>
              <div className="chips">
                <button className={steady ? "chip" : "chip on"} onClick={() => setSteady(false)} data-steady="off">
                  {t("steadyOff")}
                </button>
                <button className={steady ? "chip on" : "chip"} onClick={() => setSteady(true)} data-steady="on">
                  {t("steadyOn")}
                </button>
              </div>
              {steadying !== null ? (
                <div className="bg-work" role="status" data-testid="steady-work">
                  <span>{t("steadyWorking", { pct: Math.round(steadying * 100) })}</span>
                  <div className="progress">
                    <div className="progress-bar" style={{ width: `${Math.round(steadying * 100)}%` }} />
                  </div>
                  <button className="ghost" onClick={() => api.cancelSteady()}>
                    {t("bgStop")}
                  </button>
                </div>
              ) : (
                <p className="panel-note">{t("steadyNote")}</p>
              )}
            </>
          )}
        </div>
      )}
    </div>
  );
}
