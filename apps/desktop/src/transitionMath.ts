import type { Clip, Id, Time, Track, Transition } from "./types";
import { TICKS_PER_SECOND, clipEnd } from "./types";

/** Clips closer than this touch (a millisecond), as in the engine. */
const TOUCH = TICKS_PER_SECOND / 1000;

export interface Join { out: Clip; into: Clip; at: Time }

/** Every place on a track where one clip runs straight into the next. */
export function joins(track: Track): Join[] {
  const clips = [...track.clips].sort((a, b) => a.start - b.start);
  const out: Join[] = [];
  for (let i = 1; i < clips.length; i++) {
    if (Math.abs(clipEnd(clips[i - 1]) - clips[i].start) <= TOUCH) out.push({ out: clips[i - 1], into: clips[i], at: clips[i].start });
  }
  return out;
}

/** The incoming clip of every join on the video tracks ("use on every cut"). */
export function allJoinClips(tracks: Track[]): Id[] {
  return tracks.filter((t) => t.kind === "video").flatMap((t) => joins(t).map((j) => j.into.id));
}

/** How long the transition really lasts: never longer than either clip. */
export function shownLength(j: Join, x: Transition): Time {
  return Math.min(x.duration, j.out.duration, j.into.duration);
}

export const LENGTHS = [
  { id: "short", seconds: 0.3 },
  { id: "medium", seconds: 0.6 },
  { id: "long", seconds: 1 },
] as const;

export const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3] as const;

/** "1.5×", "0.75×". */
export const speedLabel = (s: number) => `${Number(s.toFixed(2))}×`;
