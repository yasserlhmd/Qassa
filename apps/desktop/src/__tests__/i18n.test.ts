import { describe, expect, it } from "vitest";
import { ago, translate, undoText } from "../i18n";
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
});
