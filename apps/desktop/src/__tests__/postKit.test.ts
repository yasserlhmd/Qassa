import { describe, expect, it } from "vitest";
import { chaptersWork, joinKit } from "../postKitMath";
import { stepName } from "../chatMath";
import { translate, type Key } from "../i18n";

describe("the post kit", () => {
  it("joins what goes under the video, skipping empty parts", () => {
    expect(joinKit({ description: " Bread at home. ", chapters: "0:00 Start\n0:30 Mix\n1:10 Bake", hashtags: "#bread" })).toBe(
      "Bread at home.\n\n0:00 Start\n0:30 Mix\n1:10 Bake\n\n#bread",
    );
    expect(joinKit({ description: "Hi", chapters: "  ", hashtags: "" })).toBe("Hi");
  });
  it("knows when YouTube will make chapters", () => {
    expect(chaptersWork("0:00 Start\n0:30 Mix\n1:10 Bake")).toBe(true);
    expect(chaptersWork("0:00 البداية\n1:02:03 العجن\n1:05:00 الخبز")).toBe(true);
    expect(chaptersWork("0:05 Start\n0:30 Mix\n1:10 Bake")).toBe(false);
    expect(chaptersWork("0:00 Start\n0:30 Mix")).toBe(false);
    expect(chaptersWork("0:00 Start\nMix\n1:10 Bake")).toBe(false);
  });
  it("the chat names the step", () => {
    const t = (k: Key, v?: Record<string, string | number>) => translate("en", k, v);
    expect(stepName(t, { tool: "postKit", value: "" })).toBe("Write the title, description, chapters and hashtags");
    expect(stepName(t, { tool: "cover", value: "" })).toBe("Make a cover picture");
  });
});
