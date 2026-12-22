// The messages of a chat with Qassa.
import type { Blueprint, Check, Status } from "./agents";
import type { Finding, Report, Topic } from "./investigate";
import type { Time } from "./types";

/** One request and what became of it: a plan to look at, or a plan running. */
export interface PlanTurn {
  kind: "plan";
  id: number;
  request: string;
  bp: Blueprint | null;
  /** True once "Do it" ran it (or it ran straight away in Action mode). */
  ran: boolean;
  status: Record<number, Status>;
  notes: Record<number, string>;
  checks: Record<number, Check | null>;
  blockedBy: Record<number, number>;
  undoable: number;
  /** Undo steps there were before the run: Undo all goes back to here. */
  depth: number;
  /** The project revision right after the run, so Undo all only offers
   * itself while nothing else changed since. */
  after: number | null;
  finished: boolean;
  stopped: boolean;
  undone: boolean;
  /** How long the video was before and after the run. */
  was?: Time;
  now?: Time;
  /** Steps this device cannot do (the browser version). */
  elsewhere?: string[];
  /** From an earlier sitting: its undo history is gone. */
  closed?: boolean;
  error?: string;
}

export interface DebugTurn {
  kind: "debug";
  id: number;
  request: string;
  topics: Topic[] | null;
  by: string;
  /** Per investigator: how far it got and what it found. */
  looking: Partial<Record<Topic, { status: Status; checks: number; found: Finding[] }>>;
  report: Report | null;
}

/** Plain talk: something was said, and Qassa answered in words. */
export interface SayTurn {
  kind: "say";
  id: number;
  request: string;
  text: string;
  /** A button under the answer. */
  offer?: "addClips" | "newVideo";
}

export type Turn = PlanTurn | DebugTurn | SayTurn;

export const newPlanTurn = (id: number, request: string, depth: number): PlanTurn => ({
  kind: "plan",
  id,
  request,
  bp: null,
  ran: false,
  status: {},
  notes: {},
  checks: {},
  blockedBy: {},
  undoable: 0,
  depth,
  after: null,
  finished: false,
  stopped: false,
  undone: false,
});

let last = 0;
/** Ids go up, also when two messages come in the same millisecond. */
export function turnId(now = Date.now()): number {
  last = Math.max(last + 1, now);
  return last;
}
