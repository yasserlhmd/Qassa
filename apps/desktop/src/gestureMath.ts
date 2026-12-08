// Finger and trackpad gestures, as plain numbers so they can be unit tested:
// zooming the timeline (pinch, Ctrl + wheel, a trackpad's pinch), keeping the
// spot under the fingers still while zooming, telling a tap from a hold from
// a swipe, double taps, and zooming the preview picture.

/** Timeline zoom limits, in pixels per second. */
export const ZOOM_MIN = 5;
export const ZOOM_MAX = 800;

export function clampZoom(pxPerSecond: number): number {
  return Math.min(Math.max(pxPerSecond, ZOOM_MIN), ZOOM_MAX);
}

/**
 * How much one wheel event zooms. A mouse wheel notch (about 100 px) zooms
 * by 1.2, as before; a trackpad's pinch, which the browser sends as many
 * small Ctrl + wheel steps, zooms a little per step and so follows the
 * fingers smoothly instead of jumping 20 % on every tiny step.
 * deltaMode: 0 pixels, 1 lines, 2 pages (WheelEvent.deltaMode).
 */
export function wheelZoomFactor(deltaY: number, deltaMode = 0): number {
  const px = deltaMode === 1 ? deltaY * 16 : deltaMode === 2 ? deltaY * 400 : deltaY;
  const step = Math.min(Math.max(px, -100), 100);
  return Math.exp((-step * Math.log(1.2)) / 100);
}

/**
 * The timeline's scroll position that keeps the same moment under `anchorX`
 * after the zoom changes. anchorX is measured from the timeline box's left
 * edge; `header` is the width of the track heads on the left, which do not
 * scale.
 */
export function anchoredScroll(oldPx: number, newPx: number, scrollLeft: number, anchorX: number, header = 0): number {
  const lane = scrollLeft + anchorX - header;
  return Math.max(0, (lane / oldPx) * newPx + header - anchorX);
}

export interface Pinch {
  /** Distance between the fingers when the pinch began. */
  dist0: number;
  /** Zoom when the pinch began. */
  px0: number;
  /** Seconds under the fingers' midpoint when the pinch began. */
  seconds: number;
}

export interface Point {
  x: number;
  y: number;
}

export const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);
export const midpoint = (a: Point, b: Point): Point => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });

/** A pinch on the timeline begins. midX is measured from the box's left edge. */
export function pinchStart(a: Point, b: Point, px: number, scrollLeft: number, midX: number, header = 0): Pinch {
  return { dist0: Math.max(distance(a, b), 1), px0: px, seconds: Math.max(0, (scrollLeft + midX - header) / px) };
}

/**
 * The fingers moved: the new zoom follows how far apart they are, and the
 * moment that was under them stays under their midpoint, so spreading zooms
 * in on that spot and sliding both fingers scrolls.
 */
export function pinchMove(p: Pinch, a: Point, b: Point, midX: number, header = 0): { px: number; scrollLeft: number } {
  const px = clampZoom((p.px0 * distance(a, b)) / p.dist0);
  return { px, scrollLeft: Math.max(0, p.seconds * px + header - midX) };
}

/** The zoom that shows `seconds` of video across `width` pixels. */
export function fitZoom(seconds: number, width: number): number {
  if (seconds <= 0 || width <= 0) return clampZoom(80);
  return clampZoom(width / seconds);
}

// ---- Tap, hold and swipe ----

/** A finger that moves this far (CSS px) is swiping, not tapping. */
export const SLOP = 10;
/** A finger that stays still this long (ms) is holding. */
export const HOLD_MS = 400;
/** Two taps this close in time (ms) and place (px) are a double tap. */
export const DOUBLE_MS = 300;
export const DOUBLE_PX = 30;

export type Press = "pending" | "tap" | "hold" | "swipe";

/**
 * What a finger on the screen is doing, from how long it has been down,
 * how far it has moved, and whether it has been lifted.
 */
export function classifyPress(ms: number, moved: number, lifted: boolean): Press {
  if (moved >= SLOP) return "swipe";
  if (ms >= HOLD_MS) return "hold";
  return lifted ? "tap" : "pending";
}

export interface Tap {
  at: number;
  x: number;
  y: number;
}

export function isDoubleTap(prev: Tap | null, now: Tap): boolean {
  return !!prev && now.at - prev.at <= DOUBLE_MS && Math.hypot(now.x - prev.x, now.y - prev.y) <= DOUBLE_PX;
}

// ---- Zooming the preview picture ----

/** How the preview picture is zoomed: scale, then moved by x, y (CSS px). */
export interface View {
  scale: number;
  x: number;
  y: number;
}

export const VIEW_FIT: View = { scale: 1, x: 0, y: 0 };
export const VIEW_MAX = 5;
/** A double tap zooms in this far, or back out to fit. */
export const VIEW_DOUBLE = 2.5;

/** Keeps the picture covering its box: no empty gaps when zoomed in, and
 * exactly in place when zoomed out. */
export function clampView(v: View, w: number, h: number): View {
  const scale = Math.min(Math.max(v.scale, 1), VIEW_MAX);
  if (scale <= 1.001) return VIEW_FIT;
  const mx = ((scale - 1) * w) / 2;
  const my = ((scale - 1) * h) / 2;
  return { scale, x: Math.min(Math.max(v.x, -mx), mx), y: Math.min(Math.max(v.y, -my), my) };
}

/**
 * Zoom the picture by `factor` about point `at` (relative to the picture's
 * centre, CSS px), keeping that point still under the finger. Zooming is
 * about the centre (transform-origin: center).
 */
export function zoomViewAt(v: View, factor: number, at: Point, w: number, h: number): View {
  const scale = Math.min(Math.max(v.scale * factor, 1), VIEW_MAX);
  const k = scale / v.scale;
  return clampView({ scale, x: at.x - (at.x - v.x) * k, y: at.y - (at.y - v.y) * k }, w, h);
}

export interface ViewPinch {
  v0: View;
  dist0: number;
  mid0: Point;
}

/** Two fingers on the preview: zoom with their spread, move with their midpoint. */
export function viewPinchMove(p: ViewPinch, a: Point, b: Point, w: number, h: number): View {
  const mid = midpoint(a, b);
  const zoomed = zoomViewAt(p.v0, distance(a, b) / Math.max(p.dist0, 1), p.mid0, w, h);
  return clampView({ ...zoomed, x: zoomed.x + mid.x - p.mid0.x, y: zoomed.y + mid.y - p.mid0.y }, w, h);
}

/** A double tap on the preview: in to VIEW_DOUBLE at that spot, or back to fit. */
export function doubleTapView(v: View, at: Point, w: number, h: number): View {
  return v.scale > 1.001 ? VIEW_FIT : zoomViewAt(VIEW_FIT, VIEW_DOUBLE, at, w, h);
}
