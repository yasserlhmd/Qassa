import { beforeEach, describe, expect, it, vi } from "vitest";

const calls: { svg: number; forgot: string[][] } = { svg: 0, forgot: [] };
let failOn = -1;
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("../api", () => ({
  drawApi: {
    svgVideo: async () => {
      const n = calls.svg++;
      if (n === failOn) throw "scenes:draw";
      return `/made/drawings/drawing-${n}.mp4`;
    },
    boardVideo: async () => "/made/drawings/drawing-board.mp4",
    forget: async (paths: string[]) => {
      calls.forgot.push(paths);
    },
  },
}));

import { drawnPaths, drawScenes } from "../drawRun";
import { chartColours, parseTable, type ChartSpec } from "../chartMath";
import { chartPlan, NEW_VIDEO } from "../sceneMath";
import { LONGEST_DRAWN, mostBoardWords, sayingSeconds } from "../whiteboardMath";

const chart: ChartSpec = { kind: "big", table: parseTable("A, 1\nB, 2\nC, 3"), title: "", source: "", digits: "western", lang: "en", colours: chartColours(["#000000", "#111111"], []) };
const look = { id: "x", colours: { top: "#000000", bottom: "#111111", ink: "#ffffff", accent: "#ff0000" } } as never;
const frame = { w: 108, h: 192 };

describe("drawing scenes on this computer", () => {
  beforeEach(() => {
    calls.svg = 0;
    calls.forgot = [];
    failOn = -1;
  });

  it("draws each scene and keeps nothing it could not use", async () => {
    const plan = await drawScenes(chartPlan({ lang: "en", place: NEW_VIDEO, chart, look }), frame);
    expect(drawnPaths(plan)).toEqual(["/made/drawings/drawing-0.mp4", "/made/drawings/drawing-1.mp4", "/made/drawings/drawing-2.mp4"]);
    expect(calls.forgot).toEqual([]);
  });

  it("takes the videos already made away when a later one fails", async () => {
    failOn = 2;
    await expect(drawScenes(chartPlan({ lang: "en", place: NEW_VIDEO, chart, look }), frame)).rejects.toBe("scenes:draw");
    expect(calls.forgot).toEqual([["/made/drawings/drawing-0.mp4", "/made/drawings/drawing-1.mp4"]]);
  });

  it("stops and tidies up when the panel is closed meanwhile", async () => {
    let open = 2;
    await expect(drawScenes(chartPlan({ lang: "en", place: NEW_VIDEO, chart, look }), frame, () => open-- > 0)).rejects.toBe("scenes:stopped");
    expect(calls.forgot).toEqual([["/made/drawings/drawing-0.mp4", "/made/drawings/drawing-1.mp4"]]);
  });

  it("says a drawing is too long before drawing anything", async () => {
    await expect(drawScenes(chartPlan({ lang: "en", place: NEW_VIDEO, chart, look, seconds: LONGEST_DRAWN + 1 }), frame)).rejects.toBe("scenes:drawLong");
    expect(calls.svg).toBe(0);
    // And the words are counted before any voice is made.
    const words = (n: number) => [Array.from({ length: n }, () => "word").join(" ")];
    for (const lang of ["en", "ar"] as const) {
      expect(sayingSeconds(words(mostBoardWords(lang)), lang)).toBeLessThan(LONGEST_DRAWN - 10);
      expect(sayingSeconds(words(mostBoardWords(lang) * 1.2), lang)).toBeGreaterThan(LONGEST_DRAWN - 10);
    }
  });
});
