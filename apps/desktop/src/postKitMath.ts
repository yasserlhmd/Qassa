/** Everything to paste under the video: the description, then the chapters, then the hashtags. */
export function joinKit(k: { description: string; chapters: string; hashtags: string }): string {
  return [k.description, k.chapters, k.hashtags]
    .map((s) => s.trim())
    .filter(Boolean)
    .join("\n\n");
}

/** YouTube makes chapters only from "0:00 Name" lines that start at 0:00, three or more. */
export function chaptersWork(text: string): boolean {
  const lines = text
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
  const stamps = lines.map((l) => /^(\d+:)?\d{1,2}:\d{2}\s+\S/.exec(l));
  return lines.length >= 3 && stamps.every(Boolean) && /^0?0:00\s/.test(lines[0]);
}
