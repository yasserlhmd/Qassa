import { describe, expect, it } from "vitest";
import { PlayClock } from "../playClock";
import { TICKS_PER_SECOND } from "../types";

const ms = (x: number) => (x * TICKS_PER_SECOND) / 1000;

describe("playhead follows the sound", () => {
  it("runs on the wall clock without corrections", () => {
    const c = new PlayClock(ms(2000), 0);
    expect(c.at(500)).toBe(ms(2500));
  });

  it("eases toward a small drift", () => {
    const c = new PlayClock(0, 0);
    expect(c.at(1000)).toBe(ms(1000)); // shown on screen
    c.correct(ms(960), 1000); // sound is 40 ms behind
    expect(c.at(1000)).toBe(ms(1000)); // never jumps back
    expect(c.at(1100)).toBe(ms(1090)); // a quarter of the gap closed
  });

  it("jumps to the sound after a stall", () => {
    const c = new PlayClock(0, 0);
    c.at(1000);
    c.correct(ms(500), 1000); // sound stalled half a second
    expect(c.at(1000)).toBe(ms(1000)); // holds still rather than rewinding
    expect(c.at(1600)).toBe(ms(1100));
  });

  it("catches up when the sound is ahead", () => {
    const c = new PlayClock(0, 0);
    c.correct(ms(1300), 1000);
    expect(c.at(1000)).toBe(ms(1300));
  });
});
