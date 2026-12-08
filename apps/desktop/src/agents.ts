import type { ChatStep, StepResult } from "./chatRun";
import { allJoinClips } from "./transitionMath";
import type { Snapshot, Timeline } from "./types";

/** Ask Qassa's agents: how a request becomes the smallest steps, who does
 * each one, what has to wait for what, and how each step is checked.
 *
 * The language model (or the word rules) only decides *what* to do. This
 * module decides *how*, the same way whichever model answered: it adds the
 * steps a request needs but did not say (Qassa has to listen before it can
 * cut words), hands each step to the helper for its part of the video, and
 * works out from what every step reads and changes which steps can run at
 * the same time. That is the read/write hazard rule a build system or a
 * processor uses, so two helpers never change the same thing at once. */

export type Mode = "plan" | "action" | "debug";
export const MODES: Mode[] = ["plan", "action", "debug"];

/** The helpers that do a plan, each for one part of the video. */
export type AgentId = "cut" | "words" | "sound" | "picture" | "share";
export const AGENTS: AgentId[] = ["cut", "words", "sound", "picture", "share"];

/** What a step can read or change. "all" is everything (an export reads it all). */
type Res = "cuts" | "words" | "frame" | "picture" | "motion" | "voice" | "music" | "sfx" | "captions" | "titles" | "progress" | "markers" | "all";

interface Meta {
  agent: AgentId;
  reads: Res[];
  writes: Res[];
  /** Runs a model or a long job on the device: one of these at a time, so
   * they don't fight for the processor and each finishes sooner. */
  heavy?: boolean;
  /** Needs the words written down first. */
  words?: boolean;
}

const META: Record<string, Meta> = {
  listen: { agent: "words", reads: ["cuts"], writes: ["words", "captions"], heavy: true },
  takes: { agent: "cut", reads: ["words"], writes: ["cuts", "words"], words: true },
  pauses: { agent: "cut", reads: ["words"], writes: ["cuts", "words"], words: true },
  fillers: { agent: "cut", reads: ["words"], writes: ["cuts", "words"], words: true },
  speed: { agent: "cut", reads: [], writes: ["cuts"] },
  freeze: { agent: "cut", reads: [], writes: ["cuts"] },
  beatCut: { agent: "cut", reads: ["music"], writes: ["cuts"] },
  marker: { agent: "cut", reads: ["cuts"], writes: ["markers"] },
  captions: { agent: "words", reads: ["words", "cuts"], writes: ["captions"], words: true },
  translate: { agent: "words", reads: ["words"], writes: ["captions"], heavy: true, words: true },
  captionStyle: { agent: "words", reads: [], writes: ["captions"] },
  title: { agent: "words", reads: ["words"], writes: ["titles"] },
  vertical: { agent: "picture", reads: ["cuts"], writes: ["frame"], heavy: true },
  look: { agent: "picture", reads: ["cuts"], writes: ["picture"] },
  background: { agent: "picture", reads: ["cuts"], writes: ["picture"] },
  steady: { agent: "picture", reads: ["cuts"], writes: ["picture"] },
  greenScreen: { agent: "picture", reads: ["cuts"], writes: ["picture"] },
  transitions: { agent: "picture", reads: ["cuts"], writes: ["picture"] },
  fadeIn: { agent: "picture", reads: ["cuts"], writes: ["motion"] },
  fadeOut: { agent: "picture", reads: ["cuts"], writes: ["motion"] },
  zoomIn: { agent: "picture", reads: ["cuts"], writes: ["motion"] },
  punchIn: { agent: "picture", reads: ["cuts"], writes: ["motion"] },
  autoZoom: { agent: "picture", reads: ["cuts", "words"], writes: ["motion"], words: true },
  progressBar: { agent: "picture", reads: [], writes: ["progress"] },
  speedCurve: { agent: "cut", reads: ["cuts"], writes: ["cuts"] },
  move3d: { agent: "picture", reads: ["cuts"], writes: ["motion"] },
  colourStep: { agent: "picture", reads: ["cuts"], writes: ["picture"] },
  particles: { agent: "picture", reads: [], writes: ["titles"] },
  pin: { agent: "words", reads: ["titles", "cuts", "frame", "motion"], writes: ["titles"], heavy: true },
  // Grouping takes clips off the timeline: everything after waits for it.
  group: { agent: "cut", reads: ["all"], writes: ["all"] },
  ungroup: { agent: "cut", reads: ["all"], writes: ["all"] },
  plugin: { agent: "picture", reads: ["cuts"], writes: ["picture", "voice"] },
  cleanVoice: { agent: "sound", reads: ["cuts"], writes: ["voice"] },
  music: { agent: "sound", reads: ["cuts"], writes: ["music"] },
  duck: { agent: "sound", reads: ["music"], writes: ["music"] },
  sfx: { agent: "sound", reads: ["cuts", "titles"], writes: ["sfx"] },
  speak: { agent: "sound", reads: [], writes: ["voice"], heavy: true },
  shorts: { agent: "share", reads: ["words", "cuts"], writes: [] },
  postKit: { agent: "share", reads: ["words", "titles"], writes: [], words: true },
  cover: { agent: "share", reads: ["titles", "picture", "frame"], writes: [] },
  export: { agent: "share", reads: ["all"], writes: [] },
};

