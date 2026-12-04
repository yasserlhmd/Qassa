import { useEffect, useRef, useState } from "react";
import { useT, type Key } from "../i18n";
import { PLAIN, SHAPES, isPlain, mirror, shapeOf, shaped, turn, upsideDown, type Shape } from "../pictureMath";
import type { Asset, Clip, Command, Picture } from "../types";
import { CropIcon } from "./Icons";

/** "Crop" for the selected picture clips: turn, mirror, and cut to a shape.
 * Each click is one undo step; the first clip's settings are the ones shown. */
export function CropControl(p: { clips: Clip[]; assets: Record<string, Asset>; onRun: (c: Command) => void }) {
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
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("pointerdown", away);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("pointerdown", away);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);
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
        </div>
      )}
    </div>
  );
}
