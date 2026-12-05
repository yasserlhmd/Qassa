import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { fillPattern, newOverlay, posOf, quickWords, timing } from "../libraryMath";
import { fold, matches, search } from "../librarySearch";
import type { LibraryItem } from "../types";
import { TICKS_PER_SECOND } from "../types";

const S = TICKS_PER_SECOND;
const manifest = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../assets/library/manifest.json"), "utf8")) as { items: LibraryItem[] };
const byId = (id: string) => {
  const item = manifest.items.find((i) => i.id === id);
  if (!item) throw new Error(`no ${id} in the manifest`);
  return item;
};

const item = (over: Partial<LibraryItem> = {}): LibraryItem => ({
  id: "shape-x",
  kind: "shape",
  name: { en: "Speech bubble", ar: "فقاعة كلام" },
  tags: { en: ["Talk", "say"], ar: ["كلام", "حوار"] },
  file: "shapes/x.svg",
  licence: "CC0-1.0",
  author: "Qassa contributors",
  attribution: null,
  ...over,
});

describe("library search", () => {
  it("ignores case and Arabic marks", () => {
    expect(fold("  Hello  WORLD ")).toBe("hello world");
    expect(fold("بَعْدَ")).toBe("بعد");
    expect(fold("أإآ")).toBe("ااا");
    expect(fold("سنةٌ")).toBe("سنه");
  });

  it("matches names and tags in both languages", () => {
    const x = item();
    expect(matches(x, "")).toBe(true);
    expect(matches(x, "BUBBLE")).toBe(true);
    expect(matches(x, "talk")).toBe(true);
    expect(matches(x, "حِوار")).toBe(true);
    expect(matches(x, "فقاعة")).toBe(true);
    expect(matches(x, "الحوار")).toBe(true);
    expect(matches(x, "speech say")).toBe(true);
    expect(matches(x, "speech dance")).toBe(false);
  });

  it("finds the time cards for 'later' and 'بعد'", () => {
    const later = search(manifest.items, "later").map((i) => i.id);
    expect(later).toContain("card-time-later-sunny");
    expect(search(manifest.items, "بَعد").map((i) => i.id)).toContain("card-time-later-sunny");
  });
});

describe("new library items", () => {
  it("fills the frame for cards, with the item's length and words", () => {
    const card = byId("card-time-later-sunny");
    const o = newOverlay("o1", card, "ar", 2 * S, 30 * S);
    expect(o).toMatchObject({ id: "o1", item: card.id, file: card.file, x: 0.5, y: 0.5, size: 1, full: true, start: 2 * S, duration: 2.5 * S, fixedColours: false });
    expect(o.texts).toEqual({ text: "بعد ألف سنة" });
    expect(o.fields).toEqual([{ id: "text", maxLines: 2, w: 800, size: 110 }]);
    expect(newOverlay("o2", card, "en", 0, 30 * S).texts).toEqual({ text: "1000 years later" });
  });

  it("puts each kind in its place", () => {
    expect(newOverlay("a", byId("shape-pill"), "en", 0, 10 * S)).toMatchObject({ size: 0.4, y: 0.5, full: false, duration: 3 * S });
    expect(newOverlay("a", byId("shape-pill"), "en", 0, 10 * S).texts).toBeUndefined();
    expect(newOverlay("a", byId("sticker-palm"), "en", 0, 10 * S)).toMatchObject({ size: 0.25, fixedColours: true });
    expect(newOverlay("a", byId("cta-follow"), "en", 0, 10 * S)).toMatchObject({ size: 0.5, y: 0.78 });
    expect(newOverlay("a", byId("holder-lower-third-bar"), "en", 0, 10 * S)).toMatchObject({ size: 0.85, y: 0.8 });
    expect(newOverlay("a", byId("holder-quote-frame"), "en", 0, 10 * S)).toMatchObject({ size: 0.85, y: 0.5 });
    expect(newOverlay("a", byId("intro-glitch-title"), "en", 0, 10 * S)).toMatchObject({ full: true, size: 1, duration: 2 * S });
  });

  it("ends with the video when it can", () => {
    const x = item();
    expect(timing(x, 9 * S, 10 * S)).toEqual({ start: 9 * S, duration: 1 * S });
    expect(timing(x, 9.8 * S, 10 * S)).toEqual({ start: 9 * S, duration: 1 * S });
    expect(timing(x, 0, 0.5 * S)).toEqual({ start: 0, duration: 0.5 * S });
    expect(timing(x, 4 * S, 0)).toEqual({ start: 4 * S, duration: 3 * S });
  });

  it("picks the nearest position", () => {
    expect(posOf(0.1)).toBe("top");
    expect(posOf(0.55)).toBe("middle");
    expect(posOf(0.78)).toBe("bottom");
  });
});

describe("quick words for time cards", () => {
  const pattern = byId("card-time-later-sunny").pattern;

  it("counts in English", () => {
    expect(fillPattern(pattern, "en", 1000, "year")).toBe("1000 years later");
    expect(fillPattern(pattern, "en", 1, "week")).toBe("One week later");
    expect(fillPattern(pattern, "en", 2, "hour")).toBe("2 hours later");
  });

  it("counts in Arabic the way people say it", () => {
    expect(fillPattern(pattern, "ar", 1, "year")).toBe("بعد سنة");
    expect(fillPattern(pattern, "ar", 2, "year")).toBe("بعد سنتين");
    expect(fillPattern(pattern, "ar", 3, "year")).toBe("بعد ٣ سنوات");
    expect(fillPattern(pattern, "ar", 100, "year")).toBe("بعد ١٠٠ سنة");
    expect(fillPattern(pattern, "ar", 1000, "year")).toBe("بعد ألف سنة");
    expect(fillPattern(pattern, "ar", 2, "hour")).toBe("بعد ساعتين");
  });

  it("offers a few values, and day counters too", () => {
    expect(quickWords(pattern, "en")).toContain("1000 years later");
    expect(quickWords(pattern, "ar")).toContain("بعد ساعتين");
    const day = byId("card-day-n-vhs").pattern;
    expect(quickWords(day, "en")).toEqual(["Day 1", "Day 2", "Day 7", "Day 30", "Day 100"]);
    expect(quickWords(day, "ar")[0]).toBe("اليوم ١");
    expect(quickWords(undefined, "en")).toEqual([]);
    expect(quickWords({ nope: 1 }, "en")).toEqual([]);
  });
});
