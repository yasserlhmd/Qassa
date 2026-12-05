import { describe, expect, it } from "vitest";
import { partsOn, styleFileName, styleName, type StyleRecipe } from "./styleMath";

const recipe: StyleRecipe = { id: "fast-hype", name: { en: "Fast / hype", ar: "سريع وحماسي" } };

describe("style panel helpers", () => {
  it("keeps only parts that are on and not switched off", () => {
    const lines = [
      { id: "pace", text: "", on: true },
      { id: "zoom", text: "", on: true },
      { id: "music", text: "", on: false },
    ];
    expect(partsOn(lines, new Set(["zoom"]))).toEqual(["pace"]);
    expect(partsOn(lines, new Set())).toEqual(["pace", "zoom"]);
  });
  it("makes safe file names in both languages", () => {
    expect(styleFileName(recipe, "en")).toBe("Fast hype.qassastyle");
    expect(styleFileName(recipe, "ar")).toBe("سريع وحماسي.qassastyle");
    expect(styleFileName({ id: "x", name: { en: "", ar: "" } }, "en")).toBe("style.qassastyle");
  });
  it("falls back to English then the id for the name", () => {
    expect(styleName({ id: "x", name: { en: "Calm", ar: "" } }, "ar")).toBe("Calm");
    expect(styleName({ id: "x", name: { en: "", ar: "" } }, "en")).toBe("x");
  });
});
