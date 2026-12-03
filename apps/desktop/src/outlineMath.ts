// The story outline: parts of the video that can be moved like paragraphs.
import type { Command, Id, Time } from "./types";

export interface Part { start: Time; end: Time; title: string; words: number }
export interface Outline { parts: Part[]; tracks: Id[] }

/** The edit that swaps part `i` with its neighbour above (-1) or below (+1). */
export function moveCommand(o: Outline, i: number, dir: -1 | 1): Command | null {
  const p = o.parts[i];
  const other = o.parts[i + dir];
  if (!p || !other) return null;
  return { command: "moveSpan", from: p.start, to: p.end, at: dir < 0 ? other.start : other.end, tracks: o.tracks };
}

/** The outline after part `i` swapped places with its neighbour, as the
 * person expects to see it (the parts keep their names and lengths). */
export function swapped(o: Outline, i: number, dir: -1 | 1): Outline {
  const a = Math.min(i, i + dir);
  const b = a + 1;
  const [first, second] = [o.parts[a], o.parts[b]];
  if (!first || !second) return o;
  const parts = o.parts.slice();
  const mid = first.start + (second.end - second.start);
  parts[a] = { ...second, start: first.start, end: mid };
  parts[b] = { ...first, start: mid, end: second.end };
  return { ...o, parts };
}

/** Which part is playing. */
export function partAt(parts: Part[], t: Time): number {
  return parts.findIndex((p, i) => t >= p.start && (t < p.end || i === parts.length - 1));
}
