import { describe, expect, it } from "vitest";
import { moveCommand, partAt, type Outline } from "../outlineMath";
import { sortSignals } from "../shortsMath";

const S = 705_600_000;
const o: Outline = {
  parts: [
    { start: 0, end: 10 * S, title: "a", words: 20 },
    { start: 10 * S, end: 25 * S, title: "b", words: 30 },
    { start: 25 * S, end: 40 * S, title: "c", words: 30 },
  ],
  tracks: ["v1"],
};

describe("story outline", () => {
  it("moves a part before the one above or after the one below", () => {
    expect(moveCommand(o, 1, -1)).toEqual({ command: "moveSpan", from: 10 * S, to: 25 * S, at: 0, tracks: ["v1"] });
    expect(moveCommand(o, 1, 1)).toEqual({ command: "moveSpan", from: 10 * S, to: 25 * S, at: 40 * S, tracks: ["v1"] });
  });
  it("cannot move past the ends", () => {
    expect(moveCommand(o, 0, -1)).toBeNull();
    expect(moveCommand(o, 2, 1)).toBeNull();
  });
  it("knows which part is playing, including the very end", () => {
    expect(partAt(o.parts, 12 * S)).toBe(1);
    expect(partAt(o.parts, 40 * S)).toBe(2);
  });
});

describe("honest labels", () => {
  it("splits warnings from praise", () => {
    expect(sortSignals(["opensWithQuestion", "longPause", "endsCleanly"])).toEqual({
      good: ["opensWithQuestion", "endsCleanly"],
      bad: ["longPause"],
    });
  });
});

describe("after a move", () => {
  it("shows the swap with names and lengths kept", async () => {
    const { swapped } = await import("../outlineMath");
    const s = swapped(o, 1, -1);
    expect(s.parts.map((p) => p.title)).toEqual(["b", "a", "c"]);
    expect(s.parts[0]).toMatchObject({ start: 0, end: 15 * S });
    expect(s.parts[1]).toMatchObject({ start: 15 * S, end: 25 * S });
    expect(swapped(o, 1, 1).parts.map((p) => p.title)).toEqual(["a", "c", "b"]);
  });
});
