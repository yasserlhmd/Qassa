import { describe, expect, it } from "vitest";
import {
  adBeats, audiogram, beatCutOk, brollFit, brollPlace, coverPoint, cyclePhotos, sceneErrorKey, darker, fitPlan, fitSeconds, isQuote, kenBurns, kinetic, listCards, looksFor, lyrics, makerSays,
  numberLines, palettes, parseList, parseQuote, photoStory, planSeconds, productAd, scriptFrom, scriptLines, splitLines, NEW_VIDEO, KINDS, HAVES, MORE_HAVES,
  countdownSteps, pageRange, pageScripts, pagesKey, recordClock, recordingSeconds, MAX_PDF_PAGES, textLang, screenBox, screenPlan, slidesPlan, stockQuery, withStock, FRAMES,
  type SceneLook,
} from "../sceneMath";
import type { AdScript } from "../adsMath";

const look = (words: SceneLook["words"], photo: SceneLook["photo"]): SceneLook => ({ id: "t", colours: { top: "#111111", bottom: "#333333" }, words, photo });
const en = { lang: "en" as const, place: NEW_VIDEO };

describe("no filming: words", () => {
  it("keeps Arabic marks and punctuation exactly as typed", () => {
    expect(splitLines("  بِسْمِ اللَّهِ الرَّحْمَٰنِ  \n\n الرَّحِيمِ ")).toEqual(["بِسْمِ اللَّهِ الرَّحْمَٰنِ", "الرَّحِيمِ"]);
  });
  it("cuts one paragraph at its sentences, keeps typed lines", () => {
    expect(scriptLines("Face the window. Hold it steady! Ready?")).toEqual(["Face the window.", "Hold it steady!", "Ready?"]);
    expect(scriptLines("هل أنت جاهز؟ لنبدأ.")).toEqual(["هل أنت جاهز؟", "لنبدأ."]);
    expect(scriptLines("one\ntwo")).toEqual(["one", "two"]);
  });
  it("reads a list: a heading, then items without the numbers typed", () => {
    expect(parseList("Top 3 tips\n1. Light\n2) Sound\n- Steady")).toEqual({ heading: "Top 3 tips", items: ["Light", "Sound", "Steady"] });
    expect(parseList("١. ضوء\n٢. صوت")).toEqual({ heading: "", items: ["ضوء", "صوت"] });
  });
  it("tells a quote from a list", () => {
    expect(isQuote("“Simple is hard.”\n— Someone")).toBe(true);
    expect(isQuote("Top tips\n1. a\n2. b")).toBe(false);
    expect(parseQuote("Simple is hard.\n— Someone")).toEqual({ quote: "Simple is hard.", by: "Someone" });
  });
  it("numbers verses in Arabic-Indic or western digits", () => {
    expect(numberLines(["أ", "ب"], "arabic")).toEqual(["أ (١)", "ب (٢)"]);
    expect(numberLines(["a"], "western")).toEqual(["a (1)"]);
    expect(numberLines(["a"], "none")).toEqual(["a"]);
  });
  it("labels the maker's claims", () => {
    expect(makerSays("Cold for 24 hours", "en")).toBe("The maker says: Cold for 24 hours");
    expect(makerSays("بارد ٢٤ ساعة", "ar")).toBe("حسب الشركة: بارد ٢٤ ساعة");
  });
});

describe("no filming: looks", () => {
  it("offers every kind for some answer, and two or three looks for each", () => {
    expect([...HAVES, ...MORE_HAVES].flatMap((h) => KINDS[h]).sort()).toEqual(["audiogram", "chart", "kinetic", "list", "lyrics", "photoStory", "product", "screen", "slides", "whiteboard"]);
    for (const kind of Object.values(KINDS).flat()) {
      const looks = looksFor(kind, []);
      expect(looks.length).toBeGreaterThanOrEqual(2);
      expect(looks.length).toBeLessThanOrEqual(3);
    }
  });
  it("starts from the brand's colours, darkened so white words read", () => {
    expect(darker("#ffffff", 0.5)).toBe("#808080");
    expect(palettes(["#ff7a45"])[0]).toEqual({ top: darker("#ff7a45", 0.72), bottom: darker("#ff7a45", 0.35) });
    expect(palettes(["nope"]).length).toBe(3);
  });
});

