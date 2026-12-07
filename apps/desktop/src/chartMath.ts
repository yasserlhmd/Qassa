// Numbers to charts: a small table typed, pasted or read from a CSV file,
// drawn as bars, a line, a ring (pie) or one big number counting up. Charts
// are honest: bars always start at zero, nothing is drawn in 3D, and where
// the numbers come from is written under them. Each frame of the moving
// chart is an SVG made here; the device turns the frames into a short video
// (see drawing.rs), so what is previewed is what is made. Pure helpers only.
import type { AdLang } from "./adsMath";

export type ChartKind = "bars" | "line" | "pie" | "big";
export const CHART_KINDS: ChartKind[] = ["bars", "line", "pie", "big"];
export type ChartDigits = "western" | "arabic";

/** How the numbers were written: "$" before, " SAR" or "%" after, and their decimals. */
export interface Unit { before: string; after: string; decimals: number }
export interface ChartRow { label: string; values: number[] }
export interface ChartTable {
  /** A line with no numbers on top: the chart's title. */
  title: string;
  /** The names of the numbers' columns, when a heading row gave them. */
  series: string[];
  rows: ChartRow[];
  unit: Unit;
  /** Lines (counted from 1) that had a name but no number that could be read. */
  unread: number[];
}

/** The most rows one chart shows (more would be too small to read). */
export const MAX_ROWS = 12;
/** The most columns of numbers: one, or two to compare. */
export const MAX_SERIES = 2;

// ---- Reading numbers ----

const EASTERN = /[٠-٩۰-۹]/g;
/** Arabic-Indic (and Persian) digits as 0-9, the Arabic decimal and thousands marks as "." and ",". */
export function westernDigits(text: string): string {
  return text
    .replace(EASTERN, (d) => String((d.charCodeAt(0) - (d >= "۰" ? 0x6f0 : 0x660)) % 10))
    .replace(/٫/g, ".")
    .replace(/٬/g, ",");
}

export interface ReadNumber { value: number; before: string; after: string; decimals: number }

// Words before the number may hold a dot ("ر.س 300"), but not one that starts the number (".5").
const NUMBER = /^((?:[^\d\-−+.]|\.(?!\d))*?)\s*([-−+]?)\s*(\d[\d,.\s]*|\.\d+)\s*(.*?)$/;
/** The digits as a plain number: "1,200" and "1 200" are 1200, "12,5" is
 * 12.5, and "1.234,56" or "1.234.567" are written the European way. */
function plainDigits(digits: string): string | null {
  let plain = digits.replace(/\s/g, "").replace(/[.,]$/, "");
  if (/^\d{1,3}(\.\d{3})+,\d+$/.test(plain) || /^\d{1,3}(\.\d{3}){2,}$/.test(plain)) plain = plain.replace(/\./g, "").replace(",", ".");
  else if (/^\d+,\d{1,2}$/.test(plain)) plain = plain.replace(",", ".");
  else plain = plain.replace(/,/g, "");
  return /^(\d+(\.\d+)?|\.\d+)$/.test(plain) ? plain : null;
}
/** A number as people write it: "1,200", "$1,200", "45%", "١٢٫٥", "1200 SAR",
 * "ر.س 300", "-3.5", "(1,200)" for a loss, "€1.234,56". Null when there is no number. */
export function readNumber(raw: string): ReadNumber | null {
  let text = westernDigits(raw.trim()).replace(/٪/g, "%").replace(/[‎‏؜]/g, "");
  // Accounting: a number in brackets is below zero.
  const bracket = /^\(\s*([^()]*?)\s*\)$/.exec(text);
  if (bracket) text = bracket[1];
  const m = NUMBER.exec(text);
  if (!m) return null;
  const [, before, sign0, digits, after] = m;
  if (bracket && sign0) return null;
  const sign = bracket ? "-" : sign0;
  const plain = plainDigits(digits);
  if (plain === null) return null;
  const value = Number(plain);
  // Words after the number are its unit only when short ("SAR", "%", "kg"), not a sentence.
  const unitAfter = after.trim();
  if (unitAfter.length > 12 || /\d/.test(unitAfter)) return null;
  const decimals = (plain.split(".")[1] ?? "").length;
  return { value: sign === "-" || sign === "−" ? -value : value, before: before.trim(), after: unitAfter, decimals: Math.min(decimals, 3) };
}

