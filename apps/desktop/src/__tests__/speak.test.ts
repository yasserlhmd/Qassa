import { describe, expect, it } from "vitest";
import { looksArabic } from "../speakMath";
import { stepName } from "../chatMath";
import { translate, type Key } from "../i18n";

describe("reading text aloud", () => {
  it("picks the voice's language from the text", () => {
    expect(looksArabic("أهلاً بكم في قصّة")).toBe(true);
    expect(looksArabic("Welcome to Qassa")).toBe(false);
    expect(looksArabic("Qassa قصّة يا جماعة")).toBe(true);
    expect(looksArabic("  ")).toBe(false);
  });
  it("the chat shows the words it will read", () => {
    const t = (k: Key, v?: Record<string, string | number>) => translate("en", k, v);
    expect(stepName(t, { tool: "speak", value: "Hi" })).toBe("Read aloud: “Hi”");
  });
});
