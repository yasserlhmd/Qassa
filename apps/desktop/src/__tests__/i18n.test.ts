import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { ago, errorWords, translate, undoText } from "../i18n";
import { formatClock, ticks } from "../types";

describe("interface text", () => {
  it("names undo steps in plain words, in both languages", () => {
    expect(undoText("en", "undo", "Split clip")).toBe("Undo cut");
    expect(undoText("en", "redo", "Ripple delete")).toBe("Redo delete");
    expect(undoText("ar", "undo", "Split clip")).toBe("تراجع القص");
    expect(undoText("en", "undo", null)).toBe("Undo");
    expect(undoText("en", "undo", "Something new")).toBe("Undo");
    expect(undoText("en", "undo", "Change volume")).toBe("Undo volume");
    expect(undoText("ar", "redo", "Change volume")).toBe("إعادة تغيير الصوت");
  });

  it("fills in values", () => {
    expect(translate("en", "missingMany", { n: 3 })).toBe("Can't find 3 media files. Were they moved or deleted?");
  });

  it("words the errors commands send as codes, in both languages", () => {
    expect(errorWords("en", "brand:keepOne")).toBe("Keep at least one brand.");
    expect(errorWords("ar", "brand:keepOne")).toBe("أبقِ علامة تجارية واحدة على الأقل.");
    expect(errorWords("en", "series:tooMany|20")).toBe("Qassa keeps up to 20 series. Delete one first.");
    expect(errorWords("en", "series:missing|/v/intro.mp4")).toContain("/v/intro.mp4");
    expect(errorWords("ar", "look:plain")).not.toContain("look:");
    // Android said no to the microphone: a clear way out, in both languages.
    expect(errorWords("en", "phone:micRefused")).toContain("microphone");
    expect(errorWords("ar", "phone:micRefused")).toContain("الميكروفون");
    // Anything else comes through as it was.
    expect(errorWords("en", "brand:noSuchCode")).toBe("brand:noSuchCode");
    expect(errorWords("en", new Error("disk full"))).toBe("Error: disk full");
  });

  it("says how long ago a video was edited", () => {
    const now = 1_000_000_000_000;
    expect(ago("en", now - 20_000, now)).toBe("just now");
    expect(ago("en", now - 5 * 60_000, now)).toBe("5 min ago");
    expect(ago("en", now - 3 * 3_600_000, now)).toBe("3 h ago");
    expect(ago("ar", now - 2 * 86_400_000, now)).toBe("قبل 2 يوم");
  });

  it("shows time the way people read it", () => {
    expect(formatClock(ticks(7.9))).toBe("0:07");
    expect(formatClock(ticks(62))).toBe("1:02");
    expect(formatClock(ticks(3723))).toBe("1:02:03");
  });

  it("has words in both languages for every free-stock message the app can send", () => {
    const rust = readFileSync(resolve(import.meta.dirname, "../../src-tauri/src/stock.rs"), "utf8");
    const codes = [...new Set([...rust.matchAll(/code\("(\w+)"\)/g)].map((m) => `stock:${m[1]}`))];
    expect(codes.length).toBeGreaterThan(8);
    for (const c of ["stock:address", "stock:site", "stock:gone", "stock:save"]) expect(codes).toContain(c);
    for (const c of codes) {
      for (const lang of ["en", "ar"] as const) {
        const words = translate(lang, c as never);
        expect(words, `${lang} ${c}`).not.toBe(c);
        expect(words.trim().length, `${lang} ${c}`).toBeGreaterThan(5);
      }
      expect(errorWords("ar", c)).toBe(translate("ar", c as never));
      // Arabic of its own, not the English stand-in.
      expect(translate("ar", c as never), c).not.toBe(translate("en", c as never));
    }
  });
});
