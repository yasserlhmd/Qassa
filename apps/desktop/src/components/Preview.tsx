import { type ReactNode, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Settings, Time } from "../types";

interface Props {
  time: Time;
  revision: number;
  settings: Settings;
  empty: boolean;
  /** While playing, frames are drawn at screen pixels (not the sharper
   *  high-DPI size): a quarter of the work on most laptops, so playback keeps
   *  up. The sharp frame comes back on pause. */
  playing?: boolean;
  /** Drawn over the picture, given where the picture sits in the box. */
  overlay?: (r: { left: number; top: number; width: number; height: number }) => ReactNode;
}

/**
 * Shows the composited frame at `time`. Only one frame request is in flight
 * at a time; if the time changes meanwhile, the latest time is fetched next,
 * so slow decoding drops frames instead of piling up requests.
 */
export function Preview({ time, revision, settings, empty, playing = false, overlay }: Props) {
  const boxRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const busy = useRef(false);
  const wanted = useRef<{ time: Time; revision: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rect, setRect] = useState({ left: 0, top: 0, width: 0, height: 0 });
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

  return (
    <div className="preview" ref={boxRef}>
      <canvas
        ref={canvasRef}
        className="preview-canvas"
        width={settings.width / 4}
        height={settings.height / 4}
        hidden={empty}
      />
      {!empty && overlay && rect.width > 0 && overlay(rect)}
      {error && <div className="preview-error">{error}</div>}
    </div>
  );
}