/** A number with its thousands grouped by commas: "1,200", "12,500,000". */
const GROUPED = /(?<![\d.])[-−+]?\d{1,3}(?:,\d{3})+(?:\.\d+)?(?![\d,])/g;

/** A line's cells: tabs (pasted from a spreadsheet), semicolons, bars or
 * colons, a comma and a space or an Arabic comma; else a plain comma; else
 * the words, then the number at the end ("Riyadh 1200"). */
export function splitCells(line: string, joinThousands = true): string[] {
  const trimmed = line.trim();
  for (const sep of [/\t/, /\s*;\s*/, /\s*\|\s*/, /\s*:\s+|\s*:\s*(?=[-−+]?\d|[٠-٩])/, /\s*،\s*|,\s+/]) {
    const parts = trimmed.split(sep).map((c) => c.trim());
    if (parts.length > 1) return parts.filter((c, i) => c || i > 0);
  }
  // Plain commas split cells, but not the ones grouping thousands ("Riyadh,1,200" is one number).
  // (Unless a heading row named two columns of numbers: then "Jan,100,200" is two.)
  const kept = !joinThousands ? trimmed : trimmed.replace(GROUPED, (n) => n.replace(/,/g, "\uE000"));
  if (/^[^,]+,[^,]+(,[^,]+)?$/.test(kept)) return kept.split(",").map((c) => c.replace(/\uE000/g, ",").trim());
  const m = /^(.*?[^\d(])\s+([-−+(]?[\d٠-٩۰-۹$€£%.,٫٬]+\)?\s*\S{0,6})$/.exec(trimmed);
  return m ? [m[1].trim(), m[2].trim()] : [trimmed];
}

/** CSV cells, quotes and all ("a, b", "say ""hi"""). */
export function csvCells(line: string): string[] {
  const out: string[] = [];
  let cell = "";
  let quoted = false;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (quoted) {
      if (c === '"' && line[i + 1] === '"') {
        cell += '"';
        i++;
      } else if (c === '"') quoted = false;
      else cell += c;
    } else if (c === '"') quoted = true;
    else if (c === "," || c === ";" || c === "\t") {
      out.push(cell.trim());
      cell = "";
    } else cell += c;
  }
  out.push(cell.trim());
  return out;
}

/** The table in what was typed, pasted or read from a CSV file. */
export function parseTable(text: string, csv = false): ChartTable {
  const lines = text.replace(/^\ufeff/, "").split(/\r?\n/);
  const table: ChartTable = { title: "", series: [], rows: [], unit: { before: "", after: "", decimals: 0 }, unread: [] };
  const units: ReadNumber[] = [];
  let seenRow = false;
  lines.forEach((line, i) => {
    if (!line.trim()) return;
    const cells = (csv ? csvCells(line) : splitCells(line, table.series.length < 2)).slice(0, 1 + MAX_SERIES);
    const numbers = cells.slice(1).map(readNumber);
    const read = numbers.filter((n): n is ReadNumber => n !== null);
    // A heading row of years ("Month, 2024, 2025") names the columns.
    const years = !seenRow && cells.length > 1 && cells.slice(1).every((c) => /^(19|20)\d\d$/.test(westernDigits(c.trim())));
    if (years && table.series.length === 0) {
      table.series = cells.slice(1);
      return;
    }
    if (cells.length === 1 || read.length === 0) {
      // No numbers: a title on top, a heading row naming the columns, or a line that could not be read.
      if (!seenRow && cells.length === 1 && !table.title && !readNumber(cells[0])) table.title = cells[0];
      else if (!seenRow && cells.length > 1 && table.series.length === 0) table.series = cells.slice(1);
      else if (cells[0]) table.unread.push(i + 1);
      return;
    }
    seenRow = true;
    if (table.rows.length >= MAX_ROWS) return;
    // A cell left empty in the second column counts as missing, not as zero.
    const values = numbers.map((n) => (n ? n.value : NaN));
    while (values.length > 1 && Number.isNaN(values[values.length - 1])) values.pop();
    table.rows.push({ label: cells[0], values });
    units.push(...read);
  });
  const width = Math.max(1, ...table.rows.map((r) => r.values.length));
  table.rows = table.rows.map((r) => ({ ...r, values: Array.from({ length: width }, (_, k) => r.values[k] ?? NaN) }));
  table.series = table.series.slice(0, width);
  table.unit = commonUnit(units);
  return table;
}

