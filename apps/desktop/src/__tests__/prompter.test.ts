import { describe, expect, it } from "vitest";
import { clamp, countWords, nextOffset, pixelsPerSecond, readClock, readSeconds, wordsPerLine } from "../prompterMath";

describe("reading from a script", () => {
  it("counts words in English and Arabic", () => {
    expect(countWords("")).toBe(0);
    expect(countWords("   \n ")).toBe(0);
    expect(countWords("Hello there,  friends!\nWelcome.")).toBe(4);
    expect(countWords("أهلاً بكم في قصّة")).toBe(4);
  });

  it("says how long the script takes to read", () => {
    expect(readSeconds(130, 130)).toBe(60);
    expect(readSeconds(65, 130)).toBe(30);
    expect(readSeconds(0, 130)).toBe(0);
    expect(readSeconds(10, 0)).toBe(0);
    expect(readClock(65)).toBe("1:05");
    expect(readClock(0.2)).toBe("0:01");
    expect(readClock(0)).toBe("0:00");
  });

  it("moves the words at the reading speed", () => {
    // 600 words in 100 lines of 60 px: 6 words a line.
    expect(wordsPerLine(600, 6000, 60)).toBe(6);
    expect(wordsPerLine(5, 10, 60)).toBe(5);
    // 120 wpm is 2 words a second, a third of a line: 20 px a second.
    expect(pixelsPerSecond(120, 6, 60)).toBeCloseTo(20);
    expect(pixelsPerSecond(0, 6, 60)).toBe(0);
    expect(pixelsPerSecond(120, 0, 60)).toBe(0);
  });

  it("scrolls forward and stops at the end", () => {
    expect(nextOffset(0, 0.5, 20, 100)).toBe(10);
    expect(nextOffset(95, 1, 20, 100)).toBe(100);
    expect(nextOffset(10, -1, 20, 100)).toBe(10);
    expect(nextOffset(0, 1, 20, -5)).toBe(0);
  });

  it("keeps settings in range", () => {
    expect(clamp(500, 60, 260)).toBe(260);
    expect(clamp(Number.NaN, 60, 260)).toBe(60);
    expect(clamp(130, 60, 260)).toBe(130);
  });
});
