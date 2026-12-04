import { describe, expect, it } from "vitest";
import { resultText, stepName, SUGGESTIONS } from "../chatMath";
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
  });

  it("offers suggestions in both languages", () => {
    expect(SUGGESTIONS.en).toHaveLength(4);
    expect(SUGGESTIONS.ar).toHaveLength(4);
  });
});