const meta = (tool: string): Meta => META[tool] ?? { agent: "share", reads: ["all"], writes: ["all"] };
export const agentOf = (tool: string): AgentId => meta(tool).agent;
export const isHeavy = (tool: string): boolean => !!meta(tool).heavy;

const meets = (a: Res[], b: Res[]) => a.some((x) => x === "all" || b.includes("all") || b.includes(x));

/** True when `later` has to wait for `earlier`: one changes what the other
 * reads or changes (read-after-write, write-after-read, write-after-write). */
export function conflicts(earlier: string, later: string): boolean {
  const a = meta(earlier);
  const b = meta(later);
  return meets(a.writes, b.reads) || meets(a.writes, b.writes) || meets(b.writes, a.reads);
}

/** One smallest step of a plan. */
export interface Task {
  id: number;
  step: ChatStep;
  agent: AgentId;
  /** Tasks (by id) that must finish first. */
  deps: number[];
  /** Of those, the ones it truly needs (a clash): if one fails, this can't run.
   * The others only keep a helper's steps in order. */
  hard: number[];
  heavy: boolean;
  /** Added because another step needs it, not because it was asked for. */
  auto?: boolean;
  /** Taken out of the plan by the person (Plan mode). */
  off?: boolean;
}

export interface Blueprint {
  tasks: Task[];
  unknown: string[];
  by: "rules" | "ai";
}

export const hasWords = (tl: Timeline) => Object.keys(tl.transcripts ?? {}).length > 0;

/** Breaks a request's steps into the smallest tasks, gives each to its
 * helper and works out what waits for what. */
export function compile(steps: ChatStep[], snap: Snapshot | null, unknown: string[] = [], by: "rules" | "ai" = "rules"): Blueprint {
  const list: ChatStep[] = [];
  const seen = new Set<string>();
  for (const s of steps) {
    const key = `${s.tool}:${s.value ?? ""}`;
    if (s.tool === "listen" || seen.has(key)) continue;
    seen.add(key);
    list.push(s);
  }
  // The words are written down once, before the first step that needs them.
  const first = list.findIndex((s) => meta(s.tool).words);
  if (first >= 0 && !(snap && hasWords(snap.timeline))) {
    const lang = list.find((s) => s.tool === "captions" && (s.value === "ar" || s.value === "en"))?.value;
    list.splice(first, 0, { tool: "listen", value: lang });
  }
  const tasks: Task[] = list.map((step, id) => ({ id, step, agent: agentOf(step.tool), deps: [], hard: [], heavy: isHeavy(step.tool), auto: step.tool === "listen" }));
  for (const task of tasks) {
    const earlier = tasks.slice(0, task.id);
    // Only a real clash makes a step wait on another helper's work...
    task.hard = earlier.filter((b) => conflicts(b.step.tool, task.step.tool)).map((b) => b.id);
    // ...and a helper does its own steps one after another.
    const prev = earlier.filter((b) => b.agent === task.agent).pop();
    task.deps = direct([...new Set([...task.hard, ...(prev ? [prev.id] : [])])].sort((a, b) => a - b), tasks);
  }
  return { tasks, unknown, by };
}

