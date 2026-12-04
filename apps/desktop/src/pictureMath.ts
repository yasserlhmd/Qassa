import type { Picture } from "./types";

/** Crop and turn: one popover for the selected clips. Crops are in the
 * source's own sides (before turning), like the engine's. */

export const PLAIN: Picture = { rotate: 0, flipX: false, flipY: false, crop: [0, 0, 0, 0] };

export const isPlain = (p: Picture | null | undefined) =>
  !p || (p.rotate === 0 && !p.flipX && !p.flipY && p.crop.every((c) => c < 1e-4));

export const turned = (p: Picture) => p.rotate % 180 === 90;

/** A quarter turn left or right. The crop turns with the picture. */
export function turn(p: Picture, dir: 1 | -1): Picture {
  return { ...p, rotate: (((p.rotate + dir * 90) % 360) + 360) % 360 };
}

export const mirror = (p: Picture): Picture => (turned(p) ? { ...p, flipY: !p.flipY } : { ...p, flipX: !p.flipX });
export const upsideDown = (p: Picture): Picture => (turned(p) ? { ...p, flipX: !p.flipX } : { ...p, flipY: !p.flipY });

export type Shape = "free" | "9:16" | "1:1" | "4:5" | "16:9";
export const SHAPES: Shape[] = ["free", "9:16", "1:1", "4:5", "16:9"];
const RATIO: Record<Exclude<Shape, "free">, number> = { "9:16": 9 / 16, "1:1": 1, "4:5": 4 / 5, "16:9": 16 / 9 };

/** A centred crop that makes the shown picture (after turning) this shape.
 * "free" takes the crop off. */
export function shaped(p: Picture, shape: Shape, w: number, h: number): Picture {
  if (shape === "free" || w <= 0 || h <= 0) return { ...p, crop: [0, 0, 0, 0] };
  const [sw, sh] = turned(p) ? [h, w] : [w, h];
  const want = RATIO[shape];
  const have = sw / sh;
  // Part of the shown width (or height) to keep.
  const keepX = want < have ? want / have : 1;
  const keepY = want > have ? have / want : 1;
  const sideX = (1 - keepX) / 2;
  const sideY = (1 - keepY) / 2;
  // Shown x is the source's x unless turned a quarter.
  const [cx, cy] = turned(p) ? [sideY, sideX] : [sideX, sideY];
  return { ...p, crop: [round(cx), round(cy), round(cx), round(cy)] };
}

/** Which shape the crop makes now, if it is one of ours. */
export function shapeOf(p: Picture | null | undefined, w: number, h: number): Shape | null {
  if (!p || p.crop.every((c) => c < 1e-4)) return "free";
  for (const s of SHAPES.slice(1)) {
    const q = shaped(p, s, w, h);
    if (q.crop.every((c, i) => Math.abs(c - p.crop[i]) < 0.002)) return s;
  }
  return null;
}

const round = (x: number) => Math.round(x * 10000) / 10000;
