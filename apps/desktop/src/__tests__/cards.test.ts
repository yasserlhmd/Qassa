import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { CARD_LOOKS, iconFor, lookFor, photoWords, sceneCards, withPictures } from "../cardMath";
import { iconDef } from "../iconMath";
import type { AdScript } from "../adsMath";

const script = (lines: [string, string][]): AdScript => ({ seconds: 30, words: 0, beats: lines.map(([kind, spoken]) => ({ kind, spoken, onScreen: "" })) }) as AdScript;

describe("the look of a video made from words", () => {
  it("gives each part an icon that shows what it says, not the same one twice", () => {
    const cards = sceneCards(
      script([["hook", "Here are 3 tips for better sleep."], ["fix", "First: Go to bed and wake up at the same time every day."], ["fix", "Second: Put your phone away before bed."], ["fix", "Third: Keep your room cool, dark and quiet."], ["cta", "Follow for more."]]),
      "3 tips for better sleep",
    );
    expect(cards.map((c) => c.icon)).toEqual(["moon-stars", "bed", "device-mobile", "home", "user-plus"]);
  });

  it("reads Arabic too", () => {
    const cards = sceneCards(script([["hook", "إليك 3 نصائح لنوم أفضل."], ["fix", "أولًا: أبعد الجوال قبل النوم."], ["cta", "احفظ الفيديو لوقت الحاجة."]]), "3 نصائح لنوم أفضل");
    expect(cards.map((c) => c.icon)).toEqual(["moon-stars", "device-mobile", "bookmark"]);
  });

  it("always has an icon, and only ones that are built in", () => {
    const cards = sceneCards(script([["hook", "Zxcv"], ["fix", "Qwer"], ["cta", "Asdf"]]), "zxcv");
    for (const c of cards) expect(iconDef(c.icon!), c.icon).toBeDefined();
    expect(iconFor("nothing here")).toBeNull();
  });

  it("searches photos in English, for the line first and then the subject", () => {
    const [hook, line] = sceneCards(script([["hook", "إليك 3 نصائح لنوم أفضل."], ["fix", "أولًا: أبعد الجوال قبل النوم."]]), "3 نصائح لنوم أفضل");
    expect(photoWords(line, "3 نصائح لنوم أفضل")).toEqual(["phone", "sleep"]);
    expect(photoWords(hook, "3 tips for better sleep")).toEqual(["sleep"]);
  });

  it("uses own photos in turn, and a found photo for its own part", () => {
    const cards = sceneCards(script([["hook", "a"], ["fix", "b"], ["cta", "c"]]), "x");
    expect(withPictures(cards, ["/1.jpg", "/2.jpg"], {}).map((c) => c.picture?.path)).toEqual(["/1.jpg", "/2.jpg", "/1.jpg"]);
    expect(withPictures(cards, [], { 1: { path: "/f.jpg" } }).map((c) => c.picture?.path)).toEqual([undefined, "/f.jpg", undefined]);
  });

  it("shows the colours the video is painted in", () => {
    const rust = readFileSync(new URL("../../../../crates/qassa-draft/src/paint.rs", import.meta.url), "utf8");
    const looks = rust.slice(rust.indexOf("pub const LOOKS"), rust.indexOf("/// The icon colour"));
    const hex = [...looks.matchAll(/\[(\d+), (\d+), (\d+)\]/g)].map((m) => `#${m.slice(1).map((n) => Number(n).toString(16).padStart(2, "0")).join("")}`);
    expect(CARD_LOOKS.flatMap((l) => [l.base, l.one, l.two])).toEqual(hex);
    const accents = [...rust.slice(rust.indexOf("pub const ACCENTS"), rust.indexOf("/// Where the two")).matchAll(/"(#\w+)"/g)].map((m) => m[1]);
    expect(CARD_LOOKS.map((l) => l.accent)).toEqual(accents);
    expect(lookFor("sleep")).toBe(lookFor(" Sleep "));
  });
});
