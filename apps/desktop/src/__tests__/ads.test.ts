import { describe, expect, it } from "vitest";
import {
  adErrorCode,
  addBenefit,
  amountText,
  checkRuns,
  beatSeconds,
  cardEmpty,
  confirmFact,
  defaultBrief,
  editFact,
  emptyCard,
  factRows,
  finalScript,
  makeDraft,
  mergeCards,
  mergeIssues,
  mergePhotoFacts,
  num,
  priceText,
  productName,
  remapClips,
  removeFact,
  shapesFor,
  sizeText,
  sortIssues,
  unconfirmed,
  unusedPhotoFacts,
  type AdHook,
  type Angle,
  type AdIssue,
  type AdScript,
  type ProductCard,
} from "../adsMath";

const page = (text: string) => ({ text, source: "page" as const, confirmed: false });

function card(): ProductCard {
  return { ...emptyCard(), name: page("Hydro Bottle 750ml - Matte Black | Acme"), benefits: [page("Cold for 24 hours"), page("Leak-proof")] };
}

const script: AdScript = {
  seconds: 15,
  words: 0,
  beats: [
    { kind: "hook", spoken: "Your water is warm by noon?", onScreen: "Warm water by noon?" },
    { kind: "fix", spoken: "This bottle keeps it cold for 24 hours, the page says.", onScreen: "Cold 24 h" },
    { kind: "cta", spoken: "Link below.", onScreen: "Link below" },
  ],
};
const hook: AdHook = { id: "curiosity-1", family: "curiosity", spoken: "Nobody told me this about bottles", onScreen: "Wait for it", firstShot: "Hold it up" };

describe("make an ad: the product card", () => {
  it("lists every fact with where it came from", () => {
    const rows = factRows(card());
    expect(rows.map((r) => r.key)).toEqual(["name", "benefit:0", "benefit:1"]);
    expect(rows.every((r) => r.fact.source === "page")).toBe(true);
    expect(unconfirmed(card())).toBe(3);
  });

  it("an edited fact becomes the person's own; confirming keeps its source", () => {
    let c = editFact(card(), "benefit:0", "Cold for 12 hours");
    expect(c.benefits[0]).toEqual({ text: "Cold for 12 hours", source: "user", confirmed: true });
    c = confirmFact(c, "name");
    expect(c.name).toMatchObject({ source: "page", confirmed: true });
    expect(unconfirmed(c)).toBe(1);
    // Saving the same words only confirms them.
    expect(editFact(card(), "benefit:1", "Leak-proof").benefits[1]).toMatchObject({ source: "page", confirmed: true });
  });

  it("removes facts, and empty edits remove too", () => {
    expect(removeFact(card(), "benefit:0").benefits.map((b) => b.text)).toEqual(["Leak-proof"]);
    expect(editFact(card(), "name", "  ").name).toBeNull();
    expect(removeFact(card(), "brand")).toEqual(card());
    expect(removeFact(card(), "benefit:9")).toEqual(card());
  });

  it("adds the person's facts once", () => {
    const c = addBenefit(addBenefit(card(), " Fits a car cup holder "), "Fits a car cup holder");
    expect(c.benefits.at(-1)).toEqual({ text: "Fits a car cup holder", source: "user", confirmed: true });
    expect(c.benefits).toHaveLength(3);
    expect(addBenefit(card(), "")).toEqual(card());
  });

  it("photo facts are marked as from a photo and wait to be confirmed", () => {
    const facts = { what: "a stainless steel water bottle", words: "KEEP COLD 24H" };
    const fresh = mergePhotoFacts(emptyCard(), facts);
    expect(fresh.name).toEqual({ text: "a stainless steel water bottle", source: "photo", confirmed: false });
    expect(fresh.benefits).toEqual([{ text: "KEEP COLD 24H", source: "photo", confirmed: false }]);
    const named = mergePhotoFacts(card(), facts);
    expect(named.name?.source).toBe("page");
    expect(named.description?.source).toBe("photo");
    expect(named.images).toEqual([]);
    expect(unusedPhotoFacts(named)).toBe(2);
    expect(unusedPhotoFacts(confirmFact(named, "description"))).toBe(1);
    expect(unusedPhotoFacts(card())).toBe(0);
  });

  it("merges what was read into what is known, keeping what is known", () => {
    const read = { ...emptyCard(), name: page("Other"), price: { amount: 25, currency: "USD" }, benefits: [page("Leak-proof"), page("BPA free")], language: "en" as const };
    const m = mergeCards(card(), read);
    expect(m.name?.text).toContain("Hydro");
    expect(m.price?.amount).toBe(25);
    expect(m.benefits.map((b) => b.text)).toEqual(["Cold for 24 hours", "Leak-proof", "BPA free"]);
    expect(cardEmpty(emptyCard())).toBe(true);
    expect(cardEmpty(m)).toBe(false);
  });

  it("gives the product a short name", () => {
    expect(productName(card())).toBe("Hydro Bottle 750ml");
    expect(productName(emptyCard())).toBe("");
  });
});

