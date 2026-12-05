// v1.7 helpers for the clip check (after import) and the ready-to-post
// check (before export): which clips are new, what a fix runs, credits for
// library items, and "Don't show again for this video".
import { madeForQassa, noCredit, licenceName } from "./libraryMath";
import type { ClipFix, Command, Id, LibraryItem, PostItem, Timeline } from "./types";

/** Video files in the project that have not been checked yet. */
export function uncheckedVideos(tl: Timeline, known: ReadonlySet<Id>): Id[] {
  const used = new Set(tl.tracks.flatMap((tr) => tr.clips.map((c) => c.asset)));
  return Object.values(tl.assets)
    .filter((a) => a.kind === "video" && used.has(a.id) && !known.has(a.id))
    .map((a) => a.id);
}

/** The clips that show a file. */
export function clipsOf(tl: Timeline, asset: Id): Id[] {
  return tl.tracks.flatMap((tr) => tr.clips.filter((c) => c.asset === asset).map((c) => c.id));
}

/** The command a clip fix runs, for fixes that are a plain edit (Brighten
 * and Vertical need the engine to look first and are run by the caller). */
export function clipFixCommand(fix: ClipFix, clips: Id[], tl: Timeline): Command | null {
  if (clips.length === 0) return null;
  switch (fix.kind) {
    case "steady":
      return { command: "setSteady", clips, steady: true };
    case "turn": {
      const now = tl.tracks.flatMap((tr) => tr.clips).find((c) => c.id === clips[0])?.picture;
      const base = now ?? { rotate: 0, flipX: false, flipY: false, crop: [0, 0, 0, 0] as [number, number, number, number] };
      return { command: "setPicture", clips, picture: { ...base, rotate: (base.rotate + fix.rotate) % 360 } };
    }
    case "louder":
      return { command: "setVolume", clips, volume: fix.volume };
    default:
      return null;
  }
}

/** Library items in the video whose licence asks for a credit. */
export function creditsNeeded(tl: Timeline, items: LibraryItem[]): LibraryItem[] {
  const usedOverlays = new Set((tl.overlays ?? []).map((o) => o.item));
  // Library sounds are copied in as "qassa-lib-<name>".
  const usedSounds = new Set(
    Object.values(tl.assets)
      .map((a) => a.path.split(/[\\/]/).pop() ?? "")
      .filter((n) => n.startsWith("qassa-lib-"))
      .map((n) => `sounds/${n.slice("qassa-lib-".length)}`),
  );
  return items.filter(
    (it) => (usedOverlays.has(it.id) || usedSounds.has(it.file) || (it.sound !== undefined && usedSounds.has(it.sound))) && !noCredit(it.licence) && !madeForQassa(it),
  );
}

/** One credit line per item, to paste under the post. */
export function creditText(items: LibraryItem[], lang: "en" | "ar"): string {
  return items
    .map((it) => it.attribution ?? `${it.name[lang]}${lang === "ar" ? " — " : " by "}${it.author} (${licenceName(it.licence)})`)
    .join("\n");
}

/** The licences line of the checklist (worked out here: the library is on this side). */
export function licenceItem(tl: Timeline, items: LibraryItem[]): PostItem {
  const need = creditsNeeded(tl, items);
  return {
    code: "licences",
    ok: need.length === 0,
    reason: need.length ? "credit" : "fine",
    count: need.length,
    value: null,
    sample: need[0]?.name.en ?? null,
    at: null,
    fix: null,
  };
}

const OFF_KEY = "qassa.readyCheck.off";

function offList(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(OFF_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

/** True when the person asked not to see the check again for this video. */
export function readyCheckOff(projectPath: string | null): boolean {
  return projectPath !== null && offList().includes(projectPath);
}

export function setReadyCheckOff(projectPath: string | null, off: boolean) {
  if (projectPath === null) return;
  const rest = offList().filter((p) => p !== projectPath);
  try {
    localStorage.setItem(OFF_KEY, JSON.stringify(off ? [...rest, projectPath].slice(-200) : rest));
  } catch {
    /* storage unavailable */
  }
}

/** Warnings first, then passes, each group in the check's own order. */
export function sortItems(items: PostItem[]): PostItem[] {
  return [...items.filter((i) => !i.ok), ...items.filter((i) => i.ok)];
}
