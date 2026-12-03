// The playhead during playback: runs on the wall clock for smooth frames,
// and is steered toward the audio clock so the picture stays on the sound.
import type { Time } from "./types";
import { TICKS_PER_SECOND } from "./types";

const TICKS_PER_MS = TICKS_PER_SECOND / 1000;
/** Bigger gaps than this jump straight to the sound (a stall, a slow start). */
const SNAP_MS = 150;
/** Share of a small gap closed per correction, so steering is invisible. */
const EASE = 0.25;

export class PlayClock {
  private offsetMs = 0;
  private last: Time;

  constructor(
    private readonly from: Time,
    private readonly startMs: number,
  ) {
    this.last = from;
  }

  /** Playhead at `nowMs` (performance.now()). Never goes backwards. */
  at(nowMs: number): Time {
    const t = this.raw(nowMs);
    if (t > this.last) this.last = t;
    return this.last;
  }

  /** The sound was at `audio` at `atMs`; steer toward it. */
  correct(audio: Time, atMs: number) {
    const gapMs = (audio - this.raw(atMs)) / TICKS_PER_MS;
    this.offsetMs += Math.abs(gapMs) > SNAP_MS ? gapMs : gapMs * EASE;
  }

  private raw(nowMs: number): Time {
    return this.from + Math.round((nowMs - this.startMs + this.offsetMs) * TICKS_PER_MS);
  }
}