/** Drops waits already implied by another wait (A→B→C needs no A→C). */
function direct(deps: number[], tasks: Task[]): number[] {
  const reach = (from: number, target: number, seen = new Set<number>()): boolean =>
    tasks[from].deps.some((d) => d === target || (!seen.has(d) && (seen.add(d), reach(d, target, seen))));
  return deps.filter((d) => !deps.some((o) => o !== d && reach(o, d)));
}

/** Adds the steps of a follow-up request to an unrun plan (Plan mode:
 * "and add music too"), keeping what the person took out. */
export function merge(bp: Blueprint, steps: ChatStep[], snap: Snapshot | null, unknown: string[], by: "rules" | "ai"): Blueprint {
  const off = new Set(bp.tasks.filter((t) => t.off).map((t) => `${t.step.tool}:${t.step.value ?? ""}`));
  const all = [...bp.tasks.map((t) => t.step), ...steps];
  const order = (s: ChatStep) => ORDER.indexOf(s.tool) === -1 ? ORDER.length : ORDER.indexOf(s.tool);
  const sorted = all.map((s, i) => ({ s, i })).sort((a, b) => order(a.s) - order(b.s) || a.i - b.i).map((x) => x.s);
  const next = compile(sorted, snap, [...bp.unknown, ...unknown], bp.by === "ai" || by === "ai" ? "ai" : "rules");
  for (const t of next.tasks) if (off.has(`${t.step.tool}:${t.step.value ?? ""}`)) t.off = true;
  return next;
}

/** The order a plan runs in (the same as the engine's `order`). */
const ORDER = [
  "takes", "pauses", "fillers", "speed", "speedCurve", "cleanVoice", "vertical", "background", "greenScreen", "steady", "look",
  "colourStep", "plugin", "transitions", "zoomIn", "punchIn", "autoZoom", "fadeIn", "fadeOut", "freeze", "marker", "move3d",
  "captions", "translate", "captionStyle", "title", "particles", "pin", "sfx", "music", "speak", "duck", "beatCut", "shorts",
  "group", "ungroup", "postKit", "cover", "export",
];

/** The tasks that will run: those not taken out, and not waiting on one taken out
 * that they truly need (a removed "listen" still lets the step listen by itself). */
export function active(bp: Blueprint): Task[] {
  const live = new Set(bp.tasks.filter((t) => !t.off).map((t) => t.id));
  const lift = (ids: number[], seen = new Set<number>()): number[] =>
    ids.flatMap((d) => (live.has(d) ? [d] : seen.has(d) ? [] : (seen.add(d), lift(bp.tasks[d].deps, seen))));
  const liftHard = (ids: number[], seen = new Set<number>()): number[] =>
    ids.flatMap((d) => (live.has(d) ? [d] : seen.has(d) ? [] : (seen.add(d), liftHard(bp.tasks[d].hard, seen))));
  return bp.tasks.filter((t) => live.has(t.id)).map((t) => ({ ...t, deps: [...new Set(lift(t.deps))], hard: [...new Set(liftHard(t.hard))] }));
}

export type Status = "wait" | "run" | "done" | "skip" | "fail";

const over = (s: Status | undefined) => s === "done" || s === "skip" || s === "fail";

/** Tasks that may start now: everything they wait for is over and nothing they need failed. */
export function ready(tasks: Task[], status: Record<number, Status>, heavyRunning: boolean): Task[] {
  return tasks.filter(
    (t) => status[t.id] === "wait" && t.deps.every((d) => over(status[d])) && t.hard.every((d) => status[d] !== "fail") && !(t.heavy && heavyRunning),
  );
}