/** Rows over the limit, so the panel can say they were left out. */
export function rowsLeftOut(text: string, csv = false): number {
  let n = 0;
  for (const line of text.split(/\r?\n/)) {
    const cells = csv ? csvCells(line) : splitCells(line);
    if (cells.length > 1 && cells.slice(1).some((c) => readNumber(c))) n++;
  }
  return Math.max(0, n - MAX_ROWS);
}

/** The unit most numbers were written with, and the most decimals used. */
export function commonUnit(numbers: ReadNumber[]): Unit {
  const most = (pick: (n: ReadNumber) => string) => {
    const counts = new Map<string, number>();
    for (const n of numbers) counts.set(pick(n), (counts.get(pick(n)) ?? 0) + 1);
    let best = "";
    let top = 0;
    for (const [k, v] of counts) if (v > top) [best, top] = [k, v];
    return best;
  };
  return { before: most((n) => n.before), after: most((n) => n.after), decimals: Math.min(2, Math.max(0, ...numbers.map((n) => n.decimals))) };
}

/** Why a table can't become this chart, as a words key (null: it can). */
export function chartProblem(table: ChartTable, kind: ChartKind): "chartNoRows" | "chartPieNegative" | "chartPieOne" | "chartLineTwo" | null {
  const values = table.rows.flatMap((r) => r.values.slice(0, 1)).filter(Number.isFinite);
  if (values.length === 0) return "chartNoRows";
  if (kind === "pie") {
    if (values.some((v) => v < 0)) return "chartPieNegative";
    if (values.filter((v) => v > 0).length < 2) return "chartPieOne";
  }
  if (kind === "line" && table.rows.length < 2) return "chartLineTwo";
  return null;
}

// ---- Writing numbers ----

const AR_DIGITS = "٠١٢٣٤٥٦٧٨٩";
/** 0-9 as ٠-٩. */
export const toArabicDigits = (s: string) => s.replace(/\d/g, (d) => AR_DIGITS[Number(d)]);

/** A number for the screen: grouped thousands, the decimals asked for, its
 * unit where it was written, in the digits asked for ("١٬٢٠٠ ر.س", "45%"). */
export function formatNumber(value: number, unit: Unit, digits: ChartDigits, decimals = unit.decimals): string {
  const fixed = Math.abs(value).toFixed(decimals);
  const [whole, frac] = fixed.split(".");
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const arabic = digits === "arabic";
  let n = frac ? `${grouped}.${frac}` : grouped;
  if (arabic) n = toArabicDigits(n.replace(/,/g, "٬").replace(/\./g, "٫"));
  const negative = value < 0 && Number(fixed) !== 0;
  const sign = negative ? (arabic ? "؜-" : "−") : "";
  const after = unit.after === "%" ? (arabic ? "٪" : "%") : unit.after ? ` ${unit.after}` : "";
  const before = unit.before ? (/^[\p{L}.]+$/u.test(unit.before) && unit.before.length > 1 ? `${unit.before} ` : unit.before) : "";
  return `${sign}${before}${n}${after}`;
}

/** Share of the whole, "34%" or "٣٤٪", whole numbers adding up to 100. */
export function shares(numbers: number[]): number[] {
  const values = numbers.map((v) => (Number.isFinite(v) ? v : 0));
  const total = values.reduce((a, b) => a + Math.max(0, b), 0);
  if (total <= 0) return values.map(() => 0);
  const raw = values.map((v) => (Math.max(0, v) / total) * 100);
  const floor = raw.map(Math.floor);
  let left = 100 - floor.reduce((a, b) => a + b, 0);
  // Largest remainders get the leftover points, so the shares add up to 100.
  const order = raw.map((r, i) => [r - Math.floor(r), i] as const).sort((a, b) => b[0] - a[0]);
  for (const [, i] of order) {
    if (left <= 0) break;
    floor[i]++;
    left--;
  }
  return floor;
}

