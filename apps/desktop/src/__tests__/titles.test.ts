import { describe, expect, it } from "vitest";
import { TEMPLATES, cleanHandle, isHex, newTitle, titleAt } from "../titlesMath";
import { TICKS_PER_SECOND } from "../types";
import { translate } from "../i18n";

const s = (x: number) => Math.round(x * TICKS_PER_SECOND);

describe("new titles", () => {
  it("start at the playhead and last the chosen time", () => {
    const t = newTitle("a", "  Hello  ", s(4), "hook", 3, s(30));
    expect(t).toEqual({ id: "a", text: "Hello", start: s(4), duration: s(3), look: "hook" });
  });
  it("stay inside the video, even at its very end", () => {
    const near = newTitle("a", "x", s(29), "note", 3, s(30));
    expect(near.start + near.duration).toBe(s(30));
    const past = newTitle("b", "x", s(40), "note", 3, s(30));
    expect(past.start).toBe(s(29.5));
    expect(past.duration).toBe(s(0.5));
  });
  it("the latest title wins where two overlap", () => {
    const a = newTitle("a", "a", s(0), "hook", 5, s(30));
    const b = newTitle("b", "b", s(2), "banner", 2, s(30));
    expect(titleAt([a, b], s(3))?.id).toBe("b");
    expect(titleAt([a, b], s(4.5))?.id).toBe("a");
    expect(titleAt([a, b], s(6))).toBeUndefined();
  });
});

describe("brand kit", () => {
  it("adds @ to a bare handle and leaves names with spaces alone", () => {
    expect(cleanHandle(" yaser ")).toBe("@yaser");
    expect(cleanHandle("@qassa")).toBe("@qassa");
    expect(cleanHandle("Yaser Ahmed")).toBe("Yaser Ahmed");
    expect(cleanHandle("")).toBe("");
  });
  it("only takes full #rrggbb colours", () => {
    expect(isHex("#12ab9F")).toBe(true);
    expect(isHex("#fff")).toBe(false);
    expect(isHex("red")).toBe(false);
  });
});

describe("templates", () => {
  it("have caption styles the engine accepts", () => {
    for (const tpl of TEMPLATES) {
      expect(tpl.captions.size).toBeGreaterThanOrEqual(0.4);
      expect(tpl.captions.size).toBeLessThanOrEqual(3);
      expect(tpl.captions.maxWords).toBeGreaterThanOrEqual(1);
      expect(tpl.captions.maxWords).toBeLessThanOrEqual(12);
    }
    expect(new Set(TEMPLATES.map((t) => t.id)).size).toBe(TEMPLATES.length);
  });
  it("are named in both languages", () => {
    for (const tpl of TEMPLATES) {
      for (const lang of ["en", "ar"] as const) {
        expect(translate(lang, tpl.title)).not.toBe(tpl.title);
        expect(translate(lang, tpl.hint).length).toBeGreaterThan(5);
      }
    }
  });
});
