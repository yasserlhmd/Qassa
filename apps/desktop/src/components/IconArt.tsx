import { iconDef } from "../iconMath";

/** A built-in line icon (Tabler Icons, MIT) in `colour`; `draw` replays it drawing itself on. */
export function IconArt(p: { name: string; colour?: string; size?: number; draw?: boolean }) {
  const def = iconDef(p.name);
  if (!def) return null;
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
      dangerouslySetInnerHTML={{ __html: def.body }}
    />
  );
}
