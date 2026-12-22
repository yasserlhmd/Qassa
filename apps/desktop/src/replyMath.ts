// What Qassa says back in the chat: how a run went, in a sentence or two,
// and what would be worth doing next.
import { stepName } from "./chatMath";
import type { PlanTurn } from "./chatTurns";
import type { Key, Lang } from "./i18n";
import SLASH from "./slashRequests.json";
import { TICKS_PER_SECOND, timelineEnd, type Snapshot } from "./types";

type T = (key: Key, vars?: Record<string, string | number>) => string;

export interface SlashRequest { id: string; tool: string; en: string; ar: string; fill?: boolean }
export const SLASH_REQUESTS = SLASH as SlashRequest[];

/** Steps the browser version can do: the engine's own edits. The rest needs
 * the desktop app's AI (listening, faces, voices). */
export const WEB_TOOLS: ReadonlySet<string> = new Set([
  "vertical", "music", "duck", "title", "look", "speed", "transitions", "fadeIn", "fadeOut", "zoomIn", "punchIn", "progressBar",
  "speedCurve", "move3d", "colourStep", "particles", "marker", "export",
]);

/** The steps this device can do, and the ones it cannot. */
export function splitForDevice<S extends { tool: string }>(steps: S[], web: boolean): { can: S[]; cannot: S[] } {
  if (!web) return { can: steps, cannot: [] };
  return { can: steps.filter((s) => WEB_TOOLS.has(s.tool)), cannot: steps.filter((s) => !WEB_TOOLS.has(s.tool)) };
}

const secs = (ticks: number) => Math.round((ticks / TICKS_PER_SECOND) * 10) / 10;

/** How a finished run went. */
export function runReply(t: T, turn: PlanTurn): string {
  const tasks = turn.bp?.tasks.filter((k) => !k.off) ?? [];
  const with_ = (s: string) => tasks.filter((k) => turn.status[k.id] === s);
  const done = with_("done");
  const failed = with_("fail");
  if (turn.stopped) return t("vibeStopped", { n: done.length });
  const saved = secs((turn.was ?? 0) - (turn.now ?? 0));
  const parts: string[] = [];
  if (failed.length && !done.length) return t("vibeAllFailed", { name: stepName(t, failed[0].step) });
  if (!done.length) return t("vibeNothingToDo");
  if (failed.length) parts.push(t("vibePartly", { n: done.length, name: stepName(t, failed[0].step) }));
  else parts.push(t(done.length === 1 ? "vibeDoneOne" : "vibeDone", { n: done.length, name: stepName(t, done[0].step) }));
  if (saved >= 0.5) parts.push(t("vibeShorter", { s: saved, now: secs(turn.now ?? 0) }));
  return parts.join(" ");
}

const speaks = (s: Snapshot) => s.timeline.tracks.some((tr) => tr.name !== "Music" && tr.clips.some((c) => s.timeline.assets[c.asset]?.hasAudio));

/** Up to three requests worth making now, in the order a video is made. */
export function followUps(snap: Snapshot, lang: Lang, o: { web?: boolean; done?: readonly string[] } = {}): string[] {
  const tl = snap.timeline;
  if (timelineEnd(tl) <= 0) return [];
  const words = Object.keys(tl.transcripts ?? {}).length > 0;
  const clips = tl.tracks.filter((tr) => tr.kind === "video").flatMap((tr) => tr.clips);
  const wish: [string, boolean][] = [
    ["pauses", speaks(snap)],
    ["captions", speaks(snap) && !(words && tl.captions?.enabled)],
    ["vertical", tl.settings.width > tl.settings.height],
    ["music", !tl.tracks.some((tr) => tr.name === "Music" && tr.clips.length > 0)],
    ["transitions", clips.length > 1 && !clips.some((c) => c.transition)],
    ["look", clips.length > 0 && !clips.some((c) => c.look)],
    ["cover", true],
  ];
  const can = (id: string) => {
    const r = SLASH_REQUESTS.find((x) => x.id === id);
    return r && !o.done?.includes(r.tool) && (!o.web || WEB_TOOLS.has(r.tool)) ? r[lang] : null;
  };
  const picked = wish.filter(([, on]) => on).map(([id]) => can(id)).filter((x): x is string => !!x).slice(0, 2);
  const out = can("export");
  return out ? [...picked, out] : picked;
}

/** The commands typed "/" offers that match what follows it. */
export function slashMatches<I extends { id: string; label: string }>(items: readonly I[], typed: string): I[] {
  if (!typed.startsWith("/") || typed.includes("\n")) return [];
  const q = typed.slice(1).trim().toLowerCase();
  if (!q) return [...items];
  const starts = items.filter((i) => i.id.toLowerCase().startsWith(q) || i.label.toLowerCase().startsWith(q));
  return [...starts, ...items.filter((i) => !starts.includes(i) && i.label.toLowerCase().includes(q))];
}
