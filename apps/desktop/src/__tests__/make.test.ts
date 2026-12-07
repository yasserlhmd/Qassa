import { describe, expect, it } from "vitest";
import {
  adGuard, downloadMinutes, MAKE_ERRORS, skeleton, stem, eachTime, mentionsProduct, musicSeconds, offeredParts, partReady, pictureWords, sceneWords, whyNot, withDepth,
  type Made, type MakePart, type MakeState,
} from "../makeMath";
import { kinetic, NEW_VIDEO, photoStory, productAd, withStock, FRAMES, type SceneLook } from "../sceneMath";
import { errorWords, translate } from "../i18n";

const look = (photo: SceneLook["photo"]): SceneLook => ({ id: "t", colours: { top: "#111111", bottom: "#333333" }, words: "word", photo });
const en = { lang: "en" as const, place: NEW_VIDEO };
const credit = { sourceUrl: "", author: "Tongyi-MAI", licence: "Apache-2.0", site: "Made with AI on this computer", title: "Z-Image-Turbo · stable-diffusion.cpp" };
const part = (kind: MakePart["kind"], installed: boolean, problem: string | null = null): MakePart => ({
  kind, model: "m", licence: "Apache-2.0", maker: "x", installed, bytes: 0, partial: 0, plan: null, problem, modelBytes: 1e9,
  fit: { level: problem ? "notHere" : "fast", engine: "cpu", secondsEach: 20, reason: problem, offload: false },
});

describe("make new things: what this device offers", () => {
  const state: MakeState = { parts: [part("picture", true), part("clip", false, "card"), part("depth", true), part("music", false, "notReady")], fake: false };
  it("offers the parts it can run and says why not for the rest", () => {
    const { shown, hidden } = offeredParts(state);
    expect(shown.map((p) => p.kind)).toEqual(["picture", "depth"]);
    expect(hidden.map((p) => p.kind)).toEqual(["clip", "music"]);
    expect(offeredParts(null)).toEqual({ shown: [], hidden: [] });
    expect(partReady(state, "picture")).toBe(true);
    expect(partReady(state, "clip")).toBe(false);
    expect(partReady(null, "depth")).toBe(false);
  });
  it("names the reason in plain words, in both languages", () => {
    expect(whyNot("card")).toBe("makeNeedCard");
    expect(whyNot("memory")).toBe("makeNeedMemory");
    expect(whyNot("phone")).toBe("makeNeedComputer");
    expect(whyNot("system")).toBe("makeNeedSystem");
    expect(whyNot("notReady")).toBe("makeNotYet");
    for (const lang of ["en", "ar"] as const) {
      for (const k of ["makeNeedCard", "makeNotYet", "nfMakeRefused", "nfDepth", "musicWords", "ready_aiLabel_aiMade", "make:product"] as const) expect(translate(lang, k)).not.toBe(k);
      // No technical words on screen.
      for (const k of ["makeIntro", "makeNote_picture", "makeNote_clip", "makeNote_depth", "makeNote_music", "nfDepthNote"] as const) expect(translate(lang, k)).not.toMatch(/diffusion|GGUF|ONNX|parallax|VRAM/i);
    }
  });
  it("words every error the app's side sends, never what follows its code", () => {
    expect(whyNot("oldSystem")).toBe("makeNeedNewer");
    for (const lang of ["en", "ar"] as const) {
      for (const c of MAKE_ERRORS) {
        const said = errorWords(lang, `make:${c}`);
        expect(said, c).not.toMatch(/^make:/);
        expect(said).toBe(translate(lang, `make:${c}` as never));
      }
      // Details from a program or the network never reach the screen.
      const said = errorWords(lang, "make:failed: ggml_vulkan: /home/me/models/x.gguf");
      expect(said).toBe(translate(lang, "make:failed"));
      expect(errorWords(lang, "make:network: dns error huggingface.co")).not.toContain("huggingface");
      expect(errorWords(lang, "make:somethingNew")).toBe(translate(lang, "make:failed"));
    }
  });
  it("says how long a download and each thing take", () => {
    expect(downloadMinutes(6.7e9)).toBe(18);
    expect(downloadMinutes(99e6)).toBe(1);
    expect(eachTime(22)).toEqual({ n: 20, unit: "seconds" });
    expect(eachTime(2)).toEqual({ n: 5, unit: "seconds" });
    expect(eachTime(420)).toEqual({ n: 7, unit: "minutes" });
  });
});

