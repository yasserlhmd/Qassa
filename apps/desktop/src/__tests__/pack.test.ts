import { describe, expect, it } from "vitest";
import { defaultPostTime, fromLocalInput, mainPlatform, parseTags, toLocalInput, zoneAt } from "../packMath";

describe("post pack", () => {
  it("suggests the next 6 pm at least an hour away", () => {
    expect(toLocalInput(defaultPostTime(new Date(2026, 11, 5, 9, 30)))).toBe("2026-12-05T18:00");
    expect(toLocalInput(defaultPostTime(new Date(2026, 11, 5, 17, 30)))).toBe("2026-12-06T18:00");
    expect(toLocalInput(defaultPostTime(new Date(2026, 11, 31, 20, 0)))).toBe("2027-01-01T18:00");
  });

  it("reads the time box back, and nothing that is not a time", () => {
    const d = fromLocalInput("2026-12-06T18:05");
    expect(d && toLocalInput(d)).toBe("2026-12-06T18:05");
    expect(fromLocalInput("")).toBeNull();
    expect(fromLocalInput("tomorrow")).toBeNull();
  });

  it("names the time zone and its offset at that moment", () => {
    const at = new Date(2026, 11, 6, 18, 0);
    expect(zoneAt(at, "Asia/Riyadh")).toEqual({ tzid: "Asia/Riyadh", offsetMinutes: -at.getTimezoneOffset() });
    expect(typeof zoneAt(at).offsetMinutes).toBe("number");
  });

  it("reads hashtags typed in one line, each once", () => {
    expect(parseTags("#Tips, video  #tips #تصوير، #")).toEqual(["Tips", "video", "تصوير"]);
    expect(parseTags("   ")).toEqual([]);
  });

  it("shows first the caption for the app the video was exported for", () => {
    expect(mainPlatform("reels")).toBe("reels");
    expect(mainPlatform("shorts")).toBe("shorts");
    expect(mainPlatform("youtube")).toBe("youTube");
    expect(mainPlatform("tiktok")).toBe("tikTok");
    expect(mainPlatform("any")).toBe("tikTok");
  });
});
