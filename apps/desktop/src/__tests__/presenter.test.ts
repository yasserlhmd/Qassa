import { describe, expect, it } from "vitest";
import { translate, type Key } from "../i18n";
import { lipSyncable, minutesFor, packVerdict, presenterErrorKey, stageKey, type PackView, type PresenterFit } from "../presenterMath";

const fit = (over: Partial<PresenterFit> = {}): PresenterFit => ({ accel: "cuda", level: "fast", secondsPerSecond: 1, photo: false, reason: null, ...over });
const plan = (accel: PresenterFit["accel"]) => ({ accel, steps: [], downloadBytes: 9e9, diskBytes: 12e9 });
const pack = (over: Partial<PackView> = {}): PackView => ({
  installed: false,
  outdated: false,
  accel: null,
  bytes: 0,
  plan: plan("cuda"),
  problem: null,
  fit: fit(),
  ...over,
});

describe("your presenter", () => {
  it("says what this computer can do before offering the download", () => {
    expect(packVerdict(pack())).toEqual({ key: "presenterFitCuda", canInstall: true });
    expect(packVerdict(pack({ fit: fit({ level: "slower" }) })).key).toBe("presenterFitCudaSlow");
    expect(packVerdict(pack({ plan: plan("rocm") })).key).toBe("presenterFitRocm");
    expect(packVerdict(pack({ plan: plan("mps") })).key).toBe("presenterFitMac");
    expect(packVerdict(pack({ installed: true }))).toEqual({ key: "presenterPackReady", canInstall: false });
    expect(packVerdict(pack({ outdated: true }))).toEqual({ key: "presenterPackOld", canInstall: true });
  });

  it("explains in plain words why it can't run here, and offers nothing", () => {
    for (const [problem, key] of [
      ["memory", "presenterWhyMemory"],
      ["card", "presenterWhyCard"],
      ["cardMemory", "presenterWhyCardMemory"],
      ["driver", "presenterWhyDriver"],
      ["system", "presenterWhySystem"],
      ["notReady", "presenterWhyNotReady"],
      [null, "presenterWhyCard"],
      ["odd", "presenterWhyCard"],
    ] as const) {
      expect(packVerdict(pack({ plan: null, problem }))).toEqual({ key, canInstall: false });
    }
  });

  it("guesses minutes from the device's speed, never less than one", () => {
    expect(minutesFor(60, 1)).toBe(2);
    expect(minutesFor(60, 4)).toBe(5);
    expect(minutesFor(5, 1)).toBe(1);
    expect(minutesFor(60, 0)).toBe(0);
  });

  it("names every progress stage, helper stages included", () => {
    expect(stageKey("torch")).toBe("presenterStageTorch");
    expect(stageKey("lips:load")).toBe("presenterStageLips");
    expect(stageKey("place")).toBe("presenterStagePlace");
    expect(stageKey("whatever")).toBe("presenterStageLips");
  });

  it("turns presenter error codes into words, and leaves others alone", () => {
    expect(presenterErrorKey("presenter:notThisPerson")).toBe("presenterErrNotThisPerson");
    expect(presenterErrorKey(new Error("presenter:outOfMemory"))).toBe("presenterErrMemory");
    expect(presenterErrorKey("presenter:photoCard")).toBe("presenterPhotoNeedsCard");
    expect(presenterErrorKey("presenter:nope")).toBeNull();
    expect(presenterErrorKey("voice:noText")).toBeNull();
  });

  it("only matches lips on a video clip at normal speed; a picture is a talking photo", () => {
    expect(lipSyncable("video", 1)).toBe("ok");
    expect(lipSyncable("video", 2)).toBe("speed");
    expect(lipSyncable("audio", 1)).toBe("notPicture");
    expect(lipSyncable(undefined, 1)).toBe("notPicture");
    expect(lipSyncable("image", 1)).toBe("photo");
  });

  it("has every word in both languages", () => {
    const keys: Key[] = [
      "yourPresenter", "presenterIntro", "presenterTagText", "lipSyncTitle", "lipSyncGo", "op:Match lips", "op:Talking photo",
      "presenterFace_noFace", "presenterFace_many", "presenterFace_unsteady", "ready_aiLabel_aiFace", "devWhyPresenter",
    ];
    const codes = ["noName", "busy", "notThisPerson", "unsure", "noGpu", "outOfMemory", "network", "photoNotInPack", "changed"];
    for (const c of codes) keys.push(presenterErrorKey(`presenter:${c}`)!);
    for (const s of ["uv", "python", "packages", "torch", "models", "finish", "faces", "voice", "start", "lips", "place"]) keys.push(stageKey(s));
    for (const k of keys) {
      expect(k).toBeTruthy();
      const en = translate("en", k, { n: 3 });
      const ar = translate("ar", k, { n: 3 });
      expect(en).not.toBe(k);
      expect(ar).not.toBe(en);
    }
    expect(translate("en", "presenterStageLips", { n: 40 })).toBe("Moving the lips 40%");
  });
});