describe("make new things: the words asked for", () => {
  it("keeps the words of a scene, not its numbers, tags, links or emoji", () => {
    expect(sceneWords("1. Morning light on the sea #travel https://x.com 🌅")).toBe("Morning light on the sea");
    expect(sceneWords("٢. شروق فوق البحر @me")).toBe("شروق فوق البحر");
    expect(pictureWords(["One idea", "#tag", "Two"], 6)).toEqual(["One idea", "Two"]);
    expect(pictureWords(["a", "b", "c"], 2)).toEqual(["a", "b"]);
  });
  it("in an ad, never makes the product: its name, brand, or any product word", () => {
    const sold = adGuard("Najm Coffee — cardamom beans\nfresh every week", "Najm Coffee", "Najm");
    expect(mentionsProduct("a cup of najm on a table", sold)).toBe(true);
    expect(mentionsProduct("the bottle on a beach", sold)).toBe(true);
    expect(mentionsProduct("المنتج على الطاولة", sold)).toBe(true);
    expect(mentionsProduct("العلبة في المطبخ", sold)).toBe(true);
    expect(mentionsProduct("A calm kitchen counter in morning light", sold)).toBe(false);
    expect(mentionsProduct("مطبخ هادئ في ضوء الصباح", sold)).toBe(false);
    // Arabic letter forms are made one, as on the app's side.
    expect(mentionsProduct("قهوة نجمة", adGuard("قهوه نجمه"))).toBe(true);
    // Little words in the product's name don't count.
    expect(mentionsProduct("the sun and the sea", adGuard("The Best"))).toBe(false);
  });
  it("finds the product however it is written, as the app's side does", () => {
    expect(stem("بالعلبة")).toBe("علب");
    expect(stem("وعلبتها")).toBe("علب");
    expect(stem("bottles")).toBe(stem("bottle"));
    expect(skeleton("Najm")).toBe(skeleton("نجم"));
    for (const asked of ["بالعلبة على الطاولة", "وعلبتها في المطبخ", "علبات ملونة", "للمنتجات", "زجاجات عطر", "قارورة صغيرة", "أنبوب"]) {
      expect(mentionsProduct(asked, "صابون"), asked).toBe(true);
    }
    for (const asked of ["two jars on a shelf", "a tube of cream", "glass vials", "perfume on silk", "cosmetics flat lay", "the serum's dropper"]) {
      expect(mentionsProduct(asked, "Lumi"), asked).toBe(true);
    }
    expect(mentionsProduct("كوب نجم على الطاولة", "Najm Coffee")).toBe(true);
    expect(mentionsProduct("Najm cup on a table", "قهوة نجم")).toBe(true);
    expect(mentionsProduct("سامسونج على مكتب", "Samsung")).toBe(true);
    expect(mentionsProduct("an LG screen in a living room", "LG")).toBe(true);
    expect(mentionsProduct("a glowing sunset", "LG")).toBe(false);
    expect(mentionsProduct("a box of old photos", "Lumi soap")).toBe(false);
    expect(mentionsProduct("a gift box with a ribbon", "Najm gift box")).toBe(true);
    expect(mentionsProduct("كريم يبتسم في المطبخ", "صابون")).toBe(false);
  });
  it("names the product by its name and brand, not its description's words", () => {
    // Before the ad is written: the start of what was typed.
    const guard = adGuard("Handmade soap for dry skin in summer");
    expect(guard).toBe("Handmade soap for");
    expect(mentionsProduct("summer beach", guard)).toBe(false);
    expect(mentionsProduct("a bar of handmade soap", guard)).toBe(true);
    expect(adGuard("Najm Coffee: cardamom beans, roasted weekly")).toBe("Najm Coffee");
    // Once written: its name and brand.
    expect(adGuard("Handmade soap for dry skin in summer", "Lumi Soap", "Lumi")).toBe("Lumi Soap Lumi");
    expect(mentionsProduct("dry skin in winter", adGuard("x", "Lumi Soap", "Lumi"))).toBe(false);
  });
  it("makes music for the video's length, between 10 seconds and 5 minutes", () => {
    expect(musicSeconds(42.4)).toBe(42);
    expect(musicSeconds(0)).toBe(10);
    expect(musicSeconds(900)).toBe(300);
  });
});