describe("make an ad: script, draft and finish", () => {
  it("the brief starts in the app's language", () => {
    expect(defaultBrief("en").dialect).toBe("english");
    expect(defaultBrief("ar").dialect).toBe("gulf");
    expect(defaultBrief("ar").placements).toEqual(["tikTok", "reels"]);
  });

  it("the chosen hook opens the script and the person's rewrites win", () => {
    const s = finalScript(script, hook, { 2: "Find it at the link in my bio." });
    expect(s.beats[0].spoken).toBe(hook.spoken);
    expect(s.beats[0].onScreen).toBe(hook.onScreen);
    expect(s.beats[2].spoken).toBe("Find it at the link in my bio.");
    expect(s.words).toBe(6 + 11 + 8);
    expect(finalScript(script, null, {}).beats[0].spoken).toBe(script.beats[0].spoken);
  });

  it("shares the length between beats by words", () => {
    const secs = beatSeconds(script);
    expect(secs).toHaveLength(3);
    expect(secs[1]).toBeGreaterThan(secs[0]);
    expect(secs[2]).toBeGreaterThanOrEqual(1);
    expect(Math.abs(secs.reduce((a, b) => a + b, 0) - 15)).toBeLessThan(0.3);
    expect(beatSeconds({ ...script, beats: [] })).toEqual([]);
  });

  it("makes the draft in beat order, or one take", () => {
    const labels = { hook: "Hook", problem: "Problem", fix: "Fix", proof: "Proof", cta: "CTA" };
    const d = makeDraft(script, labels, ["/a.mp4", null, "/c.mp4"], null, hook);
    expect(d.beats.map((b) => [b.label, b.clip])).toEqual([["Hook", "/a.mp4"], ["Fix", null], ["CTA", "/c.mp4"]]);
    expect(d.hook).toBe("Wait for it");
    const one = makeDraft(script, labels, ["/a.mp4"], "/take.mp4", null);
    expect(one.whole).toBe("/take.mp4");
    expect(one.beats.every((b) => b.clip === null)).toBe(true);
    expect(one.hook).toBe("Warm water by noon?");
  });

  it("picks the export shapes for the platforms", () => {
    expect(shapesFor(["tikTok", "reels"])).toEqual(["tall9x16"]);
    expect(shapesFor(["feed"])).toEqual(["feed4x5"]);
    expect(shapesFor(["shorts", "feed"])).toEqual(["tall9x16", "feed4x5"]);
    expect(shapesFor([])).toEqual(["tall9x16"]);
  });

  it("puts what blocks first", () => {
    const issue = (code: string, blocks: boolean, beat: number | null): AdIssue => ({ code, blocks, beat, text: { en: code, ar: code } });
    const sorted = sortIssues([issue("length", false, null), issue("superlative", false, 1), issue("experience", true, 2), issue("cureClaim", true, 0)]);
    expect(sorted.map((i) => i.code)).toEqual(["cureClaim", "experience", "superlative", "length"]);
  });

  it("writes numbers in Arabic-Indic digits and the Arabic decimal mark in Arabic", () => {
    expect(num("ar", 15)).toBe("١٥");
    expect(num("en", 15)).toBe("15");
    expect(num("ar", 2.5)).toBe("٢٫٥");
    expect(num("en", 2.5)).toBe("2.5");
  });

  it("writes prices and download sizes for the interface's language", () => {
    expect(amountText(149)).toBe("149");
    expect(amountText(24.99)).toBe("24.99");
    expect(amountText(12.5)).toBe("12.50");
    expect(amountText(1.255)).toBe("1.255");
    expect(priceText({ amount: 149, currency: "SAR" }, "ar")).toBe("١٤٩ ريال");
    expect(priceText({ amount: 24.99, currency: "USD" }, "ar")).toBe("٢٤٫٩٩ دولار");
    expect(priceText({ amount: 24.99, currency: "USD" }, "en")).toBe("USD 24.99");
    expect(priceText({ amount: 30, currency: "" }, "ar")).toBe("٣٠");
    expect(sizeText("en", 2_950_000_000)).toBe("3.0 GB");
    expect(sizeText("ar", 1_560_000_000)).toBe("١٫٦ غيغابايت");
    expect(sizeText("ar", 574_000_000)).toBe("٥٧٤ ميغابايت");
  });

  it("moves clips to the matching parts when the script changes", () => {
    const moved = remapClips(["hook", "problem", "fix", "cta"], ["/h.mp4", "/p.mp4", null, "/c.mp4"], ["hook", "fix", "proof", "cta"]);
    expect(moved.clips).toEqual(["/h.mp4", null, null, "/c.mp4"]);
    expect(moved.dropped).toBe(1);
    const same = remapClips(["hook", "fix"], ["/a.mp4", "/b.mp4"], ["hook", "fix"]);
    expect(same).toEqual({ clips: ["/a.mp4", "/b.mp4"], dropped: 0 });
  });

  it("reads backend error codes", () => {
    expect(adErrorCode("ads:private")).toEqual({ code: "private", detail: "" });
    expect(adErrorCode("ads:status|404")).toEqual({ code: "status", detail: "404" });
    expect(adErrorCode("ads:clipOpen|C:\\clips\\a.mp4|bad file")).toEqual({ code: "clipOpen", detail: "C:\\clips\\a.mp4|bad file" });
    expect(adErrorCode("something else")).toBeNull();
    expect(adErrorCode(new Error("ads:stopped"))).toEqual({ code: "stopped", detail: "" });
  });
});

