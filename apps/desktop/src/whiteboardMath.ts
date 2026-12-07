// Whiteboard: a picture turned into lines (found on the device, drawing.rs)
// and drawn line by line as if by hand on a board, timed to the voice when
// there is one: each part read aloud draws its share of the picture while
// it is said. Here: the order the lines are drawn in, when each starts and
// ends, and a preview drawing. Pure helpers only.
import type { AdLang } from "./adsMath";

export type Point = [number, number];
/** A line of the picture, in parts of the picture (0 to 1 across and down). */
export type Stroke = Point[];
export interface TimedStroke { points: Stroke; start: number; end: number }
/** A part read aloud: when it starts and ends in the scene (seconds), and how many words it has. */
export interface VoicePart { start: number; end: number; words: number }

const dist = (a: Point, b: Point) => Math.hypot(a[0] - b[0], a[1] - b[1]);

/** A line's length (in parts of the picture). */
export function strokeLength(s: Stroke): number {
  let l = 0;
  for (let i = 1; i < s.length; i++) l += dist(s[i - 1], s[i]);
  return l;
}

/** The order a hand would draw the lines in: from the top corner where
 * reading starts (left, or right in Arabic), each next line the one whose
 * end is nearest the pen, drawn from that end. */
export function orderStrokes(strokes: Stroke[], rtl = false): Stroke[] {
  const left = strokes.filter((s) => s.length >= 2).map((s) => s.slice());
  const out: Stroke[] = [];
  let pen: Point = [rtl ? 1 : 0, 0];
  while (left.length) {
    let best = 0;
    let flip = false;
    let near = Infinity;
    for (let i = 0; i < left.length; i++) {
      const s = left[i];
      const a = dist(pen, s[0]);
      const b = dist(pen, s[s.length - 1]);
      if (a < near) [near, best, flip] = [a, i, false];
      if (b < near) [near, best, flip] = [b, i, true];
    }
    const [s] = left.splice(best, 1);
    if (flip) s.reverse();
    out.push(s);
    pen = s[s.length - 1];
  }
  return out;
}

/** Part of the time the pen takes to move between lines, in the length it could draw. */
const LIFT = 0.025;
/** What part of the scene is left at the end with the drawing done. */
const HOLD = 0.12;

/** Each line's start and end (seconds) when `strokes` are drawn from `from`
 * to `until` at an even pen speed, with a short lift between lines. */
export function timeStrokes(strokes: Stroke[], from: number, until: number): TimedStroke[] {
  const lengths = strokes.map(strokeLength);
  const total = lengths.reduce((a, b) => a + b + LIFT, 0);
  const span = Math.max(0, until - from);
  let at = 0;
  return strokes.map((points, i) => {
    const start = from + (total > 0 ? (at / total) * span : 0);
    at += lengths[i];
    const end = from + (total > 0 ? (at / total) * span : 0);
    at += LIFT;
    return { points, start: round(start), end: round(Math.max(end, start + 1e-3)) };
  });
}
const round = (x: number) => Math.round(x * 1000) / 1000;

/** The drawing timed for a scene `seconds` long. Without a voice the lines
 * take most of it and the finished picture stays a moment; with one, the
 * lines are shared out by the words of each part, and each share is drawn
 * while its part is said. */
export function boardTiming(strokes: Stroke[], seconds: number, parts: VoicePart[] = []): TimedStroke[] {
  const lead = Math.min(0.4, seconds * 0.05);
  const done = Math.max(lead + 0.5, seconds * (1 - HOLD));
  const spoken = parts.filter((p) => p.end > p.start && p.words > 0);
  if (spoken.length <= 1 || strokes.length < spoken.length) {
    const p = spoken[0];
    return timeStrokes(strokes, p ? Math.min(p.start, done - 0.5) : lead, p ? Math.min(done, Math.max(p.start + 0.5, p.end)) : done);
  }
  // Lines in drawing order, cut where each part's share of the words ends.
  const lengths = strokes.map(strokeLength);
  const total = lengths.reduce((a, b) => a + b, 0);
  const words = spoken.reduce((a, p) => a + p.words, 0);
  const out: TimedStroke[] = [];
  let i = 0;
  let drawn = 0;
  let said = 0;
  spoken.forEach((p, k) => {
    said += p.words;
    const upto = k === spoken.length - 1 ? Infinity : (said / words) * total;
    const group: Stroke[] = [];
    while (i < strokes.length && (drawn + lengths[i] / 2 <= upto || group.length === 0) && strokes.length - i > spoken.length - k - 1) {
      group.push(strokes[i]);
      drawn += lengths[i];
      i++;
    }
    // Drawn while the part is said, finishing a little before it ends.
    const end = Math.min(seconds * (1 - HOLD / 2), p.start + (p.end - p.start) * 0.92);
    out.push(...timeStrokes(group, Math.min(p.start, end - 0.2), end));
  });
  return out;
}

/** Where the pen is at `t`: on the line being drawn, moving between lines,
 * or nowhere once everything is drawn (null). */
export function penAt(timed: TimedStroke[], t: number): Point | null {
  for (let i = 0; i < timed.length; i++) {
    const s = timed[i];
    if (t < s.start) {
      // Between lines: gliding from the last line's end to this one's start.
      const prev = timed[i - 1];
      if (!prev) return t >= s.start - 0.3 ? s.points[0] : null;
      const k = (t - prev.end) / Math.max(1e-3, s.start - prev.end);
      const a = prev.points[prev.points.length - 1];
      const b = s.points[0];
      return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
    }
    if (t <= s.end) return partOf(s.points, (t - s.start) / Math.max(1e-3, s.end - s.start)).at(-1) ?? null;
  }
  return null;
}

