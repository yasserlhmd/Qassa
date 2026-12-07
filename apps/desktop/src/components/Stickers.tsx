import { useEffect, useMemo, useRef, useState } from "react";
import { useT } from "../i18n";
import { AnimateChips } from "./AnimateChips";
import { clock } from "../shortsMath";
import { STICKERS, moved, newSticker, resized, stickerUrl, stickersAt, suggest, wordsNear } from "../stickerMath";
import { iconOf, iconSticker } from "../iconMath";
import { IconArt } from "./IconArt";
import { IconPicker } from "./Drawn";
import type { Command, Sticker, Time, Timeline } from "../types";
import { timelineEnd } from "../types";

/** The part of the side panel that puts an emoji on the video. */
export function StickerPicker(p: { timeline: Timeline; playhead: Time; onRun: (c: Command) => void; onPick: (id: string) => void }) {
  const t = useT();
  const stickers = p.timeline.stickers ?? [];
  const fits = useMemo(() => suggest(wordsNear(p.timeline, p.playhead)), [p.timeline, p.playhead]);

  const [tab, setTab] = useState<"emoji" | "icons">("emoji");
  // Icons take the brand's colour (white without one) over a soft dark
  // outline, so they read on any video; they draw themselves on.
  const accent = p.timeline.brand?.accent && /^#[0-9a-fA-F]{6}$/.test(p.timeline.brand.accent) ? p.timeline.brand.accent.toLowerCase() : "#ffffff";
  function add(code: string) {
    const id = `sticker-${Date.now().toString(36)}`;
    const sticker = newSticker(id, code, p.playhead, timelineEnd(p.timeline), stickers);
    p.onRun({ command: "addSticker", sticker: iconOf(code) ? { ...sticker, colour: accent, animate: "draw" } : sticker });
    p.onPick(id);
  }

  const tile = (code: string) => (
    <button key={code} className="sticker-tile" onClick={() => add(code)} data-sticker={code} title={t("stickerAddAt", { t: clock(p.playhead) })}>
      <img src={stickerUrl(code)} alt="" draggable={false} />
    </button>
  );

  return (
    <div className="panel-section" data-testid="sticker-picker">
      <div className="field-label strong">{t("stickers")}</div>
      <div className="chips" role="tablist">
        {(["emoji", "icons"] as const).map((k) => (
          <button key={k} role="tab" aria-selected={tab === k} className={`chip mini${tab === k ? " on" : ""}`} onClick={() => setTab(k)} data-testid={`sticker-tab-${k}`}>
            {t(k === "emoji" ? "emojiTab" : "iconsTab")}
          </button>
        ))}
      </div>
      {tab === "icons" && <IconPicker value={null} onPick={(name) => name && add(iconSticker(name))} colour={accent === "#ffffff" ? undefined : accent} />}
      {tab === "emoji" && fits.length > 0 && (
        <>
          <div className="field-label">{t("stickerFits")}</div>
          <div className="sticker-grid sticker-fits" data-testid="sticker-fits">
            {fits.map(tile)}
          </div>
        </>
      )}
      {tab === "emoji" && <div className="sticker-grid">{STICKERS.map((s) => tile(s.code))}</div>}
      <p className="panel-note">{stickers.length ? t("stickerHow") : t("stickerIntro")}</p>
    </div>
  );
}

export interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
  /** How far the preview is zoomed in (1: not zoomed). */
  scale?: number;
}

/** Boxes over the preview for the stickers on screen: drag to move, the
 * corner to resize, Delete or ✕ to take one off. */
