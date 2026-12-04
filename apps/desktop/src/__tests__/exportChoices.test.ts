import { describe, expect, it } from "vitest";
import { presetFor, shapeOf } from "../components/ExportChoices";

describe("export choices", () => {
  it("knows the project's shape", () => {
    expect(shapeOf(1080, 1920)).toBe("9:16");
    expect(shapeOf(1920, 1080)).toBe("16:9");
    expect(shapeOf(1080, 1080)).toBe("1:1");
  });
  it("a place to post asks for its own shape only when it differs", () => {
    expect(presetFor("tiktok", "9:16")).toEqual({ size: 1080, shapes: [] });
    expect(presetFor("youtube", "9:16")).toEqual({ size: 1080, shapes: ["16:9"] });
    expect(presetFor("reels", "16:9")).toEqual({ size: 1080, shapes: ["9:16"] });
    expect(presetFor("any", "1:1")).toEqual({ size: 1080, shapes: [] });
  });
});
