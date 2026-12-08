import { describe, expect, it } from "vitest";
import {
  HOLD_MS,
  SLOP,
  VIEW_DOUBLE,
  VIEW_FIT,
  VIEW_MAX,
  ZOOM_MAX,
  ZOOM_MIN,
  anchoredScroll,
  clampView,
  classifyPress,
  doubleTapView,
  fitZoom,
  isDoubleTap,
  pinchMove,
  pinchStart,
  viewPinchMove,
  wheelZoomFactor,
  zoomViewAt,
} from "../gestureMath";

describe("wheel zoom", () => {
  it("a mouse wheel notch zooms by 1.2 either way", () => {
    expect(wheelZoomFactor(-100)).toBeCloseTo(1.2);
    expect(wheelZoomFactor(100)).toBeCloseTo(1 / 1.2);
  });

  it("a trackpad pinch's small steps zoom a little each, and add up smoothly", () => {
    const small = wheelZoomFactor(-4);
    expect(small).toBeGreaterThan(1);
    expect(small).toBeLessThan(1.01);
    // 25 steps of 4 px make one notch: the same zoom however it is sent.
    expect(small ** 25).toBeCloseTo(wheelZoomFactor(-100));
  });

  it("a huge step zooms no more than one notch", () => {
    expect(wheelZoomFactor(-5000)).toBeCloseTo(1.2);
  });

  it("lines and pages count as pixels", () => {
    expect(wheelZoomFactor(-3, 1)).toBeCloseTo(wheelZoomFactor(-48));
    expect(wheelZoomFactor(1, 2)).toBeCloseTo(1 / 1.2);
  });
});

describe("anchored zoom", () => {
  it("keeps the moment under the pointer in place", () => {
    const header = 44;
    const oldPx = 80;
    const newPx = 160;
    const scroll = 300;
    const anchor = 200;
    const seconds = (scroll + anchor - header) / oldPx;
    const next = anchoredScroll(oldPx, newPx, scroll, anchor, header);
    expect((next + anchor - header) / newPx).toBeCloseTo(seconds);
  });

  it("never scrolls before the start", () => {
    expect(anchoredScroll(80, 10, 0, 300, 44)).toBe(0);
  });
});

describe("pinch on the timeline", () => {
  const a = { x: 100, y: 50 };
  const b = { x: 200, y: 50 };

  it("spreading the fingers to twice the distance doubles the zoom", () => {
    const p = pinchStart(a, b, 80, 0, 150, 44);
    const z = pinchMove(p, { x: 50, y: 50 }, { x: 250, y: 50 }, 150, 44);
    expect(z.px).toBeCloseTo(160);
  });

  it("keeps the moment under the fingers' midpoint under it", () => {
    const p = pinchStart(a, b, 80, 400, 150, 44);
    const z = pinchMove(p, { x: 60, y: 50 }, { x: 240, y: 50 }, 150, 44);
    expect((z.scrollLeft + 150 - 44) / z.px).toBeCloseTo(p.seconds);
  });

  it("sliding both fingers scrolls", () => {
    const p = pinchStart(a, b, 80, 400, 150, 44);
    const z = pinchMove(p, { x: 50, y: 50 }, { x: 150, y: 50 }, 100, 44);
    expect(z.px).toBeCloseTo(80);
    expect(z.scrollLeft).toBeCloseTo(450);
  });

  it("stays within the zoom limits", () => {
    const p = pinchStart(a, b, 80, 0, 150);
    expect(pinchMove(p, { x: 149, y: 50 }, { x: 150, y: 50 }, 150).px).toBe(ZOOM_MIN);
    expect(pinchMove(p, { x: -5000, y: 50 }, { x: 5000, y: 50 }, 150).px).toBe(ZOOM_MAX);
  });

  it("fits a video across the width", () => {
    expect(fitZoom(30, 600)).toBe(20);
    expect(fitZoom(0, 600)).toBe(80);
    expect(fitZoom(100000, 600)).toBe(ZOOM_MIN);
  });
});

describe("tap, hold and swipe", () => {
  it("tells them apart", () => {
    expect(classifyPress(100, 2, true)).toBe("tap");
    expect(classifyPress(100, 2, false)).toBe("pending");
    expect(classifyPress(HOLD_MS, 2, false)).toBe("hold");
    expect(classifyPress(50, SLOP, false)).toBe("swipe");
    expect(classifyPress(HOLD_MS + 500, SLOP + 1, false)).toBe("swipe");
  });

  it("double taps are close in time and place", () => {
    const first = { at: 1000, x: 100, y: 100 };
    expect(isDoubleTap(first, { at: 1200, x: 110, y: 105 })).toBe(true);
    expect(isDoubleTap(first, { at: 1400, x: 100, y: 100 })).toBe(false);
    expect(isDoubleTap(first, { at: 1100, x: 200, y: 100 })).toBe(false);
    expect(isDoubleTap(null, first)).toBe(false);
  });
});

describe("zooming the preview", () => {
  const w = 200;
  const h = 400;

  it("keeps the point under the fingers still", () => {
    const at = { x: 50, y: -100 };
    const v = zoomViewAt(VIEW_FIT, 2, at, w, h);
    expect(v.scale).toBe(2);
    // Where that picture point now shows: translate + scale × point.
    expect(v.x + v.scale * at.x).toBeCloseTo(at.x);
    expect(v.y + v.scale * at.y).toBeCloseTo(at.y);
  });

  it("never shows a gap beside the picture", () => {
    const v = clampView({ scale: 2, x: 1000, y: -1000 }, w, h);
    expect(v.x).toBe(100);
    expect(v.y).toBe(-200);
  });

  it("goes no smaller than the whole picture and no bigger than the limit", () => {
    expect(zoomViewAt(VIEW_FIT, 0.5, { x: 0, y: 0 }, w, h)).toEqual(VIEW_FIT);
    expect(zoomViewAt(VIEW_FIT, 50, { x: 0, y: 0 }, w, h).scale).toBe(VIEW_MAX);
  });

  it("two fingers zoom and move together", () => {
    const p = { v0: VIEW_FIT, dist0: 100, mid0: { x: 0, y: 0 } };
    const v = viewPinchMove(p, { x: -100 + 20, y: 10 }, { x: 100 + 20, y: 10 }, w, h);
    expect(v.scale).toBeCloseTo(2);
    expect(v.x).toBeCloseTo(20);
    expect(v.y).toBeCloseTo(10);
  });

  it("a double tap zooms in there, a second one back out", () => {
    const v = doubleTapView(VIEW_FIT, { x: 40, y: 40 }, w, h);
    expect(v.scale).toBe(VIEW_DOUBLE);
    expect(doubleTapView(v, { x: 0, y: 0 }, w, h)).toEqual(VIEW_FIT);
  });
});