describe("no filming: motion", () => {
  it("finds where a face lands when the photo fills the frame", () => {
    // A wide photo in a tall frame, looking at a face on the right: it lands in view.
    const [x] = coverPoint(4000, 3000, 1080, 1920, [0.8, 0.5], [0.8, 0.5]);
    expect(x).toBeGreaterThan(0.3);
    expect(x).toBeLessThan(1);
    expect(coverPoint(1080, 1920, 1080, 1920, [0.5, 0.5], [0.25, 0.75])).toEqual([0.25, 0.75]);
  });
  it("zooms while the face stays where it is", () => {
    const keys = kenBurns(3, 0, [0.7, 0.3]);
    expect(keys.map((k) => k.scale)).toEqual([1, 1.14]);
    const end = keys[1];
    // The face's place after zooming around the middle with the shift.
    expect(0.5 + end.x + (0.7 - 0.5) * end.scale).toBeCloseTo(0.7, 4);
    expect(0.5 + end.y + (0.3 - 0.5) * end.scale).toBeCloseTo(0.3, 4);
    expect(kenBurns(3, 1).map((k) => k.scale)).toEqual([1.14, 1]);
  });
});

describe("no filming: plans", () => {
  it("a photo story: a scene per photo, faces in focus, words and voice in step", () => {
    const plan = photoStory({
      ...en, frame: { w: 1080, h: 1920 }, look: look("line", "fill"),
      photos: [{ path: "/a.jpg", width: 1000, height: 1000, face: [0.3, 0.4] }, { path: "/b.jpg", width: 800, height: 600, face: null }],
      lines: ["Day one", ""], voices: [{ path: "/v1.wav", seconds: 2 }, null],
    });
    expect(plan.scenes.map((s) => s.background.kind)).toEqual(["photo", "photo"]);
    expect(plan.scenes[0].focus).toEqual([0.3, 0.4]);
    expect(plan.scenes[0].seconds).toBeCloseTo(2.3);
    expect(plan.scenes[1].fade).toBe(true);
    expect(plan.titles).toHaveLength(1);
    expect(plan.audio).toEqual([{ path: "/v1.wav", start: 0, mark: null }]);
  });

  it("kinetic text: on a new video the voice's lines become captions timed to it", () => {
    const plan = kinetic({ ...en, look: look("word", "blur"), lines: ["One two.", "Three."], voices: [{ path: "/1.wav", seconds: 1 }, { path: "/2.wav", seconds: 2 }] });
    expect(plan.audio.map((a) => [a.start, a.lines, a.hear])).toEqual([[0, ["One two."], true], [1.3, ["Three."], true]]);
    expect(plan.titles).toHaveLength(0);
    expect(plan.captions?.animation).toBe("words");
    expect(plan.captions?.place).toBe("middle");
  });

  it("kinetic text as B-roll: titles, and the video's captions are left alone", () => {
    const plan = kinetic({ lang: "en", place: { mode: "overlay", at: 4, until: 0 }, look: look("line", "blur"), lines: ["One.", "Two."], voices: [{ path: "/1.wav", seconds: 1 }, null] });
    expect(plan.captions).toBeNull();
    expect(plan.titles.map((t) => t.motion)).toEqual(["pop", "pop"]);
    expect(plan.audio[0].lines).toEqual([]);
  });

  it("kinetic text in my own recording: lines matched to it, held a line at a time", () => {
    const plan = kinetic({ ...en, look: look("line", "fill"), lines: ["a b", "c"], own: { path: "/me.wav", seconds: 3 } });
    expect(plan.audio).toHaveLength(1);
    expect(plan.audio[0]).toMatchObject({ lines: ["a b", "c"], hear: true, holdLines: true });
    expect(planSeconds(plan)).toBeCloseTo(3.3);
  });

  it("lists: a heading card and numbered items in the language's digits", () => {
    const plan = listCards({ lang: "ar", place: NEW_VIDEO, look: look("card", "blur"), heading: "أفضل ٣", items: ["ضوء", "صوت"] });
    expect(plan.titles.map((t) => t.text)).toEqual(["أفضل ٣", "١. ضوء", "٢. صوت"]);
    expect(plan.titles.map((t) => t.look)).toEqual(["hook", "banner", "banner"]);
    const quote = listCards({ ...en, look: look("card", "blur"), heading: "", items: ["Simple is hard."], quoteBy: "Someone" });
    expect(quote.titles.map((t) => t.text)).toEqual(["Simple is hard.", "— Someone"]);
  });

  it("an audiogram: the audio, its cover, a waveform and the words heard", () => {
    const plan = audiogram({ ...en, audio: { path: "/pod.mp3", seconds: 70 }, cover: "/c.jpg", look: look("word", "whole") });
    expect(plan.scenes[0].background).toMatchObject({ kind: "art", path: "/c.jpg" });
    expect(plan.waves[0]).toMatchObject({ audio: "/pod.mp3", seconds: 70 });
    expect(plan.audio[0]).toMatchObject({ hear: true, track: "Audio" });
    expect(plan.captions).not.toBeNull();
  });

  it("lyrics: lines held one at a time, verse numbers added, words untouched", () => {
    const plan = lyrics({ lang: "ar", place: NEW_VIDEO, audio: { path: "/r.m4a", seconds: 9 }, lines: ["بِسْمِ اللَّهِ", "الرَّحْمَٰنِ"], cover: null, look: look("line", "blur"), digits: "arabic" });
    expect(plan.audio[0]).toMatchObject({ lines: ["بِسْمِ اللَّهِ (١)", "الرَّحْمَٰنِ (٢)"], holdLines: true });
    expect(plan.captions).toMatchObject({ animation: "none", look: "boxed" });
    const broll = lyrics({ lang: "ar", place: { mode: "overlay", at: 0, until: 0 }, audio: { path: "/r.m4a", seconds: 9 }, lines: ["أ", "ب"], cover: null, look: look("line", "blur"), digits: "none" });
    expect(broll.titles.reduce((a, t) => a + t.seconds, 0)).toBeCloseTo(9);
  });

  it("a product ad: real photos only, the maker's claims labelled", () => {
    const script: AdScript = {
      seconds: 15, words: 10, beats: [
        { kind: "hook", spoken: "Warm water at work?", onScreen: "Warm water?" },
        { kind: "proof", spoken: "Cold for 24 hours.", onScreen: "Cold 24 h" },
        { kind: "cta", spoken: "Get yours.", onScreen: "" },
      ],
    };
    const beats = adBeats(script, "en", false);
    expect(beats[1].onScreen).toBe("The maker says: Cold 24 h");
    expect(beats[2].onScreen).toBe("Get yours.");
    expect(adBeats(script, "en", true)[1].onScreen).toBe("Cold 24 h");
    const plan = productAd({ ...en, photos: ["/p.jpg"], beats, look: look("card", "whole") });
    expect(plan.scenes.every((s) => s.background.kind === "framed" && s.background.path === "/p.jpg")).toBe(true);
    expect(plan.titles[0].look).toBe("hook");
    const none = productAd({ ...en, photos: [], beats, look: look("card", "whole") });
    expect(none.scenes.every((s) => s.background.kind === "gradient")).toBe(true);
  });

  it("the ad check can read lines a person wrote", () => {
    const s = scriptFrom(["Hook here", "Middle", "Buy now"], 12);
    expect(s.beats.map((b) => b.kind)).toEqual(["hook", "problem", "cta"]);
  });
});

