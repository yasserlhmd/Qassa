// Copy a style: small pure helpers for the style panel.

/** A style recipe as the engine sends it. The panel only reads its id and
 * names; everything else goes back to the engine untouched. */
export type StyleRecipe = { id: string; name: { en: string; ar: string } } & Record<string, unknown>;
export type StyleLine = { id: string; text: string; on: boolean };
export type StyleCard = { recipe: StyleRecipe; lines: StyleLine[] };
export type Strength = "light" | "match" | "strong";
export type StyleApplied = { commands: number; music: boolean; onBeat: boolean; whooshes: number };

export const STRENGTHS: Strength[] = ["light", "match", "strong"];
export const STYLE_EXTENSION = "qassastyle";
/** How many of the presets (shown first) fit this video. */
export const FITS = 3;

/** The parts switched on, in the card's order. */
export function partsOn(lines: StyleLine[], off: Set<string>): string[] {
  return lines.filter((l) => l.on && !off.has(l.id)).map((l) => l.id);
}

/** A file name for saving a style: the style's name, safe on every system. */
export function styleFileName(recipe: StyleRecipe, lang: "en" | "ar"): string {
  const name = (lang === "ar" ? recipe.name.ar : recipe.name.en) || recipe.name.en || "style";
  const safe = name
    // eslint-disable-next-line no-control-regex
    .replace(/[\\/:*?"<>|\u0000-\u001f]/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 60);
  return `${safe || "style"}.${STYLE_EXTENSION}`;
}

/** The style's shown name. */
export function styleName(recipe: StyleRecipe, lang: "en" | "ar"): string {
  return (lang === "ar" ? recipe.name.ar : recipe.name.en) || recipe.name.en || recipe.id;
}