/** Tasks that can never start because something they need failed. */
export function blocked(tasks: Task[], status: Record<number, Status>): Task[] {
  return tasks.filter((t) => status[t.id] === "wait" && t.hard.some((d) => status[d] === "fail"));
}

/** Which helpers a helper waits for, so the board can say "after Cutting". */
export function waitsFor(tasks: Task[], agent: AgentId): AgentId[] {
  const byId = new Map(tasks.map((t) => [t.id, t]));
  const out: AgentId[] = [];
  for (const t of tasks.filter((x) => x.agent === agent))
    for (const d of t.deps) {
      const other = byId.get(d)?.agent;
      if (other && other !== agent && !out.includes(other)) out.push(other);
    }
  return out;
}

/** How a helper is doing, from its tasks. */
export function agentStatus(statuses: Status[]): Status {
  if (statuses.some((s) => s === "run")) return "run";
  if (statuses.some((s) => s === "fail")) return "fail";
  if (statuses.every((s) => s === "skip")) return "skip";
  if (statuses.every((s) => s === "done" || s === "skip")) return "done";
  return "wait";
}

/** The most light tasks that could run together: shown so "alongside" is honest. */
export function widestStep(tasks: Task[]): number {
  const level = new Map<number, number>();
  for (const t of tasks) level.set(t.id, Math.max(0, ...t.deps.map((d) => (level.get(d) ?? 0) + 1)));
  const counts = new Map<number, number>();
  for (const t of tasks) counts.set(level.get(t.id) ?? 0, (counts.get(level.get(t.id) ?? 0) ?? 0) + 1);
  return Math.max(0, ...counts.values());
}

/** An inspection after a step: what was checked, in words the app can say. */
export interface Check {
  ok: boolean;
  key: string;
  vars?: Record<string, string | number>;
}

const videoTracks = (tl: Timeline) => tl.tracks.filter((t) => t.kind === "video");
const mainEnd = (tl: Timeline) => Math.max(0, ...(videoTracks(tl)[0]?.clips ?? []).map((c) => c.start + c.duration));
const clipsIn = (tl: Timeline) => tl.tracks.reduce((n, t) => n + t.clips.length, 0);
const pictureClips = (tl: Timeline) => videoTracks(tl).flatMap((t) => t.clips);

/** Looks at the project after a step to see that it did what it says.
 * Null when there is nothing to check (opening a window, nothing found). */
