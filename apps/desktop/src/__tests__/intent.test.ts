import { describe, expect, it } from "vitest";
import { plain, readIntent, shapeFrom, shapeOf } from "../intent";

const none = { footage: false };
const open = { footage: true };

describe("what a first message asks for", () => {
  it.each([
    ["Make a video about 3 tips for better sleep", "3 tips for better sleep"],
    ["سوي فيديو عن 3 نصائح لنوم أفضل", "3 نصائح لنوم أفضل"],
    ["5 tips for better sleep", "5 tips for better sleep"],
  ])("%s is an idea", (text, topic) => {
    expect(readIntent(text, none)).toEqual({ kind: "idea", topic });
  });

  it.each([
    ["Make an ad for my product", "ad"],
    ["اعمل إعلان لمنتجي", "ad"],
    ["Turn my photos into a video without filming", "noFilming"],
    ["حوّل صوري إلى فيديو بدون تصوير", "noFilming"],
    ["film myself with a teleprompter", "prompter"],
    ["new episode", "episode"],
    ["فيديو جديد", "blank"],
  ])("%s opens the maker", (text, maker) => {
    expect(readIntent(text, none)).toEqual({ kind: "maker", maker });
  });

  it("an edit without clips waits for clips", () => {
    expect(readIntent("cut the pauses and add captions", none).kind).toBe("edit");
    expect(readIntent("جهزه للنشر: احذف السكتات وأضف ترجمة", none).kind).toBe("edit");
  });

  it("opens a video by its name, or the last one", () => {
    const videos = [{ path: "/a", name: "Trip" }, { path: "/b", name: "رحلة" }];
    expect(readIntent("open trip", { footage: false, videos })).toEqual({ kind: "open", path: "/a" });
    expect(readIntent("افتح رحلة", { footage: false, videos })).toEqual({ kind: "open", path: "/b" });
    expect(readIntent("continue my last video", { footage: false, videos })).toEqual({ kind: "open", path: "/a" });
  });
});

describe("what a message inside a video asks for", () => {
  it("is an edit, even when it says make a video vertical", () => {
    expect(readIntent("make the video vertical for reels", open).kind).toBe("edit");
    expect(readIntent("Add a title about coffee", open).kind).toBe("edit");
  });
  it("starts another video only when a new one is asked for", () => {
    expect(readIntent("make a new video about coffee", open)).toEqual({ kind: "idea", topic: "coffee" });
  });
  it("reads short orders and answers", () => {
    expect(readIntent("Undo!", open)).toEqual({ kind: "do", what: "undo" });
    expect(readIntent("تراجع", open)).toEqual({ kind: "do", what: "undo" });
    expect(readIntent("yes", open)).toEqual({ kind: "do", what: "yes" });
    expect(readIntent("نعم", open)).toEqual({ kind: "do", what: "yes" });
    expect(readIntent("شكراً", open)).toEqual({ kind: "say", what: "thanks" });
  });
  it("a complaint is looked into", () => {
    expect(readIntent("why is the sound so quiet?", open).kind).toBe("debug");
    expect(readIntent("ليش الصوت منخفض؟", open).kind).toBe("debug");
  });
});

it("one spelling for Arabic letters, no end marks", () => expect(plain("  أهلاً!  ")).toBe("اهلا"));

it("the shape comes from the words, else the clip", () => {
  expect(shapeFrom("a reel about cats")).toBe("vertical");
  expect(shapeFrom("فيديو يوتيوب")).toBe("landscape");
  expect(shapeFrom("a video about cats")).toBeNull();
  expect([shapeOf(1920, 1080), shapeOf(1080, 1920), shapeOf(1000, 1000)]).toEqual(["landscape", "vertical", "square"]);
});
