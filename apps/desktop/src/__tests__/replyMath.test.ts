import { describe, expect, it } from "vitest";
import { followUps, slashMatches, splitForDevice, SLASH_REQUESTS } from "../replyMath";
import { TICKS_PER_SECOND, type Snapshot } from "../types";

const video = (over: Record<string, unknown> = {}) =>
  ({
    timeline: {
      settings: { width: 1920, height: 1080 },
      assets: { a: { id: "a", hasAudio: true } },
      tracks: [{ id: "t", kind: "video", name: "Main", clips: [{ id: "c", asset: "a", start: 0, duration: 10 * TICKS_PER_SECOND }] }],
      ...over,
    },
  }) as unknown as Snapshot;

describe("what to do next", () => {
  it("offers what the video still needs, then export", () => {
    expect(followUps(video(), "en")).toEqual(["Remove the pauses", "Add captions", "Export it"]);
    expect(followUps(video(), "en", { done: ["pauses"] })).toEqual(["Add captions", "Make it vertical", "Export it"]);
  });
  it("in the browser, only what works there", () => {
    expect(followUps(video(), "en", { web: true })).toEqual(["Make it vertical", "Add calm music", "Export it"]);
  });
  it("nothing for an empty video", () => expect(followUps(video({ tracks: [] }), "en")).toEqual([]));
});

describe("/ commands", () => {
  const items = SLASH_REQUESTS.map((r) => ({ id: r.id, label: r.en }));
  it("lists all, then the ones that match", () => {
    expect(slashMatches(items, "/")).toHaveLength(items.length);
    expect(slashMatches(items, "/mus")[0].id).toBe("music");
    expect(slashMatches(items, "/hashtags").map((i) => i.id)).toEqual(["post"]);
    expect(slashMatches(items, "music")).toEqual([]);
  });
});

it("steps the browser cannot do are set apart", () => {
  const steps = [{ tool: "music" }, { tool: "captions" }];
  expect(splitForDevice(steps, true)).toEqual({ can: [steps[0]], cannot: [steps[1]] });
  expect(splitForDevice(steps, false).cannot).toEqual([]);
});
