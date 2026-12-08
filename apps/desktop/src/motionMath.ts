import { clipSource, clipTimeline } from "./advancedMath";
import { TICKS_PER_SECOND, type Clip, type Motion, type MotionKey, type Time } from "./types";

/** Keyframes: presets that set a clip's whole motion in one click, and
 * "change it here" edits that set one key at the playhead. Keys are in
 * source time, like the engine's. */

export const REST: Omit<MotionKey, "at"> = { scale: 1, x: 0, y: 0, opacity: 1 };

/** How the picture gets from a key to the next, as the engine does it. */
export function ease(kind: MotionKey["ease"], p: number): number {
  if (kind === "linear") return p;
  if (kind === "hold") return 0;
  return p * p * (3 - 2 * p);
}
const S = TICKS_PER_SECOND;

export const toSource = (c: Clip, t: Time): Time => clipSource(c, t);
export const toTimeline = (c: Clip, src: Time): Time => clipTimeline(c, src);
const srcEnd = (c: Clip) => toSource(c, c.start + c.duration);

const key = (at: Time, k: Partial<MotionKey> = {}): MotionKey => ({ at: Math.max(0, Math.round(at)), ...REST, ...k });

/** Smoothstep with an even zoom, the same as the engine draws it. */
export function motionAt(m: Motion | null | undefined, src: Time): Omit<MotionKey, "at"> {
  const keys = m?.keys ?? [];
  if (keys.length === 0) return REST;
  if (src <= keys[0].at) return pick(keys[0]);
  for (let i = 1; i < keys.length; i++) {
    const a = keys[i - 1];
    const b = keys[i];
    if (src < b.at) {
      const p = (src - a.at) / (b.at - a.at);
      const e = ease(a.ease, p);
      const mix = (u: number, v: number) => u + (v - u) * e;
      const out: Omit<MotionKey, "at"> = { scale: Math.exp(mix(Math.log(a.scale), Math.log(b.scale))), x: mix(a.x, b.x), y: mix(a.y, b.y), opacity: mix(a.opacity, b.opacity) };
      const turn = mix(a.rotate ?? 0, b.rotate ?? 0);
      if (turn) out.rotate = turn;
      for (const f of ["tiltX", "tiltY", "depth"] as const) {
        const v = mix(a[f] ?? 0, b[f] ?? 0);
        if (v) out[f] = v;
      }
      return out;
    }
  }
  return pick(keys[keys.length - 1]);
}
const pick = (k: MotionKey): Omit<MotionKey, "at"> => {
  const out: Omit<MotionKey, "at"> = { scale: k.scale, x: k.x, y: k.y, opacity: k.opacity };
  if (k.rotate) out.rotate = k.rotate;
  if (k.tiltX) out.tiltX = k.tiltX;
  if (k.tiltY) out.tiltY = k.tiltY;
  if (k.depth) out.depth = k.depth;
  return out;
};

/** The key at the playhead with another way of getting to the next one. */
export function withEase(m: Motion, at: Time, e: NonNullable<MotionKey["ease"]>): Motion {
  return { keys: m.keys.map((k) => (Math.abs(k.at - at) <= NEAR ? (e === "smooth" ? { ...k, ease: undefined } : { ...k, ease: e }) : k)) };
}

export type Preset = "zoomIn" | "zoomOut" | "punchIn" | "panRight" | "panLeft" | "fadeIn" | "fadeOut";
export const PRESETS: Preset[] = ["zoomIn", "punchIn", "zoomOut", "panRight", "panLeft", "fadeIn", "fadeOut"];

/** One preset's keys for this clip. "Punch in" happens at the playhead (or
 * the clip's start when the playhead is outside it). Fades are added on top
 * of the motion already there; the others replace it. */
