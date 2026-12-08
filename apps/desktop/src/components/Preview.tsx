import { type ReactNode, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Settings, Time } from "../types";
import { VIEW_FIT, clampView, doubleTapView, isDoubleTap, midpoint, viewPinchMove, wheelZoomFactor, zoomViewAt, type Tap, type View, type ViewPinch } from "../gestureMath";
import { useT } from "../i18n";

interface Props {
  time: Time;
  revision: number;
  settings: Settings;
  empty: boolean;
  /** While playing, frames are drawn at screen pixels (not the sharper
   *  high-DPI size): a quarter of the work on most laptops, so playback keeps
   *  up. The sharp frame comes back on pause. */
  playing?: boolean;
  /** Drawn over the picture, given where the picture sits in the box. Drawn
   *  inside the zoomed picture; `scale` says how far it is zoomed, so a drag
   *  can turn finger movement into picture movement. */
  overlay?: (r: { left: number; top: number; width: number; height: number; scale: number }) => ReactNode;
}

/**
 * Shows the composited frame at `time`. Only one frame request is in flight
 * at a time; if the time changes meanwhile, the latest time is fetched next,
 * so slow decoding drops frames instead of piling up requests.
 *
 * Two fingers (or Ctrl + wheel, or a trackpad's pinch) zoom into the picture
 * to check details; one finger moves around while zoomed; a double tap
 * zooms in there or back out. Only the view zooms, never the video.
 */
