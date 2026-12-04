import { describe, expect, it } from "vitest";
import { languageName, TRANSLATE_LANGS } from "../langNames";
import { stepName } from "../chatMath";
import { translate, type Key } from "../i18n";

describe("translation languages", () => {
  it("are named in the app's language", () => {
    expect(languageName("ar", "en")).toBe("Arabic");
    expect(languageName("en", "ar")).toMatch(/الإنجليزية/);
    expect(TRANSLATE_LANGS).toContain("ar");
    expect(TRANSLATE_LANGS).toContain("en");
  });
  it("the chat names the language it translates into", () => {
    const t = (k: Key, v?: Record<string, string | number>) => translate("en", k, v);
    expect(stepName(t, { tool: "translate", value: "fr" })).toBe("Translate the captions into French");
  });
});