export function inspect(step: ChatStep, before: Snapshot, after: Snapshot, r: StepResult): Check | null {
  if (!r.ok) return null;
  const tl = after.timeline;
  const v = step.value ?? "";
  if (r.note === "nothingFound" || r.note === "noCuts") return null;
  switch (step.tool) {
    case "listen":
      return { ok: hasWords(tl), key: "checkWords" };
    case "takes":
    case "pauses":
    case "fillers": {
      // Every clip's length added up: a cut shortens whichever track it was on.
      const length = (t: Timeline) => t.tracks.flatMap((k) => k.clips).reduce((n, c) => n + c.duration, 0);
      const saved = Math.max(mainEnd(before.timeline) - mainEnd(tl), length(before.timeline) - length(tl)) / 705_600_000;
      return { ok: saved > 0, key: "checkShorter", vars: { s: Math.round(saved * 10) / 10 } };
    }
    case "captions":
    case "captionStyle":
      return { ok: hasWords(tl) && !!tl.captions?.enabled, key: "checkCaptions" };
    case "translate":
      return { ok: Object.keys(tl.translations ?? {}).length > 0 && !!tl.captions?.translated, key: "checkTranslated" };
    case "vertical":
      return { ok: tl.settings.height > tl.settings.width, key: "checkVertical" };
    case "cleanVoice": {
      const sound = tl.tracks.flatMap((t) => t.clips).filter((c) => tl.assets[c.asset]?.hasAudio);
      return { ok: sound.length > 0 && sound.every((c) => c.cleanVoice), key: "checkVoice" };
    }
    case "music":
      return { ok: tl.tracks.some((t) => t.name === "Music" && t.clips.length > 0), key: "checkMusic" };
    case "duck": {
      const music = tl.tracks.filter((t) => t.name === "Music" && t.clips.length > 0);
      return { ok: music.length > 0 && music.every((t) => t.duck), key: "checkDuck" };
    }
    case "title":
      return { ok: (tl.titles?.length ?? 0) > (before.timeline.titles?.length ?? 0), key: "checkTitle" };
    case "look":
      if (v === "original") return null;
      return { ok: pictureClips(tl).length > 0 && pictureClips(tl).every((c) => !!c.look), key: "checkLook" };
    case "speed": {
      const want = Math.min(3, Math.max(0.5, Number(v) || 1.5));
      const moving = tl.tracks.flatMap((t) => t.clips).filter((c) => tl.assets[c.asset]?.kind !== "image");
      return { ok: moving.every((c) => Math.abs((c.speed ?? 1) - want) < 0.01), key: "checkSpeed", vars: { n: want } };
    }
    case "transitions": {
      const joins = allJoinClips(tl.tracks);
      const has = (id: string) => !!tl.tracks.flatMap((t) => t.clips).find((c) => c.id === id)?.transition;
      return { ok: v === "none" ? joins.every((id) => !has(id)) : joins.length > 0 && joins.every(has), key: v === "none" ? "checkNoTransitions" : "checkTransitions" };
    }
    case "fadeIn":
    case "fadeOut":
    case "zoomIn":
    case "punchIn":
    case "autoZoom":
      return { ok: pictureClips(tl).some((c) => (c.motion?.keys.length ?? 0) > 0), key: "checkMotion" };
    case "background":
      return { ok: pictureClips(tl).some((c) => !!c.backdrop), key: "checkBackground" };
    case "steady":
      return { ok: pictureClips(tl).some((c) => !!c.steady), key: "checkSteady" };
    case "greenScreen":
      return { ok: pictureClips(tl).some((c) => !!c.greenScreen), key: "checkGreenScreen" };
    case "progressBar":
      return { ok: tl.progress?.place === (v === "top" ? "top" : "bottom"), key: "checkProgress" };
    case "speedCurve": {
      const ramps = pictureClips(tl).filter((c) => !!c.ramp).length;
      return v === "off" ? { ok: ramps < pictureClips(before.timeline).filter((c) => !!c.ramp).length, key: "checkNoRamp" } : { ok: ramps > 0, key: "checkRamp" };
    }
    case "move3d":
      return { ok: pictureClips(tl).some((c) => c.motion?.keys.some((k) => !!k.tiltX || !!k.tiltY || !!k.depth)), key: "checkMotion" };
    case "colourStep":
      return { ok: pictureClips(tl).length > 0 && pictureClips(tl).every((c) => (c.look?.nodes?.length ?? 0) > 0), key: "checkStep" };
    case "particles":
      return { ok: (tl.particles?.length ?? 0) > (before.timeline.particles?.length ?? 0), key: "checkParticles" };
    case "pin":
      return { ok: [...(tl.titles ?? []), ...(tl.stickers ?? [])].some((x) => (x.pin?.keys.length ?? 0) > 0), key: "checkPin" };
    case "group":
      return { ok: Object.keys(tl.groups ?? {}).length > Object.keys(before.timeline.groups ?? {}).length || clipsIn(tl) < clipsIn(before.timeline), key: "checkGroup" };
    case "ungroup":
      return { ok: clipsIn(tl) > clipsIn(before.timeline), key: "checkUngroup" };
    case "plugin":
      return { ok: tl.tracks.flatMap((t) => t.clips).some((c) => (c.plugins?.length ?? 0) > 0), key: "checkPlugin" };
    case "sfx": {
      const count = (s: Snapshot) => s.timeline.tracks.reduce((n, t) => n + t.clips.length, 0);
      return { ok: count(after) > count(before), key: "checkSfx" };
    }
    default:
      return null;
  }
}
