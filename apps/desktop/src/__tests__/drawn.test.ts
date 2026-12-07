import { readdirSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import {
  barGrowth, chartColours, chartFrames, chartProblem, chartScenes, chartSvg, contrast, csvCells, ease, formatNumber, lineFromZero, niceStep, parseTable, readNumber, rowsLeftOut,
  scaleFor, shares, slots, sourceLine, splitCells, toArabicDigits, westernDigits, wrapWords, MAX_ROWS, MAX_SOURCE, type ChartSpec,
} from "../chartMath";
import { FIRST_ICONS, iconColour, iconDef, iconLabel, iconOf, outlineFor, iconSticker, motionAnimate, sceneIcon, searchIcons } from "../iconMath";
import { ICON_SET } from "../iconSet";
import {
  boardBox, boardLooks, boardSeconds, boardSvg, boardTiming, orderStrokes, partOf, penAt, strokeLength, timeStrokes, voiceParts, type Stroke,
} from "../whiteboardMath";
import { boardPlan, brollFit, brollPlace, chartPlan, fitPlan, HAVES, KINDS, looksFor, MORE_HAVES, NEW_VIDEO, planSeconds, sceneErrorKey, withIcons } from "../sceneMath";

describe("numbers: reading what was typed", () => {
  it("reads numbers as people write them, in either digits", () => {
    expect(readNumber("1,200")).toMatchObject({ value: 1200, before: "", after: "" });
    expect(readNumber("$1,200.50")).toMatchObject({ value: 1200.5, before: "$", decimals: 2 });
    expect(readNumber("45%")).toMatchObject({ value: 45, after: "%" });
    expect(readNumber("١٢٫٥")).toMatchObject({ value: 12.5, decimals: 1 });
    expect(readNumber("٤٥٪")).toMatchObject({ value: 45, after: "%" });
    expect(readNumber("1200 SAR")).toMatchObject({ value: 1200, after: "SAR" });
    expect(readNumber("-3.5")).toMatchObject({ value: -3.5 });
    expect(readNumber("−7")).toMatchObject({ value: -7 });
    // A decimal comma.
    expect(readNumber("12,5")).toMatchObject({ value: 12.5 });
    // Persian digits too.
    expect(readNumber("۱۲۳")).toMatchObject({ value: 123 });
    expect(readNumber("Riyadh")).toBeNull();
    expect(readNumber("12 people came to the shop today")).toBeNull();
    expect(westernDigits("٠١٢٣٤٥٦٧٨٩٫٬")).toBe("0123456789.,");
  });

  it("splits lines however they were typed or pasted", () => {
    expect(splitCells("Riyadh, 1,200")).toEqual(["Riyadh", "1,200"]);
    expect(splitCells("Riyadh\t1200\t900")).toEqual(["Riyadh", "1200", "900"]);
    expect(splitCells("الرياض، ١٢٠٠")).toEqual(["الرياض", "١٢٠٠"]);
    expect(splitCells("Jeddah: 950")).toEqual(["Jeddah", "950"]);
    expect(splitCells("Jeddah,950")).toEqual(["Jeddah", "950"]);
    expect(splitCells("Jeddah 950")).toEqual(["Jeddah", "950"]);
    expect(splitCells("New York 45%")).toEqual(["New York", "45%"]);
    expect(csvCells('"Riyadh, KSA","1,200",900')).toEqual(["Riyadh, KSA", "1,200", "900"]);
    expect(csvCells('"say ""hi""",1')).toEqual(['say "hi"', "1"]);
  });

  it("finds the title, the columns' names and the rows", () => {
    const t = parseTable("Sales this year\nMonth, 2024, 2025\nJan, 120, 150\nFeb, 90, 130\nMar, oops\nApr, 100");
    expect(t.title).toBe("Sales this year");
    expect(t.series).toEqual(["2024", "2025"]);
    expect(t.rows.map((r) => r.label)).toEqual(["Jan", "Feb", "Apr"]);
    expect(t.rows[0].values).toEqual([120, 150]);
    expect(t.rows[2].values[0]).toBe(100);
    expect(Number.isNaN(t.rows[2].values[1])).toBe(true);
    expect(t.unread).toEqual([5]);
    const csv = parseTable('﻿City,People\n"Riyadh, KSA","7,000,000"\nJeddah,4000000', true);
    expect(csv.series).toEqual(["People"]);
    expect(csv.rows).toEqual([{ label: "Riyadh, KSA", values: [7000000] }, { label: "Jeddah", values: [4000000] }]);
  });

  it("keeps the unit the numbers were written with", () => {
    expect(parseTable("a, 45%\nb, 30%\nc, 25%").unit).toEqual({ before: "", after: "%", decimals: 0 });
    expect(parseTable("a, $1.50\nb, $2").unit).toEqual({ before: "$", after: "", decimals: 2 });
  });

  it("shows only as many rows as fit, and says so", () => {
    const many = Array.from({ length: 15 }, (_, i) => `r${i}, ${i}`).join("\n");
    expect(parseTable(many).rows.length).toBe(MAX_ROWS);
    expect(rowsLeftOut(many)).toBe(3);
  });

  it("says why a table can't be a chart", () => {
    expect(chartProblem(parseTable(""), "bars")).toBe("chartNoRows");
    expect(chartProblem(parseTable("a, 5\nb, -2"), "pie")).toBe("chartPieNegative");
    expect(chartProblem(parseTable("a, 5\nb, 0"), "pie")).toBe("chartPieOne");
    expect(chartProblem(parseTable("a, 5"), "line")).toBe("chartLineTwo");
    expect(chartProblem(parseTable("a, 5\nb, -2"), "bars")).toBeNull();
  });
});

describe("numbers: written in less usual ways", () => {
  it("keeps thousands together when commas also split the cells", () => {
    expect(splitCells("Riyadh 1,200")).toEqual(["Riyadh", "1,200"]);
    expect(splitCells("Riyadh,1,200")).toEqual(["Riyadh", "1,200"]);
    expect(splitCells("Jan,100,200", false)).toEqual(["Jan", "100", "200"]);
    expect(parseTable("Month,A,B\nJan,100,200").rows[0].values).toEqual([100, 200]);
    expect(splitCells("Riyadh,12,500,000")).toEqual(["Riyadh", "12,500,000"]);
    expect(splitCells("Riyadh,5,30")).toEqual(["Riyadh", "5", "30"]);
    const t = parseTable("Riyadh 1,200\nJeddah,1,950\nDammam 400");
    expect(t.rows.map((r) => [r.label, r.values])).toEqual([["Riyadh", [1200]], ["Jeddah", [1950]], ["Dammam", [400]]]);
  });

  it("reads currencies with dots, losses in brackets and European decimals", () => {
    expect(readNumber("ر.س 300")).toMatchObject({ value: 300, before: "ر.س" });
    expect(readNumber("300 ر.س")).toMatchObject({ value: 300, after: "ر.س" });
    expect(readNumber("(1,200)")).toMatchObject({ value: -1200, before: "", after: "" });
    expect(readNumber("($1,200.50)")).toMatchObject({ value: -1200.5, before: "$" });
    expect(readNumber("(-5)")).toBeNull();
    expect(readNumber("€1.234,56")).toMatchObject({ value: 1234.56, before: "€", decimals: 2 });
    expect(readNumber("1.234.567")).toMatchObject({ value: 1234567 });
    expect(readNumber("1.5")).toMatchObject({ value: 1.5 });
    expect(readNumber("1.2.3")).toBeNull();
    expect(readNumber(".5")).toMatchObject({ value: 0.5 });
    expect(parseTable("Q1, (300)\nQ2, 500").rows.map((r) => r.values[0])).toEqual([-300, 500]);
  });

  it("never writes NaN: an empty first column is no slice and no big number", () => {
    const table = parseTable("Name, A, B\nOne, , 5\nTwo, 30, 7\nThree, 70, 1");
    expect(table.rows[0].values[0]).toBeNaN();
    const pie = chartSvg(spec({ kind: "pie", table }), 1080, 1920, 10);
    expect(pie).not.toContain("NaN");
    expect(pie).toContain(">One  0%</text>");
    expect(shares([NaN, 30, 70])).toEqual([0, 30, 70]);
    const big = spec({ kind: "big", table });
    expect(chartScenes(big).map((s) => s.row)).toEqual([1, 2]);
    expect(chartSvg({ ...big, row: 0 }, 1080, 1920, 5)).not.toContain("NaN");
    expect(chartProblem(parseTable("A, , 5\nB, , 6"), "big")).toBe("chartNoRows");
  });

  it("breaks a line where a value is missing instead of joining across it", () => {
    const table = parseTable("Month, A, B\nJan, 1, 5\nFeb, 3, 6\nMar, , 7\nApr, 2, 8\nMay, 4, 9");
    expect(table.rows[2].values[0]).toBeNaN();
    const svg = chartSvg(spec({ kind: "line", table }), 1920, 1080, 10);
    const lines = (svg.match(/<polyline points="[^"]*"/g) ?? []).map((l) => l.split(" ").length - 1);
    expect(lines).toEqual([2, 2, 5]);
    expect((svg.match(/<circle /g) ?? []).length).toBe(9);
  });

  it("shows the whole source, on two lines when long", () => {
    const long = "The national statistics office, quarterly visitor survey, second quarter of 2025";
    const svg = chartSvg(spec({ source: long }), 1080, 1920, 10);
    const shown = [...svg.matchAll(/<text[^>]*font-weight="400"[^>]*>([^<]*)<\/text>/g)].map((m) => m[1]).filter((w) => !/^[\d,]+$/.test(w));
    expect(shown.join(" ")).toBe(`Source: ${long}`);
    expect(shown.length).toBe(2);
    expect(svg).not.toContain("…");
    expect(wrapWords("a bb ccc", 4)).toEqual(["a bb", "ccc"]);
    expect(wrapWords("abcdefghij", 4)).toEqual(["abcd", "efgh", "ij"]);
    for (const lang of ["en", "ar"] as const) expect(wrapWords(sourceLine("word ".repeat(MAX_SOURCE / 5).trim(), lang), 56).length).toBeLessThanOrEqual(2);
  });
});

describe("numbers: writing them on screen", () => {
  it("groups thousands and keeps the unit, in either digits", () => {
    const plain = { before: "", after: "", decimals: 0 };
    expect(formatNumber(1234567, plain, "western")).toBe("1,234,567");
    expect(formatNumber(1234567, plain, "arabic")).toBe("١٬٢٣٤٬٥٦٧");
    expect(formatNumber(12.5, { ...plain, decimals: 1 }, "arabic")).toBe("١٢٫٥");
    expect(formatNumber(45, { ...plain, after: "%" }, "western")).toBe("45%");
    expect(formatNumber(45, { ...plain, after: "%" }, "arabic")).toBe("٤٥٪");
    expect(formatNumber(1200, { ...plain, before: "$" }, "western")).toBe("$1,200");
    expect(formatNumber(300, { ...plain, after: "ر.س" }, "arabic")).toBe("٣٠٠ ر.س");
    expect(formatNumber(300, { ...plain, before: "SAR" }, "western")).toBe("SAR 300");
    expect(formatNumber(-3, plain, "western")).toBe("−3");
    expect(formatNumber(-0.001, plain, "western")).toBe("0");
    expect(toArabicDigits("2025")).toBe("٢٠٢٥");
  });

  it("gives shares that add up to 100", () => {
    expect(shares([1, 1, 1])).toEqual([34, 33, 33]);
    expect(shares([50, 30, 20]).reduce((a, b) => a + b)).toBe(100);
    expect(shares([0, 0])).toEqual([0, 0]);
  });

  it("writes where the numbers are from in the chart's language", () => {
    expect(sourceLine(" our report ", "en")).toBe("Source: our report");
    expect(sourceLine("تقريرنا", "ar")).toBe("المصدر: تقريرنا");
    expect(sourceLine("  ", "en")).toBe("");
  });
});

describe("numbers: honest scales", () => {
  it("picks round steps", () => {
    expect(niceStep(0.7)).toBe(1);
    expect(niceStep(23)).toBe(25);
    expect(niceStep(380)).toBe(500);
    expect(niceStep(0)).toBe(1);
  });

  it("starts every bar chart at zero, even when the numbers are far from it", () => {
    const s = scaleFor([980, 1000, 1020], true);
    expect(s.min).toBe(0);
    expect(s.max).toBeGreaterThanOrEqual(1020);
    expect(s.ticks[0]).toBe(0);
    expect(s.ticks.at(-1)).toBe(s.max);
    // Below zero too: zero stays on the axis between them.
    const neg = scaleFor([-30, 50], true);
    expect(neg.min).toBeLessThanOrEqual(-30);
    expect(neg.ticks).toContain(0);
  });

  it("lets a line start near its numbers only when they are all far from zero", () => {
    expect(lineFromZero([980, 1000, 1020])).toBe(false);
    expect(lineFromZero([10, 50, 90])).toBe(true);
    expect(lineFromZero([-5, 3])).toBe(true);
    const s = scaleFor([980, 1000, 1020], false);
    expect(s.min).toBeGreaterThan(0);
    expect(s.min).toBeLessThanOrEqual(980);
  });

  it("lays the rows out in reading order: right to left in Arabic", () => {
    expect(slots(3, 0, 300, false)).toEqual([50, 150, 250]);
    expect(slots(3, 0, 300, true)).toEqual([250, 150, 50]);
  });

  it("grows each bar a little after the one before, all done by the end", () => {
    expect(barGrowth(0, 5, 0)).toBe(0);
    expect(barGrowth(0, 5, 0.3)).toBeGreaterThan(barGrowth(4, 5, 0.3));
    for (let i = 0; i < 5; i++) expect(barGrowth(i, 5, 1)).toBeCloseTo(1, 5);
    expect(ease(2)).toBe(1);
  });
});

const spec = (over: Partial<ChartSpec> = {}): ChartSpec => ({
  kind: "bars",
  table: parseTable("Riyadh, 1200\nJeddah, 950\nDammam, 400"),
  title: "Visitors",
  source: "Our records, 2025",
  digits: "western",
  lang: "en",
  colours: chartColours(["#182040", "#5c2c78"], ["#ff7a45"]),
  ...over,
});

/** The x of each label's text, in the order the rows were typed. */
const labelXs = (svg: string, labels: string[]) => labels.map((l) => Number(new RegExp(`<text x="([\\d.]+)"[^>]*>${l}</text>`).exec(svg)?.[1]));

describe("numbers: the drawn chart", () => {
  it("draws bars from zero, with the source under them", () => {
    const svg = chartSvg(spec(), 1080, 1920, 10);
    expect(svg.startsWith("<svg")).toBe(true);
    expect(svg).toContain(">Visitors</text>");
    expect(svg).toContain(">Source: Our records, 2025</text>");
    expect(svg).toContain(">1,200</text>");
    expect((svg.match(/<rect x=/g) ?? []).length).toBeGreaterThanOrEqual(3);
    expect(svg).not.toMatch(/perspective|skew|3d/i);
  });

  it("puts the first row on the right in Arabic, with Arabic digits when asked", () => {
    const table = parseTable("الرياض، ١٢٠٠\nجدة، ٩٥٠\nالدمام، ٤٠٠");
    const en = labelXs(chartSvg(spec({ table }), 1080, 1920, 10), ["الرياض", "جدة", "الدمام"]);
    const ar = labelXs(chartSvg(spec({ table, lang: "ar", digits: "arabic" }), 1080, 1920, 10), ["الرياض", "جدة", "الدمام"]);
    expect(en[0]).toBeLessThan(en[2]);
    expect(ar[0]).toBeGreaterThan(ar[1]);
    expect(ar[1]).toBeGreaterThan(ar[2]);
    expect(chartSvg(spec({ table, lang: "ar", digits: "arabic" }), 1080, 1920, 10)).toContain(">١٬٢٠٠</text>");
  });

  it("escapes words so a label can't break the picture", () => {
    const svg = chartSvg(spec({ table: parseTable("<b>&, 5\nok, 3"), title: 'a "quote"' }), 1080, 1080, 10);
    expect(svg).toContain("&lt;b&gt;&amp;");
    expect(svg).toContain("a &quot;quote&quot;");
  });

  it("grows: bars start empty and the big number counts up", () => {
    const start = chartSvg(spec(), 1080, 1920, 0);
    expect(start).not.toContain(">1,200</text>");
    const big = spec({ kind: "big", table: parseTable("Members, 2500") });
    expect(chartSvg(big, 1080, 1920, 0)).toContain(">0</text>");
    expect(chartSvg(big, 1080, 1920, 0.5)).not.toContain(">2,500</text>");
    expect(chartSvg(big, 1080, 1920, 5)).toContain(">2,500</text>");
  });

  it("draws a ring with each slice's share, and a line", () => {
    const pie = chartSvg(spec({ kind: "pie", table: parseTable("Yes, 60\nNo, 40") }), 1920, 1080, 10);
    expect(pie).toContain("60%");
    expect(pie).toContain("40%");
    const line = chartSvg(spec({ kind: "line", table: parseTable("Jan, 1\nFeb, 3\nMar, 2") }), 1920, 1080, 10);
    expect(line).toContain("<polyline");
  });

  it("makes frames for the motion only, and one scene per big number", () => {
    const frames = chartFrames(spec(), 540, 960);
    expect(frames.length).toBe(Math.ceil(1.8 * 30) + 1);
    expect(frames[0]).not.toBe(frames.at(-1));
    expect(chartScenes(spec({ kind: "big" })).map((s) => s.row)).toEqual([0, 1, 2]);
    expect(chartScenes(spec()).length).toBe(1);
  });

  it("picks bar colours that read on the background", () => {
    const dark = chartColours(["#101018", "#202030"], []);
    expect(dark.ink).toBe("#ffffff");
    for (const c of dark.series.slice(0, 2)) expect(contrast(c, "#101018")).toBeGreaterThanOrEqual(2);
    const light = chartColours(["#ffffff", "#eceff4"], ["#ffff00"]);
    expect(light.series).not.toContain("#ffff00");
    expect(light.ink).toBe("#1b1d24");
  });
});

describe("numbers as scenes, for a new video, B-roll and an ad", () => {
  const look = looksFor("chart", ["#ff7a45"])[0];
  it("is a scene per chart, drawn on the device", () => {
    const plan = chartPlan({ lang: "en", place: NEW_VIDEO, chart: spec(), look });
    expect(plan.scenes.length).toBe(1);
    expect(plan.scenes[0].draw?.kind).toBe("chart");
    expect(plan.titles).toEqual([]);
    expect(chartPlan({ lang: "en", place: NEW_VIDEO, chart: spec({ kind: "big" }), look, seconds: 3 }).scenes.map((s) => s.seconds)).toEqual([3, 3, 3]);
  });
  it("fits a picked stretch as B-roll, and its icon moves with it", () => {
    const plan = withIcons(chartPlan({ lang: "en", place: NEW_VIDEO, chart: spec(), look, seconds: 6 }), [sceneIcon("heart", "draw", "#ffffff", 6, false)]);
    const fitted = brollFit(plan, brollPlace("top", 0, [2, 5], 6), true);
    expect(planSeconds(fitted)).toBe(3);
    expect(fitted.stickers?.[0].seconds).toBe(3);
    expect(fitted.place.mode).toBe("overlay");
  });
  it("is offered as an answer, with less used ones folded away", () => {
    expect(HAVES).toContain("numbers");
    expect(HAVES.length).toBeLessThanOrEqual(6);
    expect(MORE_HAVES).toEqual(["audio", "whiteboard"]);
    expect(KINDS.numbers).toEqual(["chart"]);
    expect(KINDS.whiteboard).toEqual(["whiteboard"]);
    expect(sceneErrorKey("draw")).toBe("nfErrDraw");
  });
});

describe("moving icons", () => {
  it("finds icons by English or Arabic words, best first", () => {
    expect(searchIcons("heart")[0]).toBe("heart");
    expect(searchIcons("قلب")).toContain("heart");
    expect(searchIcons("فلوس")).toContain("cash");
    expect(searchIcons("الوقت")).toContain("clock");
    expect(searchIcons("money").length).toBeGreaterThan(1);
    expect(searchIcons("arrow right")[0]).toBe("arrow-right");
    expect(searchIcons("zzzqqq")).toEqual([]);
    expect(searchIcons("").slice(0, 3)).toEqual(FIRST_ICONS.slice(0, 3));
    expect(searchIcons("", 5).length).toBe(5);
  });

  it("has every icon built into the engine, with words in both languages", () => {
    const files = readdirSync(resolve(import.meta.dirname, "../../../../crates/qassa-engine/assets/icons")).filter((f) => f.endsWith(".svg")).map((f) => f.replace(/\.svg$/, ""));
    expect(new Set(files)).toEqual(new Set(ICON_SET.map((i) => i.name)));
    for (const i of ICON_SET) {
      expect(i.words.some((w) => /[a-z]/.test(w)), i.name).toBe(true);
      expect(i.words.some((w) => /[؀-ۿ]/.test(w)), i.name).toBe(true);
    }
    for (const n of FIRST_ICONS) expect(iconDef(n), n).toBeDefined();
  });

  it("names, moves and colours icons", () => {
    expect(iconSticker("heart")).toBe("icon-heart");
    expect(iconOf("icon-heart")).toBe("heart");
    expect(iconOf("1f525")).toBeNull();
    expect(motionAnimate("pop")).toBeUndefined();
    expect(motionAnimate("draw")).toBe("draw");
    expect(iconColour(["#ff7a45"], "#101018")).toBe("#ff7a45");
    expect(iconColour(["#fbfbf8"], "#fbfbf8")).toBe("#1d2433");
    expect(iconColour([], "#101018")).toBe("#ffffff");
    expect(sceneIcon("star", "bounce", "#fff", 4, true)).toMatchObject({ x: 0.16, animate: "bounce", seconds: 4 });
  });
});

const square: Stroke = [[0.2, 0.2], [0.8, 0.2], [0.8, 0.8], [0.2, 0.8], [0.2, 0.2]];
const dash = (x: number, y: number): Stroke => [[x, y], [x + 0.1, y]];

describe("moving icons: names and outlines", () => {
  it("names icons in the app's language, and outlines them in the opposite lightness", () => {
    expect(iconLabel("rocket", "en")).toBe("rocket");
    expect(iconLabel("arrow-right", "en")).toBe("arrow right");
    expect(iconLabel("arrow-right", "ar")).toBe("سهم");
    expect(ICON_SET.every((i) => /[\u0600-\u06ff]/.test(iconLabel(i.name, "ar")))).toBe(true);
    expect(outlineFor("#ffffff")).toBe("#10131a");
    expect(outlineFor("#1d2433")).toBe("#ffffff");
  });
});

describe("whiteboard: drawing order and timing", () => {
  it("draws from the top corner where reading starts, each next line the nearest", () => {
    const strokes = [dash(0.8, 0.9), dash(0.05, 0.05), dash(0.5, 0.5), dash(0.85, 0.05)];
    const en = orderStrokes(strokes);
    expect(en[0][0]).toEqual([0.05, 0.05]);
    // Each next line is the nearest to where the pen stopped.
    expect(en.map((s) => s[0][1])).toEqual([0.05, 0.5, 0.9, 0.05]);
    const ar = orderStrokes(strokes, true);
    // Drawn from its right end in Arabic.
    expect(ar[0]).toEqual([[0.95, 0.05], [0.85, 0.05]]);
    // Nothing lost, short scraps left out.
    expect(orderStrokes([...strokes, [[0.1, 0.1]]]).length).toBe(4);
  });

  it("draws at an even pen speed with short lifts, done before the end", () => {
    const timed = boardTiming([square, dash(0.1, 0.9)], 10);
    expect(timed[0].start).toBeGreaterThan(0);
    expect(timed[0].end).toBeLessThan(timed[1].start);
    const speed0 = strokeLength(square) / (timed[0].end - timed[0].start);
    const speed1 = strokeLength(dash(0, 0)) / (timed[1].end - timed[1].start);
    expect(speed0).toBeCloseTo(speed1, 2);
    expect(timed[1].end).toBeLessThanOrEqual(10 * 0.88 + 1e-9);
    expect(timeStrokes([], 0, 5)).toEqual([]);
  });

  it("keeps pace with the voice: each part said draws its share", () => {
    const strokes = Array.from({ length: 10 }, (_, i) => dash(i / 10, 0.5));
    const parts = voiceParts(["One two three", "four"], [3, 1], 0.5);
    expect(parts).toEqual([{ start: 0, end: 3, words: 3 }, { start: 3.5, end: 4.5, words: 1 }]);
    const timed = boardTiming(strokes, 5, parts);
    expect(timed.length).toBe(10);
    const during = (a: number, b: number) => timed.filter((s) => s.start >= a - 1e-6 && s.end <= b + 1e-6).length;
    expect(during(0, 3)).toBeGreaterThanOrEqual(7);
    expect(during(3.5, 4.5)).toBeGreaterThanOrEqual(2);
    expect(timed.every((s, i) => i === 0 || s.start >= timed[i - 1].start)).toBe(true);
  });

  it("knows where the pen is, and cuts lines part way", () => {
    const timed = timeStrokes([dash(0, 0), dash(0.5, 0.5)], 0, 2);
    expect(penAt(timed, timed[0].start + (timed[0].end - timed[0].start) / 2)?.[0]).toBeCloseTo(0.05, 3);
    expect(penAt(timed, 5)).toBeNull();
    expect(partOf(square, 0.25)).toEqual([[0.2, 0.2], [0.8, 0.2]]);
    expect(partOf(square, 0)).toEqual([[0.2, 0.2]]);
  });

  it("boards, boxes and previews", () => {
    const looks = boardLooks(["#123456"]);
    expect(looks.map((l) => l.id)).toEqual(["white", "chalk", "paper"]);
    expect(looks[2].ink).toBe("#123456");
    const box = boardBox({ w: 1080, h: 1920 }, 4 / 3);
    expect(box.w).toBeCloseTo(0.84, 2);
    expect(box.y + box.h).toBeLessThan(0.9);
    const wide = boardBox({ w: 1920, h: 1080 }, 1);
    expect(wide.h).toBeLessThanOrEqual(0.78 + 1e-9);
    const svg = boardSvg(boardTiming([square], 4), 4, looks[0], { w: 1080, h: 1920 }, box);
    expect(svg).toContain("<polyline");
    expect(boardSeconds([square], "en")).toBeGreaterThanOrEqual(6);
  });

  it("as scenes: one drawn scene with its voice parts, captions only on a new video", () => {
    const look = boardLooks([])[0];
    const voices = [{ path: "/v/1.wav", seconds: 2 }, { path: "/v/2.wav", seconds: 1 }];
    const plan = boardPlan({ lang: "en", place: NEW_VIDEO, strokes: [square], look, box: { x: 0, y: 0, w: 1, h: 1 }, pen: true, photo: null, lines: ["a b", "c"], voices, seconds: 8 });
    expect(plan.scenes.length).toBe(1);
    expect(plan.scenes[0].seconds).toBeCloseTo(3.9, 5);
    expect(plan.audio.map((a) => a.start)).toEqual([0, 2.3]);
    expect(plan.captions?.place).toBe("bottom");
    const d = plan.scenes[0].draw;
    expect(d?.kind === "board" && d.parts.length).toBe(2);
    const broll = boardPlan({ lang: "en", place: brollPlace("instead", 1, null, 0), strokes: [square], look, box: { x: 0, y: 0, w: 1, h: 1 }, pen: false, photo: null, seconds: 6 });
    expect(broll.captions).toBeNull();
    expect(broll.scenes[0].seconds).toBe(6);
    expect(fitPlan(broll, 3).scenes[0].seconds).toBe(3);
  });
});