export function StickerOverlay(p: {
  stickers: Sticker[];
  playhead: Time;
  rect: Rect;
  selected: string | null;
  onSelect: (id: string | null) => void;
  onRun: (c: Command) => void;
}) {
  const t = useT();
  const [draft, setDraft] = useState<Sticker | null>(null);
  const shown = stickersAt(p.stickers, p.playhead);
  const short = Math.min(p.rect.width, p.rect.height);
  const boxes = useRef<Record<string, HTMLDivElement | null>>({});

  useEffect(() => {
    if (p.selected) boxes.current[p.selected]?.focus({ preventScroll: true });
  }, [p.selected]);

  function drag(e: React.PointerEvent, s: Sticker, mode: "move" | "size") {
    e.preventDefault();
    e.stopPropagation();
    p.onSelect(s.id);
    const x0 = e.clientX;
    const y0 = e.clientY;
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    let last = s;
    const onMove = (ev: PointerEvent) => {
      if (mode === "move") {
        // A zoomed-in preview shows the picture bigger: a finger moves less of it.
        const k = p.rect.scale ?? 1;
        last = moved(s, (ev.clientX - x0) / k / p.rect.width, (ev.clientY - y0) / k / p.rect.height);
      } else {
        // Corner drag: the box grows from its middle.
        const half = s.size * short / 2;
        const grow = Math.max(ev.clientX - x0, ev.clientY - y0) / (p.rect.scale ?? 1);
        last = resized(s, ((half + grow) * 2) / short);
      }
      setDraft(last);
    };
    const onUp = () => {
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerup", onUp);
      el.removeEventListener("pointercancel", onUp);
      setDraft(null);
      if (last.x !== s.x || last.y !== s.y || last.size !== s.size) p.onRun({ command: "editSticker", sticker: last });
    };
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerup", onUp);
    el.addEventListener("pointercancel", onUp);
  }

  const remove = (id: string) => {
    p.onRun({ command: "removeSticker", id });
    p.onSelect(null);
  };

  return (
    <div className="sticker-layer" style={{ left: p.rect.left, top: p.rect.top, width: p.rect.width, height: p.rect.height }} onPointerDown={() => p.onSelect(null)}>
      {shown.map((orig) => {
        const s = draft?.id === orig.id ? draft : orig;
        const side = s.size * short;
        const on = p.selected === s.id;
        return (
          <div
            key={s.id}
            ref={(el) => {
              boxes.current[s.id] = el;
            }}
            className={`sticker-box${on ? " on" : ""}${draft?.id === s.id ? " dragging" : ""}`}
            style={{ left: s.x * p.rect.width - side / 2, top: s.y * p.rect.height - side / 2, width: side, height: side }}
            tabIndex={0}
            role="button"
            aria-label={t("stickerMove")}
            title={t("stickerMove")}
            onPointerDown={(e) => drag(e, orig, "move")}
            onKeyDown={(e) => {
              if (e.key === "Delete" || e.key === "Backspace") {
                e.preventDefault();
                e.stopPropagation();
                remove(s.id);
              } else if (e.key === "Escape") {
                p.onSelect(null);
              }
            }}
            data-testid="sticker-box"
          >
            {draft?.id === s.id && (iconOf(s.emoji) ? <IconArt name={iconOf(s.emoji)!} colour={s.colour ?? "#ffffff"} size={side} outline /> : <img src={stickerUrl(s.emoji)} alt="" draggable={false} />)}
            {on && (
              <>
                <button
                  className="sticker-remove"
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={() => remove(s.id)}
                  title={t("stickerRemove")}
                  aria-label={t("stickerRemove")}
                  data-testid="sticker-remove"
                >
                  ✕
                </button>
                <span className="sticker-size" onPointerDown={(e) => drag(e, orig, "size")} title={t("stickerSize")} data-testid="sticker-size" />
                {!draft && (
                  <div className={s.y > 0.7 ? "sticker-animate above" : "sticker-animate"}>
                    <AnimateChips compact draw={!!iconOf(orig.emoji)} value={orig.animate} onPick={(animate) => p.onRun({ command: "animateSticker", id: orig.id, animate: animate ?? null })} testId="sticker-animate" />
                  </div>
                )}
              </>
            )}
          </div>
        );
      })}
    </div>
  );
}