/** The first `k` (0 to 1) of a line, by length. */
export function partOf(points: Stroke, k: number): Stroke {
  if (k >= 1) return points;
  if (k <= 0 || points.length < 2) return points.slice(0, 1);
  const want = strokeLength(points) * k;
  const out: Stroke = [points[0]];
  let run = 0;
  for (let i = 1; i < points.length; i++) {
    const d = dist(points[i - 1], points[i]);
    if (run + d >= want) {
      const f = d > 0 ? (want - run) / d : 0;
      out.push([points[i - 1][0] + (points[i][0] - points[i - 1][0]) * f, points[i - 1][1] + (points[i][1] - points[i - 1][1]) * f]);
      return out;
    }
    run += d;
    out.push(points[i]);
  }
  return out;
}

/** Board looks: the board's colour and the ink's. */
export interface BoardLook { id: "white" | "chalk" | "paper"; back: string; ink: string }
export function boardLooks(brand: string[]): BoardLook[] {
  const own = brand.find((c) => /^#[0-9a-fA-F]{6}$/.test(c));
  return [
    { id: "white", back: "#fbfbf8", ink: "#1d2433" },
    { id: "chalk", back: "#1f3a2e", ink: "#f4f1e8" },
    { id: "paper", back: "#f6efe1", ink: own && darkEnough(own) ? own : "#5a3a1a" },
  ];
}
/** Whether a colour reads on a light board (dark enough). */
function darkEnough(hex: string): boolean {
  const n = parseInt(hex.slice(1), 16);
  const l = (0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255;
  return l < 0.55;
}

/** The picture's box on the board: as big as fits with a margin, a little
 * above the middle (room for words under it), its shape kept. */
export function boardBox(frame: { w: number; h: number }, shape: number): { x: number; y: number; w: number; h: number } {
  const r = shape > 0 ? shape : 1;
  let w = 0.84;
  let h = (w * frame.w) / r / frame.h;
  const most = frame.h > frame.w ? 0.62 : 0.78;
  if (h > most) {
    h = most;
    w = (h * frame.h * r) / frame.w;
  }
  const y = Math.max(0.05, (frame.h > frame.w ? 0.44 : 0.47) - h / 2);
  const rd = (x: number) => Math.round(x * 10000) / 10000;
  return { x: rd((1 - w) / 2), y: rd(y), w: rd(w), h: rd(h) };
}

/** The drawing at `t` as an SVG, for the preview (the made video is drawn
 * on the device the same way). */
export function boardSvg(timed: TimedStroke[], t: number, look: BoardLook, frame: { w: number; h: number }, box: { x: number; y: number; w: number; h: number }, width = 0.006): string {
  const s = Math.min(frame.w, frame.h);
  const at = ([x, y]: Point) => `${(((box.x + x * box.w) * frame.w) | 0)},${(((box.y + y * box.h) * frame.h) | 0)}`;
  const lines = timed
    .filter((l) => l.start < t)
    .map((l) => partOf(l.points, (t - l.start) / Math.max(1e-3, l.end - l.start)))
    .filter((p) => p.length > 1)
    .map((p) => `<polyline points="${p.map(at).join(" ")}"/>`)
    .join("");
  const pen = penAt(timed, t);
  const tip = pen ? at(pen).split(",").map(Number) : null;
  const penMark = tip ? `<g transform="translate(${tip[0]} ${tip[1]}) rotate(35) scale(${(s * 0.0012).toFixed(3)})"><rect x="-10" y="-190" width="20" height="150" rx="8" fill="#3a3f4b"/><path d="M-10 -40 L10 -40 L3 0 L-3 0 Z" fill="${look.ink}"/></g>` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${frame.w} ${frame.h}"><rect width="${frame.w}" height="${frame.h}" fill="${look.back}"/><g fill="none" stroke="${look.ink}" stroke-width="${(s * width).toFixed(1)}" stroke-linecap="round" stroke-linejoin="round">${lines}</g>${penMark}</svg>`;
}

/** Words for each part read aloud: how many there are, to share the drawing by. */
export const wordCount = (text: string) => text.split(/\s+/).filter(Boolean).length;

/** The voice's parts laid one after another (each read part's length, and a pause). */
export function voiceParts(lines: string[], lengths: (number | null)[], gap = 0.3): VoicePart[] {
  const out: VoicePart[] = [];
  let at = 0;
  lines.forEach((l, i) => {
    const len = lengths[i];
    if (!len) return;
    out.push({ start: round(at), end: round(at + len), words: Math.max(1, wordCount(l)) });
    at += len + gap;
  });
  return out;
}

/** The longest one drawn scene can be, in seconds (drawing.rs LONGEST). */
export const LONGEST_DRAWN = 300;

/** About how long saying `lines` takes, on the slow side, so a drawing
 * too long to make is caught before any voice is made. */
export function sayingSeconds(lines: string[], lang: AdLang): number {
  const words = lines.reduce((n, l) => n + wordCount(l), 0);
  return words / (lang === "ar" ? 1.9 : 2.3) + lines.length * 0.3;
}

/** The most words one drawing can have said over it. */
export const mostBoardWords = (lang: AdLang) => Math.floor((LONGEST_DRAWN - 20) * (lang === "ar" ? 1.9 : 2.3) / 10) * 10;

/** How long a drawing takes without a voice: by how much there is to draw. */
export function boardSeconds(strokes: Stroke[], lang: AdLang): number {
  const total = strokes.reduce((a, s) => a + strokeLength(s), 0);
  void lang;
  return Math.round(Math.min(20, Math.max(6, 4 + total * 0.12)) * 10) / 10;
}