describe("make an ad: the check reads every version once", () => {
  const second: AdHook = { id: "curiosity-2", family: "curiosity", spoken: "Guess what this does.", onScreen: "Guess", firstShot: "" };
  const angle: Angle = {
    id: "firstTry", name: "First try", reason: "", format: "firstTry", hooks: [hook, second], shots: [],
    scripts: [script, { ...script, seconds: 30, beats: [...script.beats.slice(0, 2), { kind: "proof", spoken: "More.", onScreen: "" }, script.beats[2]] }],
  };

  it("checks each length's script once with its hook beat empty, and each hook as a hook", () => {
    const runs = checkRuns(angle, [30, 15, 15], [hook, second], { "firstTry:15": { 1: "My own words." } });
    expect(runs.map((r) => r.seconds)).toEqual([15, 30]);
    for (const r of runs) {
      expect(r.script.beats[0]).toMatchObject({ kind: "hook", spoken: "", onScreen: "" });
      expect(r.hooks.map((h) => h.id)).toEqual([hook.id, second.id]);
    }
    expect(runs[0].script.beats[1].spoken).toBe("My own words.");
    expect(runs[1].script.beats[1].spoken).toBe(script.beats[1].spoken);
    // A rewritten opening line is checked as written.
    expect(checkRuns(angle, [15], [hook], { "firstTry:15": { 0: "I swear by it" } })[0].script.beats[0].spoken).toBe("I swear by it");
  });

  it("keeps one copy of each problem, with its length and part", () => {
    const runs = checkRuns(angle, [15, 30], [hook], {});
    const issue = (code: string, beat: number | null, extra: Partial<AdIssue> = {}): AdIssue => ({ code, blocks: code !== "length", beat, text: { en: code, ar: code }, ...extra });
    const merged = mergeIssues(runs, [
      [issue("cureClaim", 1), issue("thirdPerson", null, { hookId: hook.id })],
      [issue("cureClaim", 1), issue("thirdPerson", null, { hookId: hook.id }), issue("length", null, { text: { en: "30 s", ar: "30" } })],
    ]);
    expect(merged.map((i) => [i.code, i.seconds, i.beatKind])).toEqual([
      ["cureClaim", 15, "fix"],
      ["thirdPerson", 15, undefined],
      ["length", 30, undefined],
    ]);
  });
});
