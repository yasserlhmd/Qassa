import { beforeEach, describe, expect, it, vi } from "vitest";
import { clipFixCommands, clipsOf, fixesCurrent, creditText, creditsNeeded, licenceItem, readyCheckOff, setReadyCheckOff, shareAlikeItem, sortItems, stockUsed, uncheckedVideos } from "../checkMath";
import { translate, undoText } from "../i18n";
import type { LibraryItem, PostItem, Timeline } from "../types";
import { TICKS_PER_SECOND } from "../types";

const S = TICKS_PER_SECOND;

function timeline(): Timeline {
  return {
    formatVersion: 1,
    settings: { width: 1080, height: 1920, fps: { num: 30, den: 1 }, sampleRate: 48000 },
    assets: {
      v1: { id: "v1", kind: "video", path: "/m/a.mp4", duration: 4 * S, width: 1080, height: 1920, hasAudio: true },
      v2: { id: "v2", kind: "video", path: "/m/b.mp4", duration: 2 * S, width: 1920, height: 1080, hasAudio: true },
      m1: { id: "m1", kind: "audio", path: "/music/qassa-lib-rain.ogg", duration: 9 * S, width: 0, height: 0, hasAudio: true },
      p1: { id: "p1", kind: "image", path: "/m/c.png", duration: 0, width: 10, height: 10, hasAudio: false },
    },
    tracks: [
      {
        id: "t1", kind: "video", name: "", muted: false, hidden: false, locked: false, clips: [
          { id: "c1", asset: "v1", start: 0, sourceIn: 0, duration: 2 * S, volume: 1 },
          { id: "c2", asset: "v1", start: 2 * S, sourceIn: 2 * S, duration: 2 * S, volume: 1, picture: { rotate: 90, flipX: false, flipY: false, crop: [0, 0, 0, 0] } },
          { id: "c3", asset: "v2", start: 4 * S, sourceIn: 0, duration: 2 * S, volume: 1 },
          { id: "c4", asset: "p1", start: 6 * S, sourceIn: 0, duration: 2 * S, volume: 1 },
        ],
      },
    ],
    overlays: [{ id: "o1", item: "shape-arrow", file: "shapes/arrow.svg", x: 0.5, y: 0.5, size: 0.3, start: 0, duration: S }],
  } as unknown as Timeline;
}

const item = (id: string, licence: string, extra: Partial<LibraryItem> = {}): LibraryItem => ({
  id, kind: "shape", name: { en: id, ar: id }, tags: { en: [], ar: [] }, file: `shapes/${id}.svg`, licence, author: "Someone", attribution: null, ...extra,
} as LibraryItem);

describe("clip check helpers", () => {
  it("finds video files that were not checked yet", () => {
    const tl = timeline();
    expect(uncheckedVideos(tl, new Set())).toEqual(["v1", "v2"]);
    expect(uncheckedVideos(tl, new Set(["v1"]))).toEqual(["v2"]);
    expect(clipsOf(tl, "v1")).toEqual(["c1", "c2"]);
  });

  it("turns a fix into the edit it runs", () => {
    const tl = timeline();
    expect(clipFixCommands({ kind: "steady" }, ["c1"], tl)).toEqual([{ command: "setSteady", clips: ["c1"], steady: true }]);
    expect(clipFixCommands({ kind: "louder", volume: 1.6 }, ["c1"], tl)).toEqual([{ command: "setVolume", clips: ["c1"], volume: 1.6 }]);
    // Turning adds to a turn the clip already has.
    expect(clipFixCommands({ kind: "turn", rotate: 270 }, ["c2"], tl)[0]).toMatchObject({ command: "setPicture", picture: { rotate: 0 } });
    expect(clipFixCommands({ kind: "turn", rotate: 90 }, ["c1"], tl)[0]).toMatchObject({ picture: { rotate: 90, crop: [0, 0, 0, 0] } });
    // Two clips of one file: each keeps its own crop and turn (no copying the first's picture).
    const both = clipFixCommands({ kind: "turn", rotate: 90 }, ["c1", "c2"], tl);
    expect(both).toHaveLength(2);
    expect(both[0]).toMatchObject({ clips: ["c1"], picture: { rotate: 90 } });
    expect(both[1]).toMatchObject({ clips: ["c2"], picture: { rotate: 180 } });
    // Brighten and Vertical ask the engine first: the caller runs them.
    expect(clipFixCommands({ kind: "brighten" }, ["c1"], tl)).toEqual([]);
    expect(clipFixCommands({ kind: "steady" }, [], tl)).toEqual([]);
  });
});

