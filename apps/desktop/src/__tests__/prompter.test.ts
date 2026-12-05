import { describe, expect, it } from "vitest";
import { clamp, countWords, escapeCloses, nextOffset, pixelsPerSecond, readClock, readSeconds, recordingExt, serialQueue, shapeOf, wordsPerLine } from "../prompterMath";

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

describe("recording from the teleprompter", () => {
  it("names the file ending and the video shape", () => {
    expect(recordingExt("video/mp4;codecs=avc1")).toBe("mp4");
    expect(recordingExt("video/webm;codecs=vp9,opus")).toBe("webm");
    expect(recordingExt("")).toBe("webm");
    expect(shapeOf(1920, 1080)).toBe("landscape");
    expect(shapeOf(720, 1280)).toBe("vertical");
    expect(shapeOf(800, 800)).toBe("square");
    expect(shapeOf(undefined, 720)).toBe("landscape");
  });

  it("does not close on Escape while typing or recording", () => {
    expect(escapeCloses("DIV", false)).toBe(true);
    expect(escapeCloses(undefined, false)).toBe(true);
    expect(escapeCloses("TEXTAREA", false)).toBe(false);
    expect(escapeCloses("input", false)).toBe(false);
    expect(escapeCloses("BUTTON", true)).toBe(false);
  });

  it("sends pieces in order, one at a time, and stops after a failure", async () => {
    const seen: number[] = [];
    const q = serialQueue();
    let running = 0;
    for (const n of [1, 2, 3]) {
      q.push(async () => {
        running++;
        expect(running).toBe(1);
        await new Promise((r) => setTimeout(r, 4 - n));
        seen.push(n);
        running--;
      });
    }
    expect(await q.end()).toEqual({ ok: true });
    expect(seen).toEqual([1, 2, 3]);

    const bad = serialQueue();
    const after: number[] = [];
    bad.push(async () => after.push(1));
    bad.push(async () => {
      throw new Error("disk full");
    });
    bad.push(async () => after.push(3));
    const r = await bad.end();
    expect(r.ok).toBe(false);
    expect(!r.ok && (r.error as Error).message).toBe("disk full");
    expect(after).toEqual([1]);
  });
});
