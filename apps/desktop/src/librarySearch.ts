// Searching the library by name and tags, in English and Arabic at once.
import type { LibraryItem } from "./types";

/** Lower case, without Arabic marks or tatweel, with the alef, ya and ta
 * marbuta forms people type interchangeably made the same. */
export function fold(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/[ً-ٰٟـ]/g, "")
    .replace(/[أإآٱ]/g, "ا")
    .replace(/ى/g, "ي")
    .replace(/ة/g, "ه")
    .replace(/ؤ/g, "و")
    .replace(/ئ/g, "ي")
    .replace(/\s+/g, " ")
    .trim();
}

/** All the words an item can be found by, folded. */
function haystack(item: LibraryItem): string {
  return fold([item.name.en, item.name.ar, ...item.tags.en, ...item.tags.ar].join(" | "));
}

/** True when every word of the query is somewhere in the item's names or tags. */
export function matches(item: LibraryItem, query: string): boolean {
  const words = fold(query).split(" ").filter(Boolean);
  if (words.length === 0) return true;
  const hay = haystack(item);
  return words.every((w) => hay.includes(w) || (w.startsWith("ال") && w.length > 3 && hay.includes(w.slice(2))));
}

export function search(items: LibraryItem[], query: string): LibraryItem[] {
  return items.filter((i) => matches(i, query));
}
