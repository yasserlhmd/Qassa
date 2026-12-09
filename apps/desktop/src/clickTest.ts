// The first-click test. Research on first clicks (Bob Bailey; MeasuringU,
// more than 1,000 people) found that about 87% of tasks succeed after a right
// first click and about 46% after a wrong one. So before each release, five
// people get these tasks, with no button names given, and Qassa records where
// they would click first. Any task under 80% right points at a screen to fix.
import type { Key } from "./i18n";

export interface Task {
  id: string;
  /** What the person is asked, in plain words with no button names. */
  ask: Key;
  /** Where a right first click lands: elements with these data-testid values. */
  right: string[];
}

export const TASKS: Task[] = [
  { id: "pauses", ask: "ctAskPauses", right: ["text", "next-step-go", "remove-pauses", "job-edit", "do-for-me"] },
  { id: "captions", ask: "ctAskCaptions", right: ["captions", "job-words"] },
  { id: "vertical", ask: "ctAskVertical", right: ["make-vertical", "next-step-go", "job-edit"] },
  { id: "shorts", ask: "ctAskShorts", right: ["shorts", "job-edit"] },
  { id: "cut", ask: "ctAskCut", right: ["cut"] },
  { id: "undo", ask: "ctAskUndo", right: ["undo"] },
  { id: "export", ask: "ctAskExport", right: ["export", "next-step-go"] },
  { id: "back", ask: "ctAskBack", right: ["back"] },
];

export interface Click {
  task: string;
  /** The data-testid under the pointer, or a short description of what was there. */
  target: string;
  right: boolean;
  /** Milliseconds from showing the task to the click. */
  ms: number;
  /** Where, as a share of the window (0..1), for a heat map later. */
  x: number;
  y: number;
}

export interface ClickResult {
  when: string;
  lang: string;
  window: { width: number; height: number };
  clicks: Click[];
  /** Share of right first clicks, 0..1. */
  score: number;
}

/** Names what an element is: its own or its nearest data-testid, else its tag and text. */
export function describeTarget(el: Element | null): string {
  if (!el) return "nothing";
  const tagged = el.closest("[data-testid]");
  if (tagged) return tagged.getAttribute("data-testid") ?? "?";
  const text = (el.textContent ?? "").trim().slice(0, 24);
  return `${el.tagName.toLowerCase()}${text ? `: ${text}` : ""}`;
}

export function isRight(task: Task, target: string): boolean {
  return task.right.includes(target);
}

export function score(clicks: Click[]): number {
  return clicks.length ? clicks.filter((c) => c.right).length / clicks.length : 0;
}

/** Tasks a group of testers got right less than 80% of the time: the screens to fix. */
export function weakTasks(results: ClickResult[], threshold = 0.8): { task: string; share: number }[] {
  const out: { task: string; share: number }[] = [];
  for (const t of TASKS) {
    const clicks = results.flatMap((r) => r.clicks.filter((c) => c.task === t.id));
    if (!clicks.length) continue;
    const share = clicks.filter((c) => c.right).length / clicks.length;
    if (share < threshold) out.push({ task: t.id, share });
  }
  return out;
}