export function preset(p: Preset, c: Clip, playhead: Time, current?: Motion | null): Motion {
  const a = c.sourceIn;
  const b = srcEnd(c);
  const len = b - a;
  switch (p) {
    case "zoomIn":
      return { keys: [key(a), key(b, { scale: 1.18 })] };
    case "zoomOut":
      return { keys: [key(a, { scale: 1.18 }), key(b)] };
    case "panRight":
      return { keys: [key(a, { scale: 1.2, x: 0.08 }), key(b, { scale: 1.2, x: -0.08 })] };
    case "panLeft":
      return { keys: [key(a, { scale: 1.2, x: -0.08 }), key(b, { scale: 1.2, x: 0.08 })] };
    case "punchIn": {
      const inside = playhead > c.start && playhead < c.start + c.duration;
      const at = inside ? toSource(c, playhead) : a + Math.min(len / 4, S);
      // A quick push (about 4 frames) that holds to the end of the clip.
      const push = Math.min(0.15 * S, Math.max(1, at - a));
      return { keys: dedupe([key(at - push), key(at, { scale: 1.3 }), key(b, { scale: 1.3 })]) };
    }
    case "fadeIn":
    case "fadeOut": {
      const d = Math.min(0.6 * S, len / 3);
      const [from, to] = p === "fadeIn" ? [a, a + d] : [b - d, b];
      const base = current?.keys.length ? current : { keys: [] };
      const at = (t: Time) => ({ ...motionAt(base, t), at: t });
      let m: Motion = { keys: base.keys.filter((k) => k.at < from - 1 || k.at > to + 1) };
      m = withKey(m, key(from, { ...at(from), opacity: p === "fadeIn" ? 0 : 1 }));
      m = withKey(m, key(to, { ...at(to), opacity: p === "fadeIn" ? 1 : 0 }));
      return m;
    }
  }
}

const dedupe = (keys: MotionKey[]) => keys.filter((k, i) => i === 0 || k.at > keys[i - 1].at);

/** Two keys closer than this are the same moment (about one frame). */
export const NEAR = Math.round(S / 30);

export function withKey(m: Motion | null | undefined, k: MotionKey): Motion {
  const keys = (m?.keys ?? []).filter((o) => Math.abs(o.at - k.at) > NEAR);
  return { keys: [...keys, k].sort((x, y) => x.at - y.at) };
}

export function withoutKey(m: Motion, at: Time): Motion | null {
  const keys = m.keys.filter((o) => Math.abs(o.at - at) > NEAR);
  return keys.length ? { keys } : null;
}

/** Changing a slider at the playhead: one key there with the new value.
 * With no keys yet, the clip also gets a resting key at its start so the
 * change moves in from how it was, instead of jumping for the whole clip. */
export function changeHere(m: Motion | null | undefined, c: Clip, playhead: Time, change: Partial<Omit<MotionKey, "at">>): Motion {
  const src = toSource(c, Math.min(Math.max(playhead, c.start), c.start + c.duration));
  const now = motionAt(m, src);
  let base: Motion | null | undefined = m;
  if (!m?.keys.length && src - c.sourceIn > NEAR) base = { keys: [key(c.sourceIn)] };
  const here = keyHere(m, c, playhead);
  const next = key(src, { ...now, ...change });
  if (here?.ease) next.ease = here.ease;
  if (!next.rotate) delete next.rotate;
  return withKey(base, next);
}

/** The key under the playhead, if any. */
export const keyHere = (m: Motion | null | undefined, c: Clip, playhead: Time) =>
  m?.keys.find((k) => Math.abs(k.at - toSource(c, playhead)) <= NEAR) ?? null;

export const isStill = (m: Motion | null | undefined) =>
  !m || m.keys.every((k) => Math.abs(k.scale - 1) < 1e-4 && Math.abs(k.x) < 1e-4 && Math.abs(k.y) < 1e-4 && Math.abs(k.opacity - 1) < 1e-4 && Math.abs(k.rotate ?? 0) < 1e-3 && !k.tiltX && !k.tiltY && !k.depth);

/** Where the keys sit on the timeline, for the diamonds on a clip (0..1). */
export const keySpots = (c: Clip) =>
  (c.motion?.keys ?? []).map((k) => (toTimeline(c, k.at) - c.start) / c.duration).filter((f) => f >= -0.001 && f <= 1.001);

/** CSS for the preview so a change shows before the engine draws it. */
export const cssOf = (k: Omit<MotionKey, "at">) =>
  `${k.tiltX || k.tiltY ? "perspective(1400px) " : ""}translate(${k.x * 100}%, ${k.y * 100}%) scale(${k.scale / (1 + (k.depth ?? 0))})${k.rotate ? ` rotate(${k.rotate}deg)` : ""}${k.tiltY ? ` rotateY(${k.tiltY}deg)` : ""}${k.tiltX ? ` rotateX(${k.tiltX}deg)` : ""}`;
