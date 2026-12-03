import { describe, expect, it } from "vitest";
import type { TextWord } from "../api";
import { selected, shortSeconds, textItems, wordAt } from "../textMath";
import { TICKS_PER_SECOND } from "../types";

const s = (x: number) => Math.round(x * TICKS_PER_SECOND);
const w = (text: string, a: number, b: number): TextWord => ({ asset: "a", index: 0, text, start: s(a), end: s(b), filler: false });
const words = [w("one", 0, 0.4), w("two", 0.5, 0.9), w("three", 1.8, 2.2), w("four", 5, 5.4)];

describe("text panel", () => {
  it("marks pauses and starts paragraphs after long silences", () => {
    expect(textItems(words)).toEqual([
      { kind: "word", i: 0 },
      { kind: "word", i: 1 },
      { kind: "pause", seconds: 0.9 },
      { kind: "word", i: 2 },
      { kind: "break" },
      { kind: "word", i: 3 },
    ]);
    expect(textItems([])).toEqual([]);
  });

  it("orders a selection made backwards", () => {
    expect(selected({ anchor: 3, focus: 1 })).toEqual([1, 3]);
    expect(selected(null)).toBeNull();
  });

  it("finds the word at a time", () => {
    expect(wordAt(words, s(-1))).toBe(-1);
    expect(wordAt(words, s(0.6))).toBe(1);
    expect(wordAt(words, s(3))).toBe(2);
    expect(wordAt(words, s(9))).toBe(3);
    expect(wordAt([], 0)).toBe(-1);
  });

  it("writes short seconds", () => {
    expect(shortSeconds(s(4.24))).toBe("4.2");
    expect(shortSeconds(s(3))).toBe("3");
  });
});
