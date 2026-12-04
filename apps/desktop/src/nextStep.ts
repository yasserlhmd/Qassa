// "Next step": the one suggestion shown beside the project name. Research on
// first clicks (about 87% success after a right first click, 46% after a
// wrong one) says the most useful thing a screen can do is make the next
// action obvious. It never blocks: every tool stays where it is.
import { TICKS_PER_SECOND, type Snapshot, type Time } from "./types";

export type StepKind = "listen" | "takes" | "pauses" | "fillers" | "vertical" | "shorts" | "export";
export interface Step { kind: StepKind; count?: number; saved?: Time }

export interface StepInput {
  snap: Snapshot;
  /** What the clean-ups would do, once Qassa has the words (null before). */
  cleanup: { pauses: { count: number; saved: Time }; fillers: { count: number; saved: Time }; takes?: { count: number; saved: Time } } | null;
  /** Steps the person closed for this video. */
  dismissed: ReadonlySet<StepKind>;
  /** True once this video was exported in this session. */
  exported: boolean;
}

/** Long talks are worth cutting into shorts. */
export const SHORTS_FROM: Time = 90 * TICKS_PER_SECOND;

export function nextStep({ snap, cleanup, dismissed, exported }: StepInput): Step | null {
  const tl = snap.timeline;
  const clips = tl.tracks.flatMap((tr) => tr.clips.map((c) => ({ c, tr })));
  if (clips.length === 0) return null;
  const ok = (s: Step | null) => (s && !dismissed.has(s.kind) ? s : null);
  const hasWords = Object.keys(tl.transcripts ?? {}).length > 0;
  const speaks = clips.some(({ c, tr }) => {
    const a = tl.assets[c.asset];
    return a?.hasAudio && !tr.muted && (tr.kind === "audio" || a.kind === "video");
  });
  const tall = tl.settings.height > tl.settings.width;
  const wideUnframed = clips.some(({ c, tr }) => {
    const a = tl.assets[c.asset];
    return tr.kind === "video" && a?.kind === "video" && a.width > a.height && !c.framing;
  });
  const end = Math.max(0, ...clips.map(({ c }) => c.start + c.duration));

  const steps: (Step | null)[] = [
    speaks && !hasWords ? { kind: "listen" } : null,
    // Repeated lines first: they save the most time and change the cut the most.
    cleanup?.takes && cleanup.takes.count > 0 ? { kind: "takes", count: cleanup.takes.count, saved: cleanup.takes.saved } : null,
    cleanup && cleanup.pauses.count > 0 ? { kind: "pauses", count: cleanup.pauses.count, saved: cleanup.pauses.saved } : null,
    cleanup && cleanup.fillers.count > 0 ? { kind: "fillers", count: cleanup.fillers.count, saved: cleanup.fillers.saved } : null,
    tall && wideUnframed ? { kind: "vertical" } : null,
    !tall && hasWords && end >= SHORTS_FROM ? { kind: "shorts" } : null,
    exported ? null : { kind: "export" },
  ];
  for (const s of steps) {
    const kept = ok(s);
    if (kept) return kept;
  }
  return null;
}
