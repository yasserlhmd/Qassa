import { describe, expect, it } from "vitest";
import { MAX_EPISODE, blankSeries, cardLabel, episodeNumber, episodeTitle, partFile, titleAfter } from "../seriesMath";

describe("series", () => {
  it("names episodes in the series' language", () => {
    expect(episodeTitle(3, "en")).toBe("Episode 3");
    expect(episodeTitle(12, "ar")).toBe("الحلقة ١٢");
  });

  it("keeps episode numbers whole and in range", () => {
    expect(episodeNumber("4")).toBe(4);
    expect(episodeNumber(2.6)).toBe(3);
    expect(episodeNumber(0)).toBe(1);
    expect(episodeNumber("abc")).toBe(1);
    expect(episodeNumber(1e9)).toBe(MAX_EPISODE);
  });

  it("the ready-made title follows the number; typed words stay", () => {
    expect(titleAfter("Episode 3", 3, 4, "en")).toBe("Episode 4");
    expect(titleAfter("", 3, 4, "ar")).toBe("الحلقة ٤");
    expect(titleAfter("The big finale", 3, 4, "en")).toBe("The big finale");
  });

  it("names library cards without their kind", () => {
    expect(cardLabel("Intro: logo reveal")).toBe("Logo reveal");
    expect(cardLabel("مقدمة: الاسم والحساب")).toBe("الاسم والحساب");
    expect(cardLabel("Plain")).toBe("Plain");
  });

  it("starts a new series simple", () => {
    const s = blankSeries("ar");
    expect(s.lang).toBe("ar");
    expect(s.next).toBe(1);
    expect(s.intro).toBeNull();
    expect(partFile({ kind: "file", path: "C:\\clips\\intro.mp4" })).toBe("intro.mp4");
    expect(partFile({ kind: "card", item: "intro-logo-reveal" })).toBeNull();
  });
});
