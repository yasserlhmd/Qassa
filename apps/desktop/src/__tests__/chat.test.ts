import { describe, expect, it } from "vitest";
import { beatError, captionsNeed, resultText, stepName, SUGGESTIONS } from "../chatMath";
import { translate, type Key } from "../i18n";

const en = (key: Key, vars?: Record<string, string | number>) => translate("en", key, vars);
const ar = (key: Key, vars?: Record<string, string | number>) => translate("ar", key, vars);

describe("chat steps in plain words", () => {
  it("names steps with their values", () => {
    expect(stepName(en, { tool: "captions", value: "ar" })).toBe("Add Arabic captions");
    expect(stepName(en, { tool: "music", value: "upbeat" })).toBe("Add Upbeat music");
    expect(stepName(en, { tool: "speed", value: "9" })).toBe("Play at 3× speed");
    expect(stepName(en, { tool: "title", value: "Best coffee" })).toBe("Add the title “Best coffee”");
    expect(stepName(en, { tool: "pauses" })).toBe("Remove pauses");
    expect(stepName(ar, { tool: "vertical" })).toBe("جعله طولياً");
    expect(stepName(en, { tool: "somethingNew" })).toBe("somethingNew");
  });

  it("says what happened", () => {
    expect(resultText(en, { ok: true, undoable: true, note: "found:4" })).toBe("4 found and removed");
    expect(resultText(en, { ok: true, undoable: true })).toBe("");
    expect(resultText(en, { ok: false, error: "needWords" })).toMatch(/listen first/);
    expect(resultText(en, { ok: false, error: "disk full" })).toBe("disk full");
    expect(resultText(en, { ok: true, undoable: true, note: "bpm:120" })).toMatch(/beat \(120 beats a minute\)/);
    expect(resultText(en, { ok: false, error: "needMusic" })).toBe("Add music first");
  });

  it("turns beat-cut failures into words both languages have", () => {
    expect(beatError("add music first")).toBe("needMusic");
    expect(beatError("Error: no clear beat in the music")).toBe("noBeat");
    expect(beatError("add two or more clips first")).toBe("needClips");
    expect(beatError("disk full")).toBeNull();
  });

  it("offers suggestions in both languages", () => {
    expect(SUGGESTIONS.en).toHaveLength(4);
    expect(SUGGESTIONS.ar).toHaveLength(4);
  });
});

describe("add captions in a language when some are there already", () => {
  const words = (language: string) => ({ language, words: [] });
  const tl = (o: Record<string, unknown>) => ({ tracks: [], assets: {}, ...o }) as never;
  const style = (enabled: boolean, translated = false) => ({ enabled, translated, look: "clean", place: "bottom", size: 1, maxWords: 4 });
  it("Arabic captions over English speech means translating, not 'already there'", () => {
    expect(captionsNeed(tl({ transcripts: { a: words("en") }, captions: style(true) }), "ar")).toBe("translate");
  });
  it("the same language already on screen is already there; off is turned on", () => {
    expect(captionsNeed(tl({ transcripts: { a: words("ar") }, captions: style(true) }), "ar")).toBe("ok");
    expect(captionsNeed(tl({ transcripts: { a: words("ar") }, captions: style(false) }), "ar")).toBe("enable");
    expect(captionsNeed(tl({ transcripts: { a: words("en") }, captions: style(true) }), null)).toBe("ok");
  });
  it("switches between what was said and an existing translation", () => {
    const both = { transcripts: { a: words("en") }, translations: { a: words("ar") } };
    expect(captionsNeed(tl({ ...both, captions: style(true) }), "ar")).toBe("shown");
    expect(captionsNeed(tl({ ...both, captions: style(true, true) }), "en")).toBe("original");
    expect(captionsNeed(tl({ ...both, captions: style(true, true) }), "ar")).toBe("ok");
  });
});

describe("the pro tools in Ask Qassa", () => {
  it("names them with their values in both languages", () => {
    expect(stepName(en, { tool: "speedCurve", value: "slowMiddle" })).toBe("Speed curve: Slow middle");
    expect(stepName(en, { tool: "speedCurve", value: "off" })).toBe("Remove the speed curve");
    expect(stepName(en, { tool: "move3d", value: "flip" })).toBe("3D move: Card flip in");
    expect(stepName(en, { tool: "colourStep", value: "sky" })).toBe("Colour step on Sky");
    expect(stepName(en, { tool: "particles", value: "snow" })).toBe("Add Snow");
    expect(stepName(en, { tool: "pin", value: "face" })).toBe("Make the title follow the face");
    expect(stepName(en, { tool: "plugin", value: "Echo" })).toBe("Add the effect Echo");
    expect(stepName(en, { tool: "group" })).toBe("Group the clips at the playhead");
    expect(stepName(ar, { tool: "colourStep", value: "skin" })).toMatch(/^خطوة لون على/);
    expect(stepName(ar, { tool: "ungroup" })).toBe("فك المجموعة");
    expect(resultText(en, { ok: false, error: "needTitle" })).toBe("Add a title first");
    expect(resultText(ar, { ok: false, error: "noPlugin" })).toMatch(/مؤثر/);
  });
});