describe("ready-to-post helpers", () => {
  beforeEach(() => {
    const store = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => void store.set(k, v),
      removeItem: (k: string) => void store.delete(k),
    });
  });

  it("asks for credits only for library items whose licence wants one", () => {
    const tl = timeline();
    const lib = [
      item("shape-arrow", "CC-BY-4.0"),
      item("shape-star", "CC-BY-4.0"),
      item("rain", "CC-BY-4.0", { kind: "sound", file: "sounds/rain.ogg", attribution: "Rain by Ana (CC BY 4.0)" }),
      item("free", "CC0-1.0"),
    ];
    expect(creditsNeeded(tl, lib).map((i) => i.id)).toEqual(["shape-arrow", "rain"]);
    expect(creditText(creditsNeeded(tl, lib), "en")).toBe("shape-arrow by Someone (CC BY 4.0)\nRain by Ana (CC BY 4.0)");
    const li = licenceItem(tl, lib);
    expect(li).toMatchObject({ code: "licences", ok: false, reason: "credit", count: 2 });
    expect(licenceItem(tl, [item("shape-arrow", "CC0-1.0")]).ok).toBe(true);
    // Made for Qassa: nothing to credit.
    expect(creditsNeeded(tl, [item("shape-arrow", "CC-BY-4.0", { author: "Qassa contributors" })])).toEqual([]);
  });

  it("lists credits for pictures found online and warns about share-alike ones", () => {
    const tl = timeline();
    const c = (licence: string, n: number) => ({ sourceUrl: `https://commons.wikimedia.org/wiki/File:${n}.jpg`, author: `Maker ${n}`, licence, site: "Wikimedia Commons", title: `Pic ${n}` });
    // p1 is on the timeline, v9 is not (taken off since): only what is used counts.
    tl.credits = { p1: c("CC BY-SA 4.0", 1), v9: c("CC BY 4.0", 2) };
    expect(stockUsed(tl).map((x) => x.author)).toEqual(["Maker 1"]);
    const li = licenceItem(tl, []);
    expect(li).toMatchObject({ ok: false, count: 1, sample: "Maker 1, CC BY-SA 4.0" });
    expect(creditText([], "en", stockUsed(tl))).toBe("“Pic 1” by Maker 1 (CC BY-SA 4.0), https://commons.wikimedia.org/wiki/File:1.jpg");
    expect(shareAlikeItem(tl)).toMatchObject({ code: "shareAlike", ok: false, count: 1 });
    // CC0 and the Pexels licence ask for nothing.
    tl.credits = { p1: c("CC0", 3) };
    expect(licenceItem(tl, []).ok).toBe(true);
    expect(shareAlikeItem(tl)).toBeNull();
    tl.credits = { p1: { ...c("Pexels License", 4), site: "Pexels" } };
    expect(licenceItem(tl, []).ok).toBe(true);
  });

  it("names no maker rather than \"Unknown\", and links the licence", () => {
    const tl = timeline();
    tl.credits = { p1: { sourceUrl: "https://commons.wikimedia.org/wiki/File:A.jpg", author: "", licence: "CC BY 4.0", site: "Wikimedia Commons", licenceUrl: "https://creativecommons.org/licenses/by/4.0/" } };
    const line = creditText([], "en", stockUsed(tl));
    expect(line).toBe("(CC BY 4.0 https://creativecommons.org/licenses/by/4.0/), https://commons.wikimedia.org/wiki/File:A.jpg");
    expect(line).not.toMatch(/by\s*\(|Unknown/);
    expect(creditText([], "ar", stockUsed(tl))).toBe("(CC BY 4.0 https://creativecommons.org/licenses/by/4.0/)، https://commons.wikimedia.org/wiki/File:A.jpg");
    expect(licenceItem(tl, []).sample).toBe("CC BY 4.0");
    tl.credits.p1 = { ...tl.credits.p1, author: "Ana", title: "Window" };
    expect(creditText([], "en", stockUsed(tl))).toBe("“Window” by Ana (CC BY 4.0 https://creativecommons.org/licenses/by/4.0/), https://commons.wikimedia.org/wiki/File:A.jpg");
    expect(creditText([], "ar", stockUsed(tl))).toBe("“Window” — Ana (CC BY 4.0 https://creativecommons.org/licenses/by/4.0/)، https://commons.wikimedia.org/wiki/File:A.jpg");
  });

  it("remembers \"don't show again\" per video", () => {
    expect(readyCheckOff("/v/a.qassa")).toBe(false);
    setReadyCheckOff("/v/a.qassa", true);
    expect(readyCheckOff("/v/a.qassa")).toBe(true);
    expect(readyCheckOff("/v/b.qassa")).toBe(false);
    expect(readyCheckOff(null)).toBe(false);
    setReadyCheckOff("/v/a.qassa", false);
    expect(readyCheckOff("/v/a.qassa")).toBe(false);
  });

  it("offers fixes only while the project is at the checked version", () => {
    expect(fixesCurrent(7, 7)).toBe(true);
    expect(fixesCurrent(7, 8)).toBe(false);
    expect(fixesCurrent(-1, 0)).toBe(false);
  });

  it("lists warnings first", () => {
    const mk = (code: PostItem["code"], ok: boolean): PostItem => ({ code, ok, reason: "", count: 0, value: null, sample: null, at: null, fix: null });
    expect(sortItems([mk("safeArea", true), mk("punctuation", false), mk("loudness", true), mk("faces", false)]).map((i) => i.code)).toEqual([
      "punctuation", "faces", "safeArea", "loudness",
    ]);
  });

  it("names the fixes' undo steps and every check line, in both languages", () => {
    expect(undoText("en", "undo", "Fix punctuation")).toBe("Undo punctuation");
    expect(undoText("ar", "undo", "Move inside safe area")).toBe("تراجع النقل إلى المنطقة الآمنة");
    const lines = [
      "safeArea_inside", "safeArea_notTall", "safeArea_outside", "punctuation_fine", "punctuation_latinMarks", "direction_fine", "direction_startsLatin",
      "contrast_fine", "contrast_low", "faces_clear", "faces_noFaces", "faces_covered", "loudness_levelled", "loudness_silent", "loudness_quiet",
      "length_fine", "length_titleLong", "length_titleFast", "length_captionWords", "length_videoLong", "aiLabel_none", "aiLabel_computerVoice", "aiLabel_aiVoice", "aiLabel_aiFace", "aiLabel_aiMade",
      "licences_fine", "licences_credit",
    ];
    for (const l of lines) {
      for (const lang of ["en", "ar"] as const) expect(translate(lang, `ready_${l}` as never)).not.toBe(`ready_${l}`);
    }
    // Plain words: no sound-meter units or colour-file jargon on screen.
    for (const lang of ["en", "ar"] as const) {
      for (const k of ["ready_loudness_levelled", "ready_loudness_quiet", "lookSaveCubeHint"] as const) expect(translate(lang, k)).not.toMatch(/LUFS|LUT|-14|−١٤/);
    }
  });
});