// ---- Scales ----

/** A round step near `raw`: 1, 2, 2.5 or 5 times a power of ten. */
export function niceStep(raw: number): number {
  if (!(raw > 0) || !Number.isFinite(raw)) return 1;
  const p = 10 ** Math.floor(Math.log10(raw));
  const f = raw / p;
  const k = f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10;
  return k * p;
}

export interface Scale { min: number; max: number; step: number; ticks: number[] }

/** The value axis: round numbers around the data, about `count` steps.
 * `zero` keeps zero on the axis (bars always: a bar's length is its value). */
export function scaleFor(values: number[], zero: boolean, count = 4): Scale {
  const finite = values.filter(Number.isFinite);
  let lo = finite.length ? Math.min(...finite) : 0;
  let hi = finite.length ? Math.max(...finite) : 1;
  if (zero) {
    lo = Math.min(0, lo);
    hi = Math.max(0, hi);
  }
  if (hi === lo) {
    hi = lo === 0 ? 1 : hi + Math.abs(hi) * 0.5;
    if (!zero) lo -= Math.abs(lo) * 0.5;
  }
  const step = niceStep((hi - lo) / count);
  const min = Math.floor(lo / step + 1e-9) * step;
  const max = Math.ceil(hi / step - 1e-9) * step;
  const ticks: number[] = [];
  for (let v = min; v <= max + step / 2; v += step) ticks.push(Math.round(v / step) * step);
  return { min, max, step, ticks };
}

/** Whether a line chart's axis starts at zero: yes unless every value sits
 * far from it (a line's shape, not its length, carries the meaning; the
 * axis is labelled either way). */
export const lineFromZero = (values: number[]) => {
  const v = values.filter(Number.isFinite);
  if (v.length === 0) return true;
  const lo = Math.min(...v);
  const hi = Math.max(...v);
  return lo <= 0 || hi <= 0 || lo < hi * 0.5;
};

/** Where `v` falls between `a` (0) and `b` (1). */
const part = (v: number, a: number, b: number) => (b === a ? 0 : (v - a) / (b - a));

/** Places along the category axis, in reading order: left to right, or
 * right to left in Arabic (the first row on the right). */
export function slots(n: number, x0: number, x1: number, rtl: boolean): number[] {
  if (n <= 0) return [];
  const w = (x1 - x0) / n;
  return Array.from({ length: n }, (_, i) => (rtl ? x1 - w * (i + 0.5) : x0 + w * (i + 0.5)));
}

// ---- Motion ----

export const ease = (t: number) => 1 - (1 - Math.min(1, Math.max(0, t))) ** 3;
/** Seconds the chart takes to draw itself; then it stays. */
export const CHART_MOTION = 1.6;
export const BIG_MOTION = 1.4;
export const CHART_FPS = 30;

/** How far bar `i` of `n` has grown at `t` (0 to 1): each starts a little after the one before. */
export function barGrowth(i: number, n: number, t: number): number {
  const stagger = n > 1 ? Math.min(0.08, 0.5 / n) : 0;
  const run = Math.max(0.2, 1 - stagger * (n - 1));
  return ease((t - i * stagger) / run);
}

// ---- Drawing ----

export interface ChartColours { back: [string, string]; ink: string; soft: string; series: string[] }
export interface ChartSpec {
  kind: ChartKind;
  table: ChartTable;
  /** The title shown above (typed, else the table's own). */
  title: string;
  /** Where the numbers are from, shown under the chart. */
  source: string;
  digits: ChartDigits;
  lang: AdLang;
  colours: ChartColours;
  /** Which row a big number shows. */
  row?: number;
}

/** Colours for a chart on a background: light words on dark, dark on light;
 * the brand's colours first for the bars, lines and slices. */
