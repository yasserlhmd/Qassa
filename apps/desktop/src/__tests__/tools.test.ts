import { describe, expect, it } from "vitest";
import { AI_TOOLS, CLIP_TOOLS, DEFAULT_JOB, JOBS, START_WAYS, jobOf, jobOfPanel, saveJob, savedJob } from "../toolsMath";
import { translate } from "../i18n";

describe("where every tool lives", () => {
  it("each project tool has exactly one job", () => {
    const all = JOBS.flatMap((j) => j.tools);
    expect(new Set(all).size).toBe(all.length);
  });
  it("clip tools are never also project tools", () => {
    const all = new Set<string>(JOBS.flatMap((j) => j.tools));
    for (const c of CLIP_TOOLS) expect(all.has(c)).toBe(false);
  });
  it("follows the order a video is made", () => {
    expect(JOBS.map((j) => j.id)).toEqual(["media", "edit", "words", "audio", "look", "publish"]);
  });
  it("keeps every job small (training wheels: at most five tools)", () => {
    for (const j of JOBS) expect(j.tools.length).toBeLessThanOrEqual(5);
  });
  it("finds a tool's job and a panel's job", () => {
    expect(jobOf("captions")).toBe("words");
    expect(jobOf("music")).toBe("audio");
    expect(jobOf("cut")).toBeNull();
    expect(jobOfPanel("text")).toBe("edit");
    expect(jobOfPanel("ready")).toBe("publish");
    expect(jobOfPanel("chat")).toBeNull();
    expect(jobOfPanel(null)).toBeNull();
  });
  it("marks only real tools as AI", () => {
    const all = new Set<string>(JOBS.flatMap((j) => j.tools));
    for (const a of AI_TOOLS) expect(all.has(a)).toBe(true);
  });
  it("remembers the job, and falls back to Edit", () => {
    const m = new Map<string, string>();
    const store = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
    expect(savedJob(store)).toBe(DEFAULT_JOB);
    saveJob("audio", store);
    expect(savedJob(store)).toBe("audio");
    m.set("qassa.job", "nonsense");
    expect(savedJob(store)).toBe("edit");
    expect(savedJob(null)).toBe("edit");
  });
  it("names every job, its hint and its Do it for me request in both languages", () => {
    for (const j of JOBS)
      for (const lang of ["en", "ar"] as const)
        for (const k of [j.name, j.hint, j.ask]) {
          const w = translate(lang, k);
          expect(w).not.toBe(k);
          expect(w.length).toBeGreaterThan(1);
        }
  });
  it("Home starts from what people have: footage first, then ways to make without it", () => {
    expect(START_WAYS.filter((w) => w.group === "have").map((w) => w.id)).toEqual(["edit-clips", "prompter"]);
    expect(new Set(START_WAYS.map((w) => w.testid)).size).toBe(START_WAYS.length);
  });
});
