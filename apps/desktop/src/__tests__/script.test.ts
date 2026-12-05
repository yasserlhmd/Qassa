import { beforeEach, describe, expect, it } from "vitest";
import { keepScript, pastedScript, problemLines, refilm } from "../scriptMath";
import type { ScriptLine } from "../api";
import { memoryStorage } from "./memoryStorage";

const line = (index: number, status: ScriptLine["status"], from: number, to: number, text = `Line ${index}`): ScriptLine => ({ index, text, status, said: 0, words: 2, from, to });

describe("script-true captions", () => {
  beforeEach(() => {
    globalThis.localStorage = memoryStorage();
  });

  it("lists only skipped and unclear lines", () => {
    const lines = [line(0, "good", 0, 10), line(1, "skipped", 10, 10), line(2, "unclear", 10, 20)];
    expect(problemLines(lines).map((l) => l.index)).toEqual([1, 2]);
  });

  it("films the picked lines in script order, one per line, with their places", () => {
    const lines = [line(0, "good", 0, 10), line(1, "skipped", 10, 10, "مرحبًا بكم"), line(2, "unclear", 12, 20, "Second, here.")];
    const r = refilm(lines, [2, 1]);
    expect(r.script).toBe("مرحبًا بكم\nSecond, here.");
    expect(r.splice).toEqual([
      { text: "مرحبًا بكم", from: 10, to: 10 },
      { text: "Second, here.", from: 12, to: 20 },
    ]);
    expect(refilm(lines, []).script).toBe("");
  });

  it("remembers a pasted script per file, keeping the last twenty", () => {
    expect(pastedScript("/a.mp4")).toBe("");
    keepScript("/a.mp4", "Hello there.");
    expect(pastedScript("/a.mp4")).toBe("Hello there.");
    for (let i = 0; i < 25; i++) keepScript(`/f${i}.mp4`, `s${i}`);
    expect(pastedScript("/a.mp4")).toBe("");
    expect(pastedScript("/f24.mp4")).toBe("s24");
    expect(pastedScript("/f5.mp4")).toBe("s5");
    expect(pastedScript("/f4.mp4")).toBe("");
  });
});
