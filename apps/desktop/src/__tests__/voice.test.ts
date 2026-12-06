import { describe, expect, it } from "vitest";
import { translate } from "../i18n";
import {
  READING_GOOD_SECONDS,
  READING_MIN_SECONDS,
  READING_SCRIPT,
  cleanNotes,
  fixable,
  isProfileVoice,
  myVoice,
  profileVoice,
  readingStage,
  readingVoices,
  notHeardKey,
  stepAfterFailedMake,
  voiceErrorKey,
  type VoiceProfile,
} from "../voiceMath";

const v = (id: string, own: boolean, created: number, canRead = true): VoiceProfile => ({
  id,
  name: id,
  own,
  language: "ar",
  created,
  canRead,
  canChange: true,
});

describe("your voice", () => {
  it("names a copied voice so read-aloud can tell it from a computer voice", () => {
    expect(profileVoice("v12")).toBe("profile:v12");
    expect(isProfileVoice("profile:v12")).toBe(true);
    expect(isProfileVoice("ar_JO-kareem-medium")).toBe(false);
    expect(isProfileVoice(null)).toBe(false);
    expect(isProfileVoice(undefined)).toBe(false);
  });

  it("offers your own voices first, newest first, and only those that can read", () => {
    const all = [v("old", true, 1), v("friend", false, 9), v("new", true, 5), v("broken", true, 7, false)];
    expect(readingVoices(all).map((p) => p.id)).toEqual(["new", "old", "friend"]);
    expect(myVoice(all)?.id).toBe("new");
    expect(myVoice([v("friend", false, 9)])).toBeNull();
    expect(myVoice([])).toBeNull();
  });

  it("gives a reading script in both languages, long enough for a minute", () => {
    for (const lang of ["ar", "en"] as const) {
      const words = READING_SCRIPT[lang].split(/\s+/).filter(Boolean).length;
      // An easy pace is about two words a second.
      expect(words).toBeGreaterThan(READING_GOOD_SECONDS * 1.5);
      expect(READING_SCRIPT[lang].split("\n").length).toBeGreaterThan(10);
    }
    expect(READING_SCRIPT.ar).toMatch(/[؀-ۿ]/);
  });

  it("tells how far along the reading is", () => {
    expect(readingStage(0)).toBe("short");
    expect(readingStage(READING_MIN_SECONDS - 0.1)).toBe("short");
    expect(readingStage(READING_MIN_SECONDS)).toBe("ok");
    expect(readingStage(READING_GOOD_SECONDS)).toBe("good");
    for (const s of ["short", "ok", "good"]) expect(translate("ar", `myVoiceReading_${s}` as never)).not.toBe(`myVoiceReading_${s}`);
  });

  it("keeps word notes tidy: blank rows dropped, spaces folded", () => {
    expect(
      cleanNotes([
        { written: "  Qassa ", say: "قصّة" },
        { written: "", say: "" },
        { written: "GIF", say: "" },
        { written: "شلونك", say: "  شـ   لونك " },
      ]),
    ).toEqual([
      { written: "Qassa", say: "قصّة" },
      { written: "شلونك", say: "شـ لونك" },
    ]);
  });

  it("puts each voice error in words, in both languages", () => {
    expect(voiceErrorKey("voice:noConsent")).toBe("voiceErr_noConsent");
    expect(voiceErrorKey(new Error("voice:readingShort"))).toBe("voiceErr_readingShort");
    expect(voiceErrorKey("voice:somethingNew")).toBe("voiceErr_other");
    expect(voiceErrorKey("disk full")).toBeNull();
    const codes = [
      "noName", "notRecording", "noConsent", "tooShort", "readingShort", "busy", "notTheScript", "noProfile", "noTone",
      "noClip", "noSound", "speed", "noWord", "notOnTimeline", "silent", "changed", "noText", "somethingNew",
    ];
    for (const c of codes) {
      const key = voiceErrorKey(`voice:${c}`)!;
      for (const lang of ["en", "ar"] as const) expect(translate(lang, key)).not.toBe(key);
    }
  });

  it("fixes one to three words next to each other in one file", () => {
    const words = [
      { asset: "a", index: 0 },
      { asset: "a", index: 1 },
      { asset: "a", index: 2 },
      { asset: "a", index: 3 },
      { asset: "b", index: 0 },
    ];
    expect(fixable(words, null)).toBeNull();
    expect(fixable(words, [1, 1])).toEqual({ asset: "a", index: 1, count: 1 });
    expect(fixable(words, [1, 3])).toEqual({ asset: "a", index: 1, count: 3 });
    expect(fixable(words, [0, 3])).toBeNull();
    expect(fixable(words, [3, 4])).toBeNull();
    // A gap (a word cut out) is not "next to each other".
    expect(fixable([{ asset: "a", index: 0 }, { asset: "a", index: 2 }], [0, 1])).toBeNull();
  });

  it("names the new undo steps and the AI label line", () => {
    for (const lang of ["en", "ar"] as const) {
      for (const k of ["op:Fix a word", "op:Change voice", "ready_aiLabel_aiVoice"]) expect(translate(lang, k as never)).not.toBe(k);
    }
  });
});

describe("consent and making a voice (audit fixes)", () => {
  it("words a reading by someone else and a phone in plain words", () => {
    expect(voiceErrorKey("voice:notSameVoice")).toBe("voiceErr_notSameVoice");
    expect(voiceErrorKey("voice:notHere")).toBe("voiceErr_notHere");
    expect(voiceErrorKey("voice:changed")).toBe("voiceErr_changed");
    for (const l of ["en", "ar"] as const) {
      expect(translate(l, "voiceErr_notSameVoice")).not.toMatch(/embedding|cosine|tone/i);
      expect(translate(l, "consentMissing", { words: "Sara" })).toContain("Sara");
    }
  });
  it("after a failed make goes back to the reading while the consent holds", () => {
    expect(stepAfterFailedMake("voice:notSameVoice")).toBe("reading");
    expect(stepAfterFailedMake("voice:notTheScript")).toBe("reading");
    expect(stepAfterFailedMake("voice:noConsent")).toBe("name");
  });
  it("says whether the code or the words were missed", () => {
    expect(notHeardKey({ codeHeard: false })).toBe("myVoiceNotHeardCode");
    expect(notHeardKey({ codeHeard: true })).toBe("myVoiceNotHeardWords");
  });
});