describe("no filming: B-roll", () => {
  it("goes over the stretch picked, else from the playhead", () => {
    expect(brollPlace("top", 5, [2, 6], 3)).toEqual({ mode: "overlay", at: 2, until: 6 });
    expect(brollPlace("instead", 5, null, 3)).toEqual({ mode: "replace", at: 5, until: 8 });
  });
  it("fits scenes, words and motion to the stretch", () => {
    const plan = listCards({ ...en, look: look("card", "blur"), heading: "", items: ["a", "b"] });
    const fitted = fitPlan(plan, 2);
    expect(planSeconds(fitted)).toBeCloseTo(2);
    expect(fitted.titles[1].start).toBeCloseTo(1);
    expect(fitted.scenes[0].motion?.[1].at).toBeCloseTo(1);
    expect(fitSeconds([1, 3], 8)).toEqual([2, 6]);
  });
});

describe("no filming: ads over audio and languages", () => {
  it("spreads an ad's words over the audio, hook first", async () => {
    const { beatTitles, textLang } = await import("../sceneMath");
    const t = beatTitles([{ kind: "hook", spoken: "", onScreen: "Hi" }, { kind: "cta", spoken: "", onScreen: "Buy" }], 10);
    expect(t.map((x) => [x.text, x.start, x.look])).toEqual([["Hi", 0, "hook"], ["Buy", 5, "note"]]);
    expect(textLang("مرحبا hello يا", "en")).toBe("ar");
    expect(textLang("hello", "ar")).toBe("en");
    expect(textLang("123", "ar")).toBe("ar");
  });
});