export function Preview({ time, revision, settings, empty, playing = false, overlay }: Props) {
  const boxRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const busy = useRef(false);
  const wanted = useRef<{ time: Time; revision: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rect, setRect] = useState({ left: 0, top: 0, width: 0, height: 0 });
  const t = useT();
  const [zoom, setZoom] = useState<View>(VIEW_FIT);
  const zoomRef = useRef(zoom);
  zoomRef.current = zoom;
  const rectRef = useRef(rect);
  rectRef.current = rect;
  const measure = () => {
    const c = canvasRef.current;
    if (!c) return;
    const r = { left: c.offsetLeft, top: c.offsetTop, width: c.clientWidth, height: c.clientHeight };
    setRect((o) => (o.left === r.left && o.top === r.top && o.width === r.width && o.height === r.height ? o : r));
  };

  // The latest request, for callbacks that outlive a render.
  const latest = useRef({ time, revision, playing, empty });
  latest.current = { time, revision, playing, empty };

  useEffect(() => {
    wanted.current = { time, revision };
    pump();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [time, revision, empty, playing]);

  // Re-render at the new size when the window is resized (one observer for
  // the component's life, not one per render).
  useEffect(() => {
    const box = boxRef.current;
    if (!box) return;
    const ro = new ResizeObserver(() => {
      wanted.current = { time: latest.current.time, revision: latest.current.revision };
      pump();
      measure();
    });
    ro.observe(box);
    return () => ro.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // A new picture size starts from the whole picture again.
  useEffect(() => setZoom(VIEW_FIT), [settings.width, settings.height]);

  // ---- Zooming the picture ----
  useEffect(() => {
    const box = boxRef.current;
    if (!box) return;
    let pending: View | null = null;
    let frame = 0;
    const show = (v: View) => {
      pending = v;
      zoomRef.current = v;
      if (!frame)
        frame = requestAnimationFrame(() => {
          frame = 0;
          if (pending) setZoom(pending);
        });
    };
    /** A point relative to the picture's centre. */
    const fromCentre = (x: number, y: number) => {
      const b = box.getBoundingClientRect();
      const r = rectRef.current;
      return { x: x - (b.left + r.left + r.width / 2), y: y - (b.top + r.top + r.height / 2) };
    };
    const size = () => [rectRef.current.width, rectRef.current.height] as const;
    let pinch: ViewPinch | null = null;
    let pan: { id: number; x: number; y: number; v0: View } | null = null;
    let lastTap: Tap | null = null;

    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      show(zoomViewAt(zoomRef.current, wheelZoomFactor(e.deltaY, e.deltaMode), fromCentre(e.clientX, e.clientY), ...size()));
    };
    const onTouchStart = (e: TouchEvent) => {
      if (e.touches.length !== 2) return;
      pan = null;
      const [a, b] = [fromCentre(e.touches[0].clientX, e.touches[0].clientY), fromCentre(e.touches[1].clientX, e.touches[1].clientY)];
      pinch = { v0: zoomRef.current, dist0: Math.hypot(a.x - b.x, a.y - b.y), mid0: midpoint(a, b) };
      if (e.cancelable) e.preventDefault();
    };
    const onTouchMove = (e: TouchEvent) => {
      if (!pinch || e.touches.length < 2) return;
      if (e.cancelable) e.preventDefault();
      const [a, b] = [fromCentre(e.touches[0].clientX, e.touches[0].clientY), fromCentre(e.touches[1].clientX, e.touches[1].clientY)];
      show(viewPinchMove(pinch, a, b, ...size()));
    };
    const onTouchEnd = (e: TouchEvent) => {
      if (e.touches.length < 2) pinch = null;
    };
    // One finger (or the mouse) moves a zoomed-in picture around.
    const onDown = (e: PointerEvent) => {
      if (e.button !== 0 || (e.target as HTMLElement).closest("button, .sticker-box")) return;
      const tap = { at: e.timeStamp, x: e.clientX, y: e.clientY };
      if (isDoubleTap(lastTap, tap)) {
        lastTap = null;
        pan = null;
        show(doubleTapView(zoomRef.current, fromCentre(e.clientX, e.clientY), ...size()));
        return;
      }
      lastTap = tap;
      if (zoomRef.current.scale > 1) pan = { id: e.pointerId, x: e.clientX, y: e.clientY, v0: zoomRef.current };
    };
    const onMove = (e: PointerEvent) => {
      if (!pan || pinch || e.pointerId !== pan.id) return;
      show(clampView({ ...pan.v0, x: pan.v0.x + e.clientX - pan.x, y: pan.v0.y + e.clientY - pan.y }, ...size()));
    };
    const onUp = (e: PointerEvent) => {
      if (pan?.id === e.pointerId) pan = null;
    };
    const noGesture = (e: Event) => e.preventDefault();
    box.addEventListener("wheel", onWheel, { passive: false });
    box.addEventListener("touchstart", onTouchStart, { passive: false });
    box.addEventListener("touchmove", onTouchMove, { passive: false });
    box.addEventListener("touchend", onTouchEnd);
    box.addEventListener("touchcancel", onTouchEnd);
    box.addEventListener("pointerdown", onDown);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    box.addEventListener("gesturestart", noGesture);
    box.addEventListener("gesturechange", noGesture);
    return () => {
      cancelAnimationFrame(frame);
      box.removeEventListener("wheel", onWheel);
      box.removeEventListener("touchstart", onTouchStart);
      box.removeEventListener("touchmove", onTouchMove);
      box.removeEventListener("touchend", onTouchEnd);
      box.removeEventListener("touchcancel", onTouchEnd);
      box.removeEventListener("pointerdown", onDown);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      box.removeEventListener("gesturestart", noGesture);
      box.removeEventListener("gesturechange", noGesture);
    };
  }, []);

  async function pump() {
    if (busy.current || !wanted.current || latest.current.empty) return;
    const req = wanted.current;
    wanted.current = null;
    busy.current = true;
    try {
      const box = boxRef.current;
      const dpr = latest.current.playing ? 1 : window.devicePixelRatio || 1;
      const maxW = Math.max(64, Math.round((box?.clientWidth ?? 540) * dpr));
      const maxH = Math.max(64, Math.round((box?.clientHeight ?? 960) * dpr));
      const img = await api.renderFrame(req.time, maxW, maxH);
      const canvas = canvasRef.current;
      if (canvas) {
        if (canvas.width !== img.width || canvas.height !== img.height) {
          canvas.width = img.width;
          canvas.height = img.height;
        }
        canvas.getContext("2d")?.putImageData(img, 0, 0);
        measure();
      }
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      busy.current = false;
      if (wanted.current) pump();
    }
  }

  const zoomed = zoom.scale > 1;
  return (
    <div className={zoomed ? "preview zoomed" : "preview"} ref={boxRef} data-testid="preview">
      <div
        className="preview-zoom"
        style={
          zoomed
            ? { transform: `translate(${zoom.x}px, ${zoom.y}px) scale(${zoom.scale})`, transformOrigin: `${rect.left + rect.width / 2}px ${rect.top + rect.height / 2}px` }
            : undefined
        }
        data-testid="preview-zoom"
      >
        <canvas
          ref={canvasRef}
          className="preview-canvas"
          width={settings.width / 4}
          height={settings.height / 4}
          hidden={empty}
        />
        {!empty && overlay && rect.width > 0 && overlay({ ...rect, scale: zoom.scale })}
      </div>
      {zoomed && (
        <button className="chip preview-fit" onClick={() => setZoom(VIEW_FIT)} data-testid="preview-fit">
          {t("previewFit")} · {Math.round(zoom.scale * 100)}%
        </button>
      )}
      {error && <div className="preview-error">{error}</div>}
    </div>
  );
}
