import { describe, expect, it } from "vitest";
import type { FontInfo } from "../api";
import { fontValue, fontsToShow, isPicked, projectIsArabic } from "../fontMath";
import type { Timeline } from "../types";

const font = (id: string, family: string, arabic: boolean, builtIn = false): FontInfo => ({
  id,
  family,
  name: { en: family, ar: family },
  style: "sans",
  arabic,
  builtIn,
  downloaded: builtIn,
});
const cairo = font("cairo", "Cairo", true, true);
const amiri = font("amiri", "Amiri", true);
const inter = font("inter", "Inter", false);

describe("font picker", () => {
  it("lists Arabic fonts first and hides English-only ones in an Arabic project", () => {
    expect(fontsToShow([inter, cairo, amiri], false).map((f) => f.id)).toEqual(["cairo", "amiri", "inter"]);
    expect(fontsToShow([inter, cairo, amiri], true).map((f) => f.id)).toEqual(["cairo", "amiri"]);
  });
  it("treats no font as the built-in one", () => {
    expect(isPicked(cairo, undefined)).toBe(true);
    expect(isPicked(amiri, undefined)).toBe(false);
    expect(isPicked(amiri, "amiri")).toBe(true);
    expect(fontValue(cairo)).toBeUndefined();
    expect(fontValue(amiri)).toBe("Amiri");
  });
  it("knows an Arabic project from its captions or its titles", () => {
    const base = { captions: {} } as unknown as Timeline;
    expect(projectIsArabic({ ...base, transcripts: { a: { language: "ar", words: [] } } } as unknown as Timeline)).toBe(true);
    expect(projectIsArabic({ ...base, transcripts: { a: { language: "en", words: [] } }, titles: [{ text: "مرحبا" }] } as unknown as Timeline)).toBe(false);
    expect(projectIsArabic({ ...base, titles: [{ text: "مرحبا بكم" }] } as unknown as Timeline)).toBe(true);
    expect(projectIsArabic(base)).toBe(false);
  });
});
