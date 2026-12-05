import { describe, expect, it } from "vitest";
import {
  addBenefit,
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
  mergePhotoFacts,
  num,
  productName,
  removeFact,
  shapesFor,
  sortIssues,
  unconfirmed,
  type AdHook,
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

  it("photo facts are marked as from a photo and leave colours out", () => {
    const facts = { what: "a stainless steel water bottle", words: "KEEP COLD 24H", colours: "silver", setting: "kitchen" };
    const fresh = mergePhotoFacts(emptyCard(), facts);
    expect(fresh.name).toEqual({ text: "a stainless steel water bottle", source: "photo", confirmed: false });
    expect(fresh.benefits).toEqual([{ text: "KEEP COLD 24H", source: "photo", confirmed: false }]);
    const named = mergePhotoFacts(card(), facts);
    expect(named.name?.source).toBe("page");
    expect(named.description?.source).toBe("photo");
    expect(JSON.stringify(named)).not.toContain("silver");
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

  it("writes numbers in Arabic-Indic digits in Arabic", () => {
    expect(num("ar", 15)).toBe("١٥");
    expect(num("en", 15)).toBe("15");
  });
});
