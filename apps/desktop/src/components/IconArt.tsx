import { iconDef, outlineFor } from "../iconMath";

/** A built-in line icon (Tabler Icons, MIT) in `colour`; `draw` replays it drawing itself on. */
export function IconArt(p: { name: string; colour?: string; size?: number; draw?: boolean; outline?: boolean }) {
  const def = iconDef(p.name);
  if (!def) return null;
  // As a sticker: over a soft outline of the opposite lightness, as the video shows it.
  const halo = p.outline && p.colour ? outlineFor(p.colour) : null;
  const body = halo ? `<g stroke="${halo}" stroke-width="4" opacity="0.45">${def.body.replace(/currentColor/g, halo)}</g>${def.body}` : def.body;
  return (
    <svg
      className={p.draw ? "icon-art draw" : "icon-art"}
      width={p.size ?? 28}
      height={p.size ?? 28}
      viewBox="0 0 24 24"
      fill="none"
      stroke={p.colour ?? "currentColor"}
      strokeWidth={2}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
      // The drawing is built into the app (iconSet.ts), never typed by anyone.
      dangerouslySetInnerHTML={{ __html: body }}
    />
  );
}
