// "Your presenter" (v1.10): what the Rust side reports, and the small
// decisions the panels make from it (what to say about this computer, how
// long a clip may take, error codes in words). Pure, so it can be tested.
import type { Key } from "./i18n";

export type Accel = "cuda" | "rocm" | "mps" | "none";
export type Level = "fast" | "slower" | "lighter" | "notHere";

export interface PresenterFit {
  accel: Accel;
  level: Level;
  /** Seconds of work per second of video (0: can't run here). */
  secondsPerSecond: number;
  /** A talking photo can run here. */
  photo: boolean;
  reason: string | null;
}

export type StepKind = "uv" | "python" | "packages" | "torch" | "models" | "finish";

export interface PackPlan {
  accel: Accel;
  steps: { kind: StepKind; download: number; disk: number }[];
  downloadBytes: number;
  diskBytes: number;
}

export interface PackView {
  installed: boolean;
  outdated: boolean;
  accel: Accel | null;
  bytes: number;
  plan: PackPlan | null;
  /** Why it can't run here: "memory", "card", "cardMemory", "driver", "system". */
  problem: string | null;
  fit: PresenterFit;
}

export interface PresenterPerson {
  id: string;
  name: string;
  created: number;
}

export interface PresenterState {
  pack: PackView;
  people: PresenterPerson[];
  photo: boolean;
  fake: boolean;
}

export interface PresenterDone {
  error: string | null;
  cancelled: boolean;
}

/** Where the new words come from. */
export type WordsSource = { kind: "voice"; profile: string; text: string } | { kind: "recorded" } | { kind: "under" };

/** What to tell the person about this computer before offering the pack. */
export function packVerdict(pack: PackView): { key: Key; canInstall: boolean } {
  if (pack.installed) return { key: "presenterPackReady", canInstall: false };
  if (pack.outdated && pack.plan) return { key: "presenterPackOld", canInstall: true };
  if (!pack.plan) {
    const why: Record<string, Key> = {
      memory: "presenterWhyMemory",
      card: "presenterWhyCard",
      cardMemory: "presenterWhyCardMemory",
      driver: "presenterWhyDriver",
      system: "presenterWhySystem",
      notReady: "presenterWhyNotReady",
    };
    return { key: why[pack.problem ?? "card"] ?? "presenterWhyCard", canInstall: false };
  }
  const key: Record<Accel, Key> = {
    cuda: pack.fit.level === "fast" ? "presenterFitCuda" : "presenterFitCudaSlow",
    rocm: "presenterFitRocm",
    mps: "presenterFitMac",
    none: "presenterWhyCard",
  };
  return { key: key[pack.plan.accel], canInstall: true };
}

/** About how many minutes `seconds` of video take here (at least 1). */
export function minutesFor(seconds: number, secondsPerSecond: number): number {
  if (secondsPerSecond <= 0) return 0;
  return Math.max(1, Math.ceil((seconds * secondsPerSecond + 30) / 60));
}

/** "Setting up 40%" style words for a progress stage. */
export function stageKey(stage: string): Key {
  const base = stage.split(":")[0];
  const keys: Record<string, Key> = {
    uv: "presenterStageUv",
    python: "presenterStagePython",
    packages: "presenterStagePackages",
    torch: "presenterStageTorch",
    models: "presenterStageModels",
    finish: "presenterStageFinish",
    faces: "presenterStageFaces",
    voice: "presenterStageVoice",
    start: "presenterStageStart",
    lips: "presenterStageLips",
    place: "presenterStagePlace",
  };
  return keys[base] ?? "presenterStageLips";
}

const ERRORS: Record<string, Key> = {
  noName: "presenterErrNoName",
  noConsent: "presenterErrNoConsent",
  noTake: "presenterErrNoTake",
  tooShort: "presenterErrTooShort",
  noPack: "presenterErrNoPack",
  packOld: "presenterErrPackOld",
  notHere: "presenterWhyCard",
  system: "presenterWhySystem",
  notReady: "presenterWhyNotReady",
  busy: "presenterErrBusy",
  noClip: "presenterErrNoClip",
  notPicture: "presenterErrNotPicture",
  speed: "presenterErrSpeed",
  noPerson: "presenterErrNoPerson",
  oldPrints: "presenterErrOldPrints",
  notThisPerson: "presenterErrNotThisPerson",
  unsure: "presenterErrUnsure",
  noFace: "presenterErrNoFace",
  noText: "presenterErrNoText",
  notRecording: "presenterErrNotRecording",
  noWords: "presenterErrNoWords",
  photoOff: "presenterErrPhotoOff",
  photoCard: "presenterPhotoNeedsCard",
  photoNotInPack: "presenterErrPhotoNotInPack",
  changed: "presenterErrChanged",
  noGpu: "presenterErrNoGpu",
  outOfMemory: "presenterErrMemory",
  noModel: "presenterErrNoModel",
  noTorch: "presenterErrNoTorch",
  noStart: "presenterErrNoStart",
  noHelper: "presenterErrNoStart",
  stopped: "presenterErrStopped",
  version: "presenterErrPackOld",
  network: "presenterErrNetwork",
  install: "presenterErrInstall",
  helper: "presenterErrStopped",
};

/** The words for a "presenter:<code>" error, if it is one. */
export function presenterErrorKey(e: unknown): Key | null {
  const m = /presenter:([A-Za-z]+)/.exec(String(e));
  return m ? (ERRORS[m[1]] ?? null) : null;
}

/** A clip can have its lips matched: a picture (not a sound) at normal speed. */
export function lipSyncable(kind: string | undefined, speed: number): "ok" | "notPicture" | "speed" | "photo" {
  if (kind === "image") return "photo";
  if (kind !== "video") return "notPicture";
  return speed === 1 ? "ok" : "speed";
}
