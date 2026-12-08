import { TICKS_PER_SECOND, timelineEnd, type Figure, type Gesture, type Id, type Snapshot, type Stage, type Time, type Timeline } from "./types";

/** 3D scenes: where a new scene goes, which scene the playhead is in, and
 * which voice a character speaks with. Kept apart so it can be tested. */

/** Length of a new scene when nothing else decides it. */
export const SCENE_SECONDS = 8;

/** The scene showing at `t`, if any (the last one added wins). */
export function stageAt(tl: Timeline, t: Time): Stage | undefined {
  return [...(tl.stages ?? [])].reverse().find((s) => s.start <= t && t < s.start + s.duration);
}

/** Where a new scene goes: over the whole video when it is only scenes,
 * else at the playhead for the length of the voice there (or 8 seconds). */
export function newSceneSpan(tl: Timeline, playhead: Time): { at: Time; seconds: number } {
  const clips = tl.tracks.flatMap((t) => t.clips);
  if (clips.length === 0 && !(tl.stages ?? []).length) return { at: 0, seconds: SCENE_SECONDS };
  if (clips.length === 0) return { at: timelineEnd(tl), seconds: SCENE_SECONDS };
  const voice = voiceClipAt(tl, playhead);
  if (voice) {
    const c = clips.find((x) => x.id === voice)!;
    return { at: c.start, seconds: Math.max(1, c.duration / TICKS_PER_SECOND) };
  }
  return { at: playhead, seconds: SCENE_SECONDS };
}

/** A clip of speech at `t`: on a sound track that is not ducked music
 * (voice-overs and read-aloud), else any sound clip there with words. */
export function voiceClipAt(tl: Timeline, t: Time): Id | undefined {
  const here = (c: { start: Time; duration: Time }) => c.start <= t && t < c.start + c.duration;
  for (const tr of tl.tracks) {
    if (tr.kind !== "audio" || tr.duck || tr.muted) continue;
    const c = [...tr.clips].reverse().find(here);
    if (c) return c.id;
  }
  for (const tr of tl.tracks) {
    const c = tr.clips.find((x) => here(x) && tl.transcripts?.[x.asset]);
    if (c) return c.id;
  }
  return undefined;
}

/** The newest sound clip (just read aloud), to give a character its voice. */
export function newestVoiceClip(before: Snapshot, after: Snapshot): Id | undefined {
  const old = new Set(before.timeline.tracks.flatMap((t) => t.clips.map((c) => c.id)));
  for (const tr of after.timeline.tracks) {
    if (tr.kind !== "audio") continue;
    const c = tr.clips.find((x) => !old.has(x.id));
    if (c) return c.id;
  }
  return undefined;
}

/** Gives the first quiet character a voice (the speaker, when it has none). */
export function giveVoice(stage: Stage, clip: Id | undefined): Stage {
  if (!clip || stage.figures.length === 0) return stage;
  if (stage.figures.some((f) => f.voice === clip)) return stage;
  const i = stage.figures.findIndex((f) => !f.voice);
  if (i < 0) return stage;
  const figures = stage.figures.map((f, j) => (j === i ? { ...f, voice: clip } : f));
  return { ...stage, figures };
}

/** A scene made longer, so it lasts as long as the voice it shows. */
export function coverClip(stage: Stage, tl: Timeline, clip: Id | undefined): Stage {
  const c = tl.tracks.flatMap((t) => t.clips).find((x) => x.id === clip);
  if (!c) return stage;
  const end = Math.max(stage.start + stage.duration, c.start + c.duration);
  return { ...stage, duration: end - stage.start };
}

/** Adds a gesture at `at` (scene time) to a character. */
export function addGesture(stage: Stage, figure: Id, gesture: Gesture, at: Time): Stage {
  const figures = stage.figures.map((f) =>
    f.id === figure ? { ...f, moves: [...(f.moves ?? []), { at: Math.max(0, at), gesture }].sort((a, b) => a.at - b.at) } : f,
  );
  return { ...stage, figures };
}

/** A copy with one character changed. */
export function editFigure(stage: Stage, id: Id, change: (f: Figure) => Figure): Stage {
  return { ...stage, figures: stage.figures.map((f) => (f.id === id ? change(f) : f)) };
}

/** Characters spread evenly across the stage (as qassa-stage does). */
export function spread(stage: Stage): Stage {
  const n = stage.figures.length;
  return { ...stage, figures: stage.figures.map((f, i) => ({ ...f, at: n <= 1 ? 0 : -0.5 * (n - 1) * 0.85 + i * 0.85 })) };
}

/** An id not used yet among `taken`. */
export function freeId(prefix: string, taken: string[]): string {
  for (let n = 1; ; n++) if (!taken.includes(`${prefix}${n}`)) return `${prefix}${n}`;
}