describe("no filming: review fixes", () => {
  const voiced = (place = NEW_VIDEO) =>
    kinetic({ lang: "en", place, look: look("line", "blur"), lines: ["One.", "Two."], voices: [{ path: "/1.wav", seconds: 2 }, { path: "/2.wav", seconds: 2 }] });

  it("instead of a short stretch, read-aloud scenes keep their length and the stretch grows", () => {
    const plan = brollFit(voiced(), brollPlace("instead", 0, [10, 11], 0), true);
    expect(plan.place).toEqual({ mode: "replace", at: 10, until: 10 + planSeconds(plan) });
    expect(planSeconds(plan)).toBeCloseTo(4.6);
    expect(plan.captions).toBeNull();
  });

  it("without sound, scenes are fitted to the stretch picked", () => {
    const silent = listCards({ ...en, heading: "", items: ["a", "b"], look: look("card", "fill") });
    const plan = brollFit(silent, brollPlace("instead", 0, [10, 16], 0), true);
    expect(planSeconds(plan)).toBeCloseTo(6);
    expect(plan.place.until).toBe(16);
  });

  it("every scenes error has plain words", () => {
    for (const code of ["photo", "audio", "busy", "empty", "noMain", "noStretch", "place"]) expect(sceneErrorKey(code)).toBeTruthy();
    expect(sceneErrorKey(null)).toBeNull();
  });

  it("the beat cut is skipped when words sit on the photos", () => {
    const photos = [{ path: "/a.jpg", width: 10, height: 10, face: null }, { path: "/b.jpg", width: 10, height: 10, face: null }];
    const frame = { w: 1080, h: 1920 };
    expect(beatCutOk(photoStory({ ...en, frame, look: look("line", "fill"), photos }))).toBe(true);
    expect(beatCutOk(photoStory({ ...en, frame, look: look("line", "fill"), photos, lines: ["Day one", "Day two"] }))).toBe(false);
  });

  it("a photo-story ad keeps every part, its call to action too, reusing the photos", () => {
    const photos = [{ path: "/a.jpg", width: 10, height: 10, face: null }, { path: "/b.jpg", width: 10, height: 10, face: null }];
    const lines = ["Hook", "Problem", "Fix", "Buy now"];
    const plan = photoStory({ ...en, frame: { w: 1080, h: 1920 }, look: look("line", "fill"), photos: cyclePhotos(photos, lines.length), lines });
    expect(plan.scenes).toHaveLength(4);
    expect(plan.titles.map((t) => t.text)).toContain("Buy now");
    expect(plan.scenes.map((s) => (s.background as { path: string }).path)).toEqual(["/a.jpg", "/b.jpg", "/a.jpg", "/b.jpg"]);
    expect(cyclePhotos(photos, 1)).toHaveLength(2);
    expect(cyclePhotos([], 3)).toEqual([]);
  });
});

