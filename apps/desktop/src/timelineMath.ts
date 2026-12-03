// Pure timeline calculations used by the UI, kept apart so they can be unit tested.
import type { Clip, Id, Timeline, Time } from "./types";
import { TICKS_PER_SECOND, clipEnd } from "./types";

/** Shortest clip a trim may leave. */
export const MIN_CLIP = TICKS_PER_SECOND / 10;

/** Moves `t` to the nearest snap point (start, playhead, other clips' edges)
 * when it is within `snapPx` pixels at the given zoom. */
export function snap(t: Time, tl: Timeline, playhead: Time, ignore: Id, pxPerSecond: number, snapPx = 8): Time {
  const targets = [0, playhead];
  for (const tr of tl.tracks)
    for (const c of tr.clips) if (c.id !== ignore) targets.push(c.start, clipEnd(c));
  let best = t;
  let bestDist = (snapPx / pxPerSecond) * TICKS_PER_SECOND;
  for (const s of targets) {
    const d = Math.abs(s - t);
    if (d < bestDist) {
      best = s;
      bestDist = d;
    }
  }
  return best;
}

/** New start when a clip is dragged by `dt`: either its start or its end snaps. */
export function dragStart(clip: Clip, dt: Time, tl: Timeline, playhead: Time, pxPerSecond: number): Time {
  const start = Math.max(0, clip.start + dt);
  const byStart = snap(start, tl, playhead, clip.id, pxPerSecond);
  const byEnd = snap(start + clip.duration, tl, playhead, clip.id, pxPerSecond) - clip.duration;
  return Math.max(0, byStart !== start ? byStart : byEnd);
}

/** New start when the left edge is dragged by `dt`: not before the media begins,
 * not past the clip's end. */
export function trimStartTo(clip: Clip, dt: Time, tl: Timeline, playhead: Time, pxPerSecond: number): Time {
  const minStart = Math.max(0, clip.start - clip.sourceIn);
  const t = snap(clip.start + dt, tl, playhead, clip.id, pxPerSecond);
  return Math.min(Math.max(t, minStart), clipEnd(clip) - MIN_CLIP);
}

/** New end when the right edge is dragged by `dt`: not past the end of the media
 * (images can be any length), not before the clip's start. */
export function trimEndTo(clip: Clip, dt: Time, tl: Timeline, playhead: Time, pxPerSecond: number): Time {
  const asset = tl.assets[clip.asset];
  const maxEnd = asset && asset.kind !== "image" ? clip.start + (asset.duration - clip.sourceIn) : Number.MAX_SAFE_INTEGER;
  const t = snap(clipEnd(clip) + dt, tl, playhead, clip.id, pxPerSecond);
  return Math.max(Math.min(t, maxEnd), clip.start + MIN_CLIP);
}

/** Clips that "split" should cut: the selected clips under the playhead, or
 * when none of those is selected, every clip under it. Locked tracks are skipped. */
export function splitTargets(tl: Timeline, playhead: Time, selected: Id[]): Clip[] {
  const under = tl.tracks
    .filter((t) => !t.locked)
    .flatMap((t) => t.clips)
    .filter((c) => c.start < playhead && playhead < clipEnd(c));
  const chosen = under.filter((c) => selected.includes(c.id));
  return chosen.length ? chosen : under;
}

/** Ruler label spacing in seconds that keeps labels at least `minPx` apart. */
export function rulerStep(pxPerSecond: number, minPx = 80): number {
  const steps = [0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600];
  return steps.find((s) => s * pxPerSecond >= minPx) ?? 1200;
}
