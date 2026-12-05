// v1.7 helpers for the clip check (after import): which clips are new and
// what a fix runs.
import type { ClipFix, Command, Id, Timeline } from "./types";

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