const credit = (licence: string) => ({ sourceUrl: "https://commons.wikimedia.org/wiki/File:W.jpg", author: "Ana", licence, site: "Wikimedia Commons" });

describe("no filming: my screen", () => {
  it("frames a wide recording on a tall video with room for a title, inside the frame", () => {
    const b = screenBox(FRAMES.vertical, 16 / 9);
    expect(b.x).toBeCloseTo(0.05);
    expect(b.w).toBeCloseTo(0.9);
    expect((b.w * 1080) / (b.h * 1920)).toBeCloseTo(16 / 9, 2);
    expect(b.y).toBeGreaterThan(0.15);
    expect(b.y + b.h).toBeLessThan(1);
    // A tall recording on a wide video is held to 70% of the height.
    const tall = screenBox(FRAMES.landscape, 9 / 16);
    expect(tall.h).toBeCloseTo(0.7);
    expect(tall.x + tall.w).toBeLessThanOrEqual(1);
  });
  it("is one scene with the recording framed or full, silent as B-roll on top", () => {
    const video = { path: "/r/Recording 1.webm", seconds: 12 };
    const framed = screenPlan({ ...en, video, shape: 16 / 9, look: look("card", "whole"), frame: FRAMES.vertical, title: "How to export" });
    expect(framed.scenes).toHaveLength(1);
    expect(framed.scenes[0].clip).toMatchObject({ path: video.path, volume: 1 });
    expect(framed.scenes[0].clip?.box).not.toBeNull();
    expect(framed.titles[0]).toMatchObject({ text: "How to export", seconds: 12 });
    const full = screenPlan({ ...en, place: { mode: "overlay", at: 3, until: 3 }, video, shape: 16 / 9, look: look("card", "fill"), frame: FRAMES.vertical, muted: true });
    expect(full.scenes[0].clip).toMatchObject({ box: null, volume: 0 });
    expect(full.titles).toEqual([]);
    expect(planSeconds(full)).toBe(12);
  });
  it("counts down 3, 2, 1 and shows the time as m:ss", () => {
    expect(countdownSteps(3)).toEqual([3, 2, 1]);
    expect(recordClock(0)).toBe("0:00");
    expect(recordClock(75.6)).toBe("1:15");
  });
  it("takes a recording's length from the file, else the recorder's clock, never its sound", () => {
    expect(recordingSeconds(12.4, 13)).toBe(12.4);
    // The file says nothing (a browser recording): the recorder's clock.
    expect(recordingSeconds(0, 9.5)).toBe(9.5);
    expect(recordingSeconds(NaN, 9.5)).toBe(9.5);
    expect(recordingSeconds(0)).toBe(0);
  });
});