export function chartColours(back: [string, string], brand: string[]): ChartColours {
  const dark = luminance(back[0]) + luminance(back[1]) < 0.9;
  const own = brand.filter((c) => /^#[0-9a-fA-F]{6}$/.test(c));
  const base = dark ? ["#ffb547", "#6fd3ff", "#ff7a9c", "#9cf28a", "#c7a6ff", "#ffe16b"] : ["#e2652d", "#2a7ab8", "#b8336a", "#3c8d3f", "#6d4bb3", "#b08900"];
  const series = [...new Set([...own, ...base])].filter((c) => contrast(c, back[0]) >= 2 && contrast(c, back[1]) >= 2);
  return { back, ink: dark ? "#ffffff" : "#1b1d24", soft: dark ? "rgba(255,255,255,0.28)" : "rgba(27,29,36,0.22)", series: series.length >= 2 ? series : base };
}

function luminance(hex: string): number {
  if (!/^#[0-9a-fA-F]{6}$/.test(hex)) return 0;
  const n = parseInt(hex.slice(1), 16);
  const ch = (s: number) => {
    const c = ((n >> s) & 255) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0);
}
/** WCAG contrast between two colours. */
export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

/** Words safe inside SVG. */
export const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const f1 = (n: number) => (Math.round(n * 10) / 10).toString();
/** An opacity attribute, left out when whole. */
const opacity = (o: number | undefined) => (o === undefined || o >= 1 ? "" : ` opacity="${Math.max(0, Math.round(o * 100) / 100)}"`);

/** "Source: …" in the chart's language. */
export const sourceLine = (source: string, lang: AdLang) => (source.trim() ? (lang === "ar" ? `المصدر: ${source.trim()}` : `Source: ${source.trim()}`) : "");

/** A label cut to fit (whole characters, with an ellipsis). */
export function fit(label: string, most: number): string {
  const chars = Array.from(label);
  return chars.length > most ? `${chars.slice(0, Math.max(1, most - 1)).join("").trim()}…` : label;
}

/** The most characters a chart's source may have (it always fits on two lines). */
export const MAX_SOURCE = 96;

/** Words on lines of at most `most` characters (a longer word is split). */
export function wrapWords(words: string, most: number): string[] {
  const lines: string[] = [];
  let line = "";
  for (const word of words.trim().split(/\s+/)) {
    let rest = Array.from(word);
    while (rest.length > most) {
      if (line) lines.push(line);
      lines.push(rest.slice(0, most).join(""));
      line = "";
      rest = rest.slice(most);
    }
    const w = rest.join("");
    if (!w) continue;
    if (line && Array.from(line).length + 1 + rest.length > most) {
      lines.push(line);
      line = w;
    } else line = line ? `${line} ${w}` : w;
  }
  if (line) lines.push(line);
  return lines;
}

/** The chart at `t` seconds into its motion, as an SVG `w` by `h`. */
export function chartSvg(spec: ChartSpec, w: number, h: number, t: number): string {
  const s = Math.min(w, h);
  const rtl = spec.lang === "ar";
  const c = spec.colours;
  const font = Math.round(s * 0.034);
  const out: string[] = [];
  const text = (x: number, y: number, words: string, size: number, opts: { anchor?: "start" | "middle" | "end"; weight?: number; fill?: string; opacity?: number } = {}) =>
    out.push(`<text x="${f1(x)}" y="${f1(y)}" font-size="${size}" font-weight="${opts.weight ?? 600}" fill="${opts.fill ?? c.ink}" text-anchor="${opts.anchor ?? "middle"}"${opacity(opts.opacity)}>${esc(words)}</text>`);
  out.push(`<defs><linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c.back[0]}"/><stop offset="1" stop-color="${c.back[1]}"/></linearGradient></defs>`);
  out.push(`<rect width="${w}" height="${h}" fill="url(#bg)"/>`);
  const portrait = h > w * 1.2;
  const top = h * (portrait ? 0.2 : 0.14);
  const bottom = h * (portrait ? 0.72 : 0.8);
  const left = w * (portrait ? 0.08 : 0.1);
  const right = w * (portrait ? 0.92 : 0.9);
  const intro = ease(t / 0.35);
  if (spec.title) text(w / 2, top - s * 0.06, fit(spec.title, portrait ? 32 : 48), Math.round(s * 0.056), { weight: 700, opacity: intro });
  const source = sourceLine(spec.source, spec.lang);
  if (source) {
    // Shown whole, on two lines when long: a chart's source is never cut.
    const size = Math.round(s * 0.027);
    const lines = wrapWords(source, portrait ? 56 : 84);
    lines.forEach((line, j) => text(w / 2, h * (portrait ? 0.86 : 0.93) + (j - (lines.length - 1) / 2) * size * 1.3, line, size, { weight: 400, opacity: 0.85 * intro }));
  }
  const rows = spec.table.rows;
  const series = Math.max(1, ...rows.map((r) => r.values.length));
  const name = (k: number) => spec.table.series[k] ?? "";
  const legend = () => {
    if (series < 2) return;
    const y = bottom + s * (portrait ? 0.15 : 0.045);
    const names = [0, 1].map((k) => fit(name(k) || String(k + 1), 18));
    const gap = s * 0.3;
    names.forEach((n, k) => {
      const x = w / 2 + (k === 0 ? -1 : 1) * (rtl ? -1 : 1) * gap / 2;
      out.push(`<rect x="${f1(x - s * 0.1)}" y="${f1(y - font * 0.75)}" width="${f1(font * 0.8)}" height="${f1(font * 0.8)}" rx="${f1(font * 0.2)}" fill="${c.series[k]}"${opacity(intro)}/>`);
      text(x - s * 0.1 + font * 1.1, y, n, font, { anchor: "start", weight: 500, opacity: intro });
    });
  };
  const fmt = (v: number, decimals?: number) => formatNumber(v, spec.table.unit, spec.digits, decimals);

  if (spec.kind === "big") {
    const row = rows[Math.min(spec.row ?? 0, rows.length - 1)];
    const value = Number.isFinite(row?.values[0]) ? row.values[0] : 0;
    const p = ease(t / BIG_MOTION);
    const shown = fmt(value * p);
    const size = Math.round(s * Math.min(0.24, 1.5 / Math.max(4, Array.from(fmt(value)).length)));
    text(w / 2, h * 0.5, shown, size, { weight: 800, fill: c.series[0] });
    if (row?.label) text(w / 2, h * 0.5 + size * 0.75, fit(row.label, 36), Math.round(s * 0.05), { weight: 600, opacity: ease((t - 0.3) / 0.6) });
    return wrap(out, w, h, rtl);
  }

  if (spec.kind === "pie") {
    // A slice left empty is no slice (never "NaN%").
    const values = rows.map((r) => (Number.isFinite(r.values[0]) ? Math.max(0, r.values[0]) : 0));
    const pct = shares(values);
    const total = values.reduce((a, b) => a + b, 0);
    // Tall frames: the ring on top, its key under it. Wide ones: side by side.
    const cx = portrait ? w / 2 : rtl ? w * 0.66 : w * 0.34;
    const cy = portrait ? h * 0.4 : (top + bottom) / 2;
    const r = portrait ? (right - left) * 0.36 : Math.min(w * 0.26, (bottom - top) * 0.5);
    const hole = r * 0.56;
    const sweep = ease(t / CHART_MOTION) * Math.PI * 2;
    let at = 0;
    const point = (a: number, rad: number) => [cx + rad * Math.sin(a), cy - rad * Math.cos(a)];
    values.forEach((v, i) => {
      if (total <= 0 || v <= 0) return;
      const a0 = at;
      const a1 = at + (v / total) * Math.PI * 2;
      at = a1;
      const e = Math.min(a1, sweep);
      if (e <= a0) return;
      const colour = c.series[i % c.series.length];
      // A whole ring is drawn as a circle (an arc can't start and end at one point).
      if (e - a0 >= Math.PI * 2 - 1e-6) {
        out.push(`<circle cx="${f1(cx)}" cy="${f1(cy)}" r="${f1((r + hole) / 2)}" fill="none" stroke="${colour}" stroke-width="${f1(r - hole)}"/>`);
        return;
      }
      const large = e - a0 > Math.PI ? 1 : 0;
      const [x0, y0] = point(a0, r);
      const [x1, y1] = point(e, r);
      const [x2, y2] = point(e, hole);
      const [x3, y3] = point(a0, hole);
      out.push(`<path d="M${f1(x0)} ${f1(y0)}A${f1(r)} ${f1(r)} 0 ${large} 1 ${f1(x1)} ${f1(y1)}L${f1(x2)} ${f1(y2)}A${f1(hole)} ${f1(hole)} 0 ${large} 0 ${f1(x3)} ${f1(y3)}Z" fill="${colour}"/>`);
    });
    // Each slice's name and share, in reading order.
    const cols = portrait && rows.length > 4 ? 2 : 1;
    const perCol = Math.ceil(rows.length / cols);
    const step = font * 1.6;
    const keyW = portrait ? (cols === 1 ? w * 0.44 : (right - left) / cols) : w * 0.4;
    const keyX0 = portrait ? (cols === 1 ? w / 2 - keyW / 2 : left) : rtl ? w * 0.08 : w * 0.56;
    const keyY0 = portrait ? cy + r + s * 0.1 : cy - ((perCol - 1) / 2) * step;
    rows.forEach((row, i) => {
      const col = Math.floor(i / perCol);
      const line = i % perCol;
      const x = rtl ? keyX0 + keyW * (cols - col) : keyX0 + keyW * col;
      const y = keyY0 + line * step;
      const shown = ease((t - CHART_MOTION * 0.5 - i * 0.05) / 0.5);
      const sw = font * 0.8;
      out.push(`<rect x="${f1(rtl ? x - sw : x)}" y="${f1(y - sw)}" width="${f1(sw)}" height="${f1(sw)}" rx="${f1(sw / 4)}" fill="${c.series[i % c.series.length]}"${opacity(shown)}/>`);
      const words = `${fit(row.label, 18)}  ${formatNumber(pct[i], { before: "", after: "%", decimals: 0 }, spec.digits)}`;
      text(rtl ? x - sw * 1.6 : x + sw * 1.6, y, words, font, { anchor: rtl ? "end" : "start", weight: 500, opacity: shown });
    });
    return wrap(out, w, h, rtl);
  }

  // Bars and lines share the value axis.
  const all = rows.flatMap((r) => r.values).filter(Number.isFinite);
  const scale = scaleFor(all, spec.kind === "bars" || lineFromZero(all));
  const labelW = font * 4.2;
  const plotL = rtl ? left : left + labelW;
  const plotR = rtl ? right - labelW : right;
  const plotT = top + s * 0.04;
  const plotB = bottom - font * 2.2;
  const yOf = (v: number) => plotB - part(v, scale.min, scale.max) * (plotB - plotT);
  for (const tick of scale.ticks) {
    const y = yOf(tick);
    out.push(`<line x1="${f1(plotL)}" y1="${f1(y)}" x2="${f1(plotR)}" y2="${f1(y)}" stroke="${tick === 0 ? c.ink : c.soft}" stroke-width="${tick === 0 ? 3 : 1.5}"${opacity(intro)}/>`);
    text(rtl ? plotR + font * 0.5 : plotL - font * 0.5, y + font * 0.35, fmt(tick, tick % 1 === 0 ? 0 : Math.min(2, Math.max(spec.table.unit.decimals, 1))), Math.round(font * 0.85), { anchor: rtl ? "start" : "end", weight: 400, opacity: 0.9 * intro });
  }
  const xs = slots(rows.length, plotL, plotR, rtl);
  const slotW = (plotR - plotL) / Math.max(1, rows.length);
  const most = Math.max(4, Math.floor(slotW / (font * 0.55)));
  rows.forEach((row, i) => text(xs[i], plotB + font * 1.5, fit(row.label, most), Math.round(font * (rows.length > 8 ? 0.8 : 1)), { weight: 500, opacity: intro }));

  if (spec.kind === "bars") {
    const group = slotW * 0.7;
    const barW = group / series;
    const zero = yOf(0);
    rows.forEach((row, i) => {
      const g = barGrowth(i, rows.length, t / CHART_MOTION);
      row.values.forEach((v, k) => {
        if (!Number.isFinite(v)) return;
        // In Arabic the second column's bar sits to the left of the first.
        const x = xs[i] - group / 2 + barW * (rtl ? series - 1 - k : k);
        const y1 = yOf(v * g);
        const [y, hh] = y1 < zero ? [y1, zero - y1] : [zero, y1 - zero];
        if (hh > 0.5) out.push(`<rect x="${f1(x + barW * 0.06)}" y="${f1(y)}" width="${f1(barW * 0.88)}" height="${f1(hh)}" rx="${f1(Math.min(barW * 0.12, hh / 2))}" fill="${c.series[k]}"/>`);
        const shown = ease((g - 0.55) / 0.45);
        if (shown > 0 && (series === 1 || rows.length <= 6)) {
          const size = Math.round(font * (series > 1 || rows.length > 6 ? 0.72 : 0.9));
          text(x + barW / 2, v >= 0 ? y1 - font * 0.45 : y1 + size * 1.1, fmt(v * g), size, { weight: 700, opacity: shown });
        }
      });
    });
    legend();
    return wrap(out, w, h, rtl);
  }

  // A line drawn across, point by point, in reading order. A missing
  // value breaks the line: nothing is drawn where there is no number.
  const reach = ease(t / CHART_MOTION) * Math.max(0, rows.length - 1);
  for (let k = 0; k < series; k++) {
    const colour = c.series[k];
    const vs = rows.map((r) => r.values[k]);
    const runs: [number, number][][] = [];
    let run: [number, number][] = [];
    for (let i = 0; i < rows.length && i <= reach + 1e-6; i++) {
      if (!Number.isFinite(vs[i])) {
        if (run.length) runs.push(run);
        run = [];
        continue;
      }
      run.push([xs[i], yOf(vs[i])]);
      const frac = reach - i;
      if (frac > 0 && frac < 1 && Number.isFinite(vs[i + 1])) run.push([xs[i] + (xs[i + 1] - xs[i]) * frac, yOf(vs[i]) + (yOf(vs[i + 1]) - yOf(vs[i])) * frac]);
    }
    if (run.length) runs.push(run);
    for (const pts of runs.filter((r) => r.length > 1)) {
      out.push(`<polyline points="${pts.map(([x, y]) => `${f1(x)},${f1(y)}`).join(" ")}" fill="none" stroke="${colour}" stroke-width="${f1(s * 0.009)}" stroke-linejoin="round" stroke-linecap="round"/>`);
    }
    vs.forEach((v, i) => {
      if (!Number.isFinite(v) || i > reach + 1e-6) return;
      const [x, y] = [xs[i], yOf(v)];
      out.push(`<circle cx="${f1(x)}" cy="${f1(y)}" r="${f1(s * 0.011)}" fill="${colour}"/>`);
      if (series === 1 && rows.length <= 8) text(x, y - font * 0.7, fmt(v), Math.round(font * 0.8), { weight: 700, opacity: ease((reach - i + 0.3) / 0.6) });
    });
  }
  legend();
  return wrap(out, w, h, rtl);
}

/** The whole picture. Anchors stay physical (no SVG direction): Arabic
 * words are still shaped and ordered right to left within each label. */
function wrap(parts: string[], w: number, h: number, _rtl: boolean): string {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" font-family="Cairo, 'Noto Sans Arabic', sans-serif">${parts.join("")}</svg>`;
}

/** How long the chart moves before it stays still. */
export const chartMotion = (kind: ChartKind) => (kind === "big" ? BIG_MOTION : CHART_MOTION + 0.2);

/** Every frame of the chart's motion (then the last one stays). */
export function chartFrames(spec: ChartSpec, w: number, h: number, fps = CHART_FPS): string[] {
  const n = Math.ceil(chartMotion(spec.kind) * fps) + 1;
  return Array.from({ length: n }, (_, i) => chartSvg(spec, w, h, i / fps));
}

/** The scenes a table makes: one chart, or one big number per row. */
export function chartScenes(spec: ChartSpec): ChartSpec[] {
  if (spec.kind !== "big") return [spec];
  // A row with no number in its first column has nothing to count up to.
  return spec.table.rows.flatMap((r, row) => (Number.isFinite(r.values[0]) ? [{ ...spec, row }] : []));
}

/** Seconds each chart stays on screen without a voice: long enough to read. */
export function chartSeconds(spec: ChartSpec): number {
  if (spec.kind === "big") return 3.5;
  return Math.min(9, 4 + spec.table.rows.length * 0.35 * Math.max(1, spec.table.rows[0]?.values.length ?? 1));
}
