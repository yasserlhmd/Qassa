import { active, blocked, inspect, ready, type Blueprint, type Check, type Status, type Task } from "./agents";
import { runStep, type RunContext, type StepResult } from "./chatRun";
import type { Snapshot } from "./types";

/** Runs a plan with its helpers: each helper does its own steps one after
 * another, helpers work at the same time when nothing they touch overlaps,
 * and only one heavy job (listening, reframing, a voice) runs at a time.
 * Every step is checked after it runs. Changes still reach the video one
 * command at a time through the engine, so Undo stays exact. */

export interface TaskUpdate {
  id: number;
  status: Status;
  result?: StepResult;
  check?: Check | null;
  /** The task that failed, for a task that could not start because of it. */
  blockedBy?: number;
}

export interface RunOptions {
  /** Light tasks running together at most. */
  parallel?: number;
  shouldStop: () => boolean;
  onUpdate: (u: TaskUpdate) => void;
}

export async function runBlueprint(bp: Blueprint, ctx: RunContext, o: RunOptions): Promise<{ undoable: number; stopped: boolean }> {
  const tasks = active(bp);
  const status: Record<number, Status> = Object.fromEntries(tasks.map((t) => [t.id, "wait" as Status]));
  const running = new Map<number, Promise<void>>();
  const limit = Math.max(1, o.parallel ?? 3);
  let undoable = 0;
  let stopped = false;
  // Tasks that could not start count as failed for whatever waits on them.
  const cannot = new Set<number>();
  const view = (): Record<number, Status> => ({ ...status, ...Object.fromEntries([...cannot].map((id) => [id, "fail" as Status])) });

  // Results can come back out of order when two helpers work at once; the
  // engine's revision says which snapshot is newer.
  const guarded: RunContext = {
    ...ctx,
    update: (s: Snapshot) => {
      if (s.revision >= ctx.snap().revision) ctx.update(s);
    },
  };

  const set = (u: TaskUpdate) => {
    status[u.id] = u.status;
    o.onUpdate(u);
  };

  const start = (task: Task) => {
    set({ id: task.id, status: "run" });
    const before = ctx.snap();
    const job = runStep(task.step, guarded)
      .catch((e): StepResult => ({ ok: false, error: String(e) }))
      .then((r) => {
        if (r.ok && r.undoable) undoable++;
        const check = inspect(task.step, before, ctx.snap(), r);
        const skipped = r.ok && (r.note === "nothingFound" || r.note === "noCuts" || r.note === "alreadyThere");
        const st: Status = !r.ok || (check && !check.ok) ? "fail" : skipped ? "skip" : "done";
        running.delete(task.id);
        set({ id: task.id, status: st, result: r, check });
      });
    running.set(task.id, job);
  };

  for (;;) {
    for (let b = blocked(tasks, view()); b.length; b = blocked(tasks, view()))
      for (const t of b) {
        cannot.add(t.id);
        const v = view();
        set({ id: t.id, status: "skip", blockedBy: t.hard.find((d) => v[d] === "fail") });
      }
    if (o.shouldStop()) {
      stopped = stopped || tasks.some((t) => status[t.id] === "wait");
      for (const t of tasks) if (status[t.id] === "wait") set({ id: t.id, status: "skip" });
    } else {
      const heavyRunning = [...running.keys()].some((id) => tasks.find((t) => t.id === id)?.heavy);
      let heavyStarted = heavyRunning;
      for (const t of ready(tasks, view(), heavyRunning)) {
        if (running.size >= limit) break;
        if (t.heavy) {
          if (heavyStarted) continue;
          heavyStarted = true;
        }
        start(t);
      }
    }
    if (running.size === 0) break;
    await Promise.race(running.values());
  }
  return { undoable, stopped };
}