describe("make new things: in the scenes", () => {
  const mark = { kind: "madePicture" as const, voice: "" };
  it("a made picture sits behind the words like a found one, keeping its AI mark", () => {
    const plan = kinetic({ ...en, lines: ["One", "Two"], look: look("blur") });
    const out = withStock(plan, [{ path: "/made/a.png", credit, seconds: 0, made: mark }], look("blur"));
    expect(out.scenes.map((s) => s.background)).toEqual([{ kind: "blur", path: "/made/a.png" }, { kind: "blur", path: "/made/a.png" }]);
    expect(out.scenes.every((s) => s.made?.kind === "madePicture" && s.credit?.licence === "Apache-2.0")).toBe(true);
    // A found picture has no mark.
    const found = withStock(plan, [{ path: "/stock/a.jpg", credit }], look("blur"));
    expect(found.scenes.every((s) => s.made === undefined)).toBe(true);
  });
  it("a photo moved in depth plays over the whole frame, silent, marked", () => {
    const frame = FRAMES.vertical;
    const plan = photoStory({ ...en, photos: [{ path: "/p/a.jpg", width: 1200, height: 800, face: null }, { path: "/p/b.jpg", width: 800, height: 1200, face: null }], look: look("fill"), frame });
    const moved: Record<string, Made> = { "/p/a.jpg": { path: "/made/a.mp4", seconds: 3, width: frame.w, height: frame.h, mark: { kind: "depthMotion", voice: "" }, credit } };
    const out = withDepth(plan, moved, frame);
    expect(out.scenes[0].clip).toEqual({ path: "/made/a.mp4", from: 0, box: null, volume: 0 });
    expect(out.scenes[0].motion).toEqual([]);
    expect(out.scenes[0].made?.kind).toBe("depthMotion");
    // A photo not moved stays as it was.
    expect(out.scenes[1]).toEqual(plan.scenes[1]);
  });
  it("a moved product shot stays in its own box, on its colours", () => {
    const frame = FRAMES.vertical;
    const beats = [{ kind: "hook" as const, spoken: "Hi", onScreen: "Hi", seconds: 2 }];
    const plan = productAd({ ...en, photos: ["/p/shoe.jpg"], beats: beats as never, look: look("whole") });
    const s0 = plan.scenes[0];
    if (s0.background.kind !== "framed") throw new Error("expected a framed product shot");
    const moved: Record<string, Made> = { "/p/shoe.jpg": { path: "/made/shoe.mp4", seconds: 2, width: 800, height: 800, mark: { kind: "depthMotion", voice: "" }, credit } };
    const out = withDepth(plan, moved, frame);
    const s = out.scenes[0];
    expect(s.background).toEqual({ kind: "gradient", top: s0.background.top, bottom: s0.background.bottom });
    const box = s.clip?.box;
    expect(box).toBeTruthy();
    expect(box!.x + box!.w / 2).toBeCloseTo(0.5);
    expect(box!.w * frame.w).toBeCloseTo(box!.h * frame.h);
    expect(s.clip?.volume).toBe(0);
    expect(s.made?.kind).toBe("depthMotion");
  });
});
