import { beforeEach, describe, expect, it } from "vitest";
import { currentHook, hookLetter, saveTries, savedTries, startTries, triesToMake } from "../hookMath";
import { TICKS_PER_SECOND, type Title } from "../types";
import { memoryStorage } from "./memoryStorage";

const title = (text: string, start: number, look: Title["look"] = "hook"): Title => ({ id: text, text, start: start * TICKS_PER_SECOND, duration: 3 * TICKS_PER_SECOND, look });

describe("try two hooks", () => {
  beforeEach(() => {
    globalThis.localStorage = memoryStorage();
  });

  it("letters the versions", () => {
    expect([0, 1, 2, 3].map(hookLetter).join("")).toBe("ABCD");
  });

  it("finds the video's hook in its opening, as the export does", () => {
    expect(currentHook([title("Late hook", 4), title("Banner", 0.5, "banner")])).toBe("Banner");
    expect(currentHook([title("Banner", 0.5, "banner"), title("Hook", 1.5)])).toBe("Hook");
    expect(currentHook([title("Note", 1.5, "note")])).toBe("");
    expect(currentHook(undefined)).toBe("");
  });

  it("sends only hooks that change something, and none when there is just one", () => {
    expect(triesToMake([{ text: "Mine", opening: null }, { text: "  ", opening: null }])).toEqual([]);
    expect(triesToMake([{ text: "", opening: null }, { text: " Wait for it ", opening: null }])).toEqual([
      { text: "", opening: null, letter: "A" },
      { text: "Wait for it", opening: null, letter: "B" },
    ]);
    expect(triesToMake([{ text: "", opening: null }, { text: "", opening: "/b.mp4" }, { text: "", opening: null }])).toHaveLength(2);
    // An empty try in the middle is left out, and the one after keeps its letter C.
    expect(triesToMake([{ text: "A one", opening: null }, { text: "", opening: null }, { text: "C one", opening: null }]).map((h) => h.letter)).toEqual(["A", "C"]);
  });

  it("starts from the video's hook and the hooks Make an ad saved", () => {
    expect(startTries("Own", [])).toEqual([{ text: "Own", opening: null }, { text: "", opening: null }]);
    saveTries("/p/Ad.qassa", ["Own", "Second hook", "هل تعرف؟"]);
    expect(savedTries("/p/Ad.qassa")).toEqual(["Own", "Second hook", "هل تعرف؟"]);
    expect(startTries("Own", savedTries("/p/Ad.qassa")).map((h) => h.text)).toEqual(["Own", "Second hook", "هل تعرف؟"]);
    expect(savedTries(null)).toEqual([]);
    expect(savedTries("/other.qassa")).toEqual([]);
  });
});