describe("no filming: a PDF or slides", () => {
  it("reads a page range, Arabic digits too, and every page when empty", () => {
    expect(pageRange("2-4, 7", 10)).toEqual([2, 3, 4, 7]);
    expect(pageRange("٣-١", 5)).toEqual([1, 2, 3]);
    expect(pageRange("9, 2, 2, 40", 10)).toEqual([9, 2]);
    expect(pageRange("", 3)).toEqual([1, 2, 3]);
    expect(pageRange("nonsense", 2)).toEqual([1, 2]);
  });
  it("takes at most 60 pages, and says 1, 2, 3-10 and 11+ pages the Arabic way", () => {
    expect(MAX_PDF_PAGES).toBe(60);
    expect(pageRange("", 200)).toHaveLength(60);
    expect(pageRange("", 200).at(-1)).toBe(60);
    expect(pageRange("100-200", 300)).toEqual(Array.from({ length: 60 }, (_, i) => 100 + i));
    expect(pageRange("5, 1-100", 300)).toHaveLength(60);
    expect(pageRange("", 300, Infinity)).toHaveLength(300);
    expect([1, 2, 3, 10, 11, 60].map(pagesKey)).toEqual(["nfPdfPage1", "nfPdfPage2", "nfPdfPages", "nfPdfPages", "nfPdfPagesMany", "nfPdfPagesMany"]);
  });
  it("counts Arabic letters kept in their joined forms as Arabic", () => {
    // "أهلا بكم" as some PDFs keep it, in presentation forms.
    expect(textLang("\uFE83\uFEEC\uFEFC \uFE91\uFEDC\uFEE2 ok", "en")).toBe("ar");
  });
  it("reads the person's notes where given, else the page's words", () => {
    expect(pageScripts(["Page one words", "Page two"], "My note for one\n\n")).toEqual(["My note for one", "Page two"]);
    expect(pageScripts(["a  b"], "")).toEqual(["a b"]);
  });
  it("makes a scene per page, whole on colour or filling, with its reading and a slow zoom", () => {
    const pages = ["/s/page-1.png", "/s/page-2.png"];
    const plan = slidesPlan({ ...en, pages, look: look("line", "whole"), zoom: true, voices: [{ path: "/v/idea-1.wav", seconds: 3 }, null], seconds: 5 });
    expect(plan.scenes.map((s) => s.background.kind)).toEqual(["framed", "framed"]);
    expect(plan.scenes.map((s) => s.seconds)).toEqual([3.3, 5]);
    expect(plan.scenes[0].motion?.[1].scale).toBeGreaterThan(1);
    expect(plan.audio).toEqual([{ path: "/v/idea-1.wav", start: 0, mark: null }]);
    const still = slidesPlan({ ...en, pages, look: look("line", "fill"), zoom: false });
    expect(still.scenes[0].background).toEqual({ kind: "photo", path: pages[0] });
    expect(still.scenes[0].motion?.[1].scale).toBe(1.05);
  });
});

describe("no filming: free stock", () => {
  it("searches the words that say something, not the little ones", () => {
    expect(stockQuery("How to take a photo near the window at sunset")).toBe("photo window sunset");
    expect(stockQuery("صوِّر قرب النافذة في الصباح")).toBe("صور النافذة الصباح");
    expect(stockQuery("")).toBe("");
  });
  it("puts pictures found online behind plain scenes, each with its credit", () => {
    const plan = kinetic({ ...en, lines: ["One", "Two", "Three"], look: look("word", "blur") });
    const out = withStock(plan, [{ path: "/stock/a.jpg", credit: credit("CC BY-SA 4.0") }, { path: "/stock/b.jpg", credit: credit("CC0") }], look("word", "blur"));
    expect(out.scenes.map((s) => s.background)).toEqual([{ kind: "blur", path: "/stock/a.jpg" }, { kind: "blur", path: "/stock/b.jpg" }, { kind: "blur", path: "/stock/a.jpg" }]);
    expect(out.scenes.map((s) => s.credit?.licence)).toEqual(["CC BY-SA 4.0", "CC0", "CC BY-SA 4.0"]);
    expect(withStock(plan, [], look("word", "blur"))).toBe(plan);
    // A clip plays on through the scenes, silent.
    const clip = withStock(plan, [{ path: "/stock/v.mp4", credit: credit("Pexels License"), seconds: 30 }], look("word", "blur"));
    expect(clip.scenes.map((s) => s.clip?.from)).toEqual([0, plan.scenes[0].seconds, plan.scenes[0].seconds + plan.scenes[1].seconds]);
    expect(clip.scenes.every((s) => s.clip?.volume === 0 && s.clip.box === null)).toBe(true);
  });
});
