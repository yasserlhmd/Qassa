import { describe, expect, it } from "vitest";
import { draftName, ideaBrief, ideaErrorCode, isList, pointLines, startVoice, textCards, voicesFor, wayFor } from "../ideaMath";
import type { TtsVoice } from "../api";

const voice = (id: string, language: string, missing: number): TtsVoice => ({ id, name: id, language, female: false, bytes: 1, licence: "", free: true, missing });

describe("make a video from an idea", () => {
  it("starts the brief in the app's language", () => {
    expect(ideaBrief("en").dialect).toBe("english");
    expect(ideaBrief("ar").dialect).toBe("gulf");
    expect(ideaBrief("ar").placements).toEqual(["tikTok", "reels"]);
  });

  it("films unless the person chose no filming", () => {
    expect(wayFor("face")).toBe("film");
    expect(wayFor("voiceOnly")).toBe("film");
    expect(wayFor("textOnly")).toBe("text");
  });

  it("turns the script into cards and drops empty parts", () => {
    const cards = textCards({
      seconds: 15,
      words: 4,
      beats: [
        { kind: "hook", spoken: " Three tips ", onScreen: "3 tips" },
        { kind: "fix", spoken: "  ", onScreen: "" },
        { kind: "cta", spoken: "", onScreen: "تابعني" },
      ],
    });
    expect(cards).toEqual([
      { kind: "hook", spoken: "Three tips", onScreen: "3 tips" },
      { kind: "cta", spoken: "", onScreen: "تابعني" },
    ]);
  });

  it("offers voices in the script's language, ready ones first", () => {
    const all = [voice("ar-a", "ar", 100), voice("en-a", "en", 0), voice("ar-b", "ar", 0)];
    expect(voicesFor(all, "ar").map((v) => v.id)).toEqual(["ar-b", "ar-a"]);
    expect(voicesFor(all, "en").map((v) => v.id)).toEqual(["en-a"]);
    // A phone has no Piper: "My own voice" from the start, not a voice that would fail.
    expect(startVoice(voicesFor(all, "ar"), true, "")).toBe("ar-b");
    expect(startVoice([], true, "")).toBeNull();
    expect(startVoice(voicesFor(all, "ar"), false, "")).toBe("");
  });

  it("names the project after the idea, kept short", () => {
    expect(draftName("  how to   film ", "Idea video")).toBe("how to film");
    expect(draftName("", "فيديو فكرة")).toBe("فيديو فكرة");
    const long = "كيف أصور فيديو جميل بالجوال في البيت بدون أي أدوات غالية";
    expect(Array.from(draftName(long, "x")).length).toBe(40);
    expect(draftName(long, "x").endsWith("…")).toBe(true);
  });

  it("reads the idea errors", () => {
    expect(ideaErrorCode("idea:noCards")).toBe("noCards");
    expect(ideaErrorCode(new Error("other"))).toBeNull();
  });
});

describe("points typed in the chat", () => {
  it("one line of several points becomes lines", () => {
    expect(pointLines("Sleep early, no phone, and a dark room")).toBe("Sleep early\nno phone\na dark room");
    expect(pointLines("1. Sleep early 2. No phone")).toBe("Sleep early\nNo phone");
    expect(pointLines("النوم مبكراً، بدون جوال")).toBe("النوم مبكراً\nبدون جوال");
    expect(pointLines("One point only")).toBe("One point only");
    expect(pointLines("a, b\nc")).toBe("a, b\nc");
  });
  it("a subject with a number or 'tips' is a list", () => {
    expect([isList("3 tips for sleep"), isList("نصائح للنوم"), isList("my trip to Oman")]).toEqual([true, true, false]);
  });
});
