// Where every editor tool lives (docs/UX.md, "Where things live").
//
// The editor has two kinds of tools, kept apart so each has one place:
//   - Project tools, grouped by the job an editor is doing, in the order a
//     video is made: Media → Edit → Text → Audio → Look → Publish. The rail
//     picks the job; the bar shows that job's tools.
//   - Clip tools (Layout, Crop, Motion, Speed, Volume, Cut, Delete) act on
//     the chosen clip, so they sit together on the other side of Play.
// Each job also has one "Do it for me" request for Ask Qassa, so the same
// job can be done by hand, by Qassa, or Qassa first and fine-tuned by hand.

import type { Key } from "./i18n";

export type Job = "media" | "edit" | "words" | "audio" | "look" | "publish";

/** Project tools. The id is the button's test id (data-testid or data-more). */
export type ProjectTool =
  | "library" | "add-scenes" | "stage3d"
  | "text" | "shorts" | "make-vertical" | "freeze" | "marker"
  | "captions" | "titles"
  | "music" | "voice" | "speak" | "changeVoice" | "lipSync"
  | "look" | "background" | "style" | "effects"
  | "finish-check" | "cover" | "postKit" | "checkClips";

export type ClipTool = "layout" | "crop" | "motion" | "speed" | "volume" | "cut" | "delete";

export interface JobDef {
  id: Job;
  /** Rail label and its one-line hint. */
  name: Key;
  hint: Key;
  tools: ProjectTool[];
  /** What "Do it for me" asks Ask Qassa (shown as a plan first). */
  ask: Key;
}

export const JOBS: readonly JobDef[] = [
  { id: "media", name: "jobMedia", hint: "jobMediaHint", tools: ["library", "add-scenes", "stage3d"], ask: "askMedia" },
  { id: "edit", name: "jobEdit", hint: "jobEditHint", tools: ["text", "shorts", "make-vertical", "freeze", "marker"], ask: "askEdit" },
  { id: "words", name: "jobWords", hint: "jobWordsHint", tools: ["captions", "titles"], ask: "askWords" },
  { id: "audio", name: "jobAudio", hint: "jobAudioHint", tools: ["music", "voice", "speak", "changeVoice", "lipSync"], ask: "askAudio" },
  { id: "look", name: "jobLook", hint: "jobLookHint", tools: ["look", "background", "style", "effects"], ask: "askLook" },
  { id: "publish", name: "jobPublish", hint: "jobPublishHint", tools: ["finish-check", "cover", "postKit", "checkClips"], ask: "askPublish" },
];

export const CLIP_TOOLS: readonly ClipTool[] = ["layout", "crop", "motion", "speed", "volume", "cut", "delete"];

/** The job a project tool belongs to. */
export function jobOf(tool: string): Job | null {
  return JOBS.find((j) => (j.tools as string[]).includes(tool))?.id ?? null;
}

/** Tools that run on-device AI (shown with a spark, so people know what Qassa makes for them). */
export const AI_TOOLS: ReadonlySet<ProjectTool> = new Set<ProjectTool>([
  "add-scenes", "stage3d", "text", "shorts", "make-vertical", "captions", "music", "speak", "changeVoice", "lipSync", "background", "style", "cover", "postKit",
]);

/** Which job a panel belongs to, so opening a panel from anywhere (Next step,
 * Ask Qassa, a key) also shows its job's tools. */
export function jobOfPanel(panel: string | null): Job | null {
  if (!panel) return null;
  if (panel === "ready") return "publish";
  return jobOf(panel);
}

const KEY = "qassa.job";
export const DEFAULT_JOB: Job = "edit";

export function savedJob(store: Pick<Storage, "getItem"> | null = safeStorage()): Job {
  const v = store?.getItem(KEY);
  return JOBS.some((j) => j.id === v) ? (v as Job) : DEFAULT_JOB;
}

export function saveJob(job: Job, store: Pick<Storage, "setItem"> | null = safeStorage()): void {
  try {
    store?.setItem(KEY, job);
  } catch {
    /* storage unavailable */
  }
}

function safeStorage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

/** Ways to start a video on Home, split by what the person already has. */
export type StartWay = "edit-clips" | "prompter" | "idea" | "no-filming" | "ad" | "episode";
export const START_WAYS: readonly { group: "have" | "make"; id: StartWay; testid: string; ai: boolean }[] = [
  { group: "have", id: "edit-clips", testid: "new-video", ai: false },
  { group: "have", id: "prompter", testid: "home-prompter", ai: false },
  { group: "make", id: "idea", testid: "make-from-idea", ai: true },
  { group: "make", id: "no-filming", testid: "make-no-filming", ai: true },
  { group: "make", id: "ad", testid: "make-ad", ai: true },
  { group: "make", id: "episode", testid: "new-episode", ai: false },
];
