// Brand profiles and palettes: small pure helpers.
import type { Brand, BrandProfile } from "./types";

/** What a profile is called on its chip: its name, else its handle, else "Brand N". */
export function profileLabel(p: BrandProfile, index: number, fallback: (n: number) => string): string {
  return p.name.trim() || p.brand.handle.trim() || fallback(index + 1);
}

/** The swatches to offer: the brand's own colours first, then the usual ones, no repeats. */
export function swatchesFor(brand: Brand, usual: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const c of [...(brand.colours ?? []), ...usual]) {
    const k = c.toLowerCase();
    if (!seen.has(k)) {
      seen.add(k);
      out.push(k);
    }
  }
  return out;
}
