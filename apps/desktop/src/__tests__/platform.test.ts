import { describe, expect, it } from "vitest";
import { codeFromScan, exportNote, isAndroid, isIos, isPhone, markPhone, offered, isWeb, revealOnComputer } from "../platform";

const ANDROID = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";
const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148";
// An iPad's web view and a Mac's say the same; only the iPad has a touch screen.
const MAC_OR_IPAD = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";

describe("show in folder", () => {
  it("opens the folder on a computer only", async () => {
    const shown: string[] = [];
    const reveal = async (f: string) => void shown.push(f);
    await revealOnComputer("/v/Qassa/Exports/Trip.mp4", false, reveal);
    await revealOnComputer("/phone/Qassa/Exports/Trip.mp4", true, reveal);
    expect(shown).toEqual(["/v/Qassa/Exports/Trip.mp4"]);
  });
  it("stays shut while end-to-end tests run", async () => {
    const shown: string[] = [];
    (globalThis as { __qassaNoOpen?: boolean }).__qassaNoOpen = true;
    try {
      await revealOnComputer("/v/a.mp4", false, async (f) => void shown.push(f));
    } finally {
      delete (globalThis as { __qassaNoOpen?: boolean }).__qassaNoOpen;
    }
    expect(shown).toEqual([]);
  });
});

describe("where an export is found", () => {
  it("names the gallery folder Android put it in", () => {
    expect(exportNote("android", "Movies/Qassa/Trip (1).mp4")).toEqual({ key: "exportedInGalleryAndroid", place: "Movies › Qassa › Trip (1).mp4" });
  });
  it("names the app's folder when the gallery copy was not made, and warns it goes with the app", () => {
    expect(exportNote("android", null)?.key).toBe("exportedInAppAndroid");
    expect(exportNote("android")?.key).toBe("exportedInAppAndroid");
  });
  it("points to Files on iOS and says nothing extra on a computer", () => {
    expect(exportNote("ios", null)?.key).toBe("exportedInFilesIos");
    expect(exportNote("computer", "Movies/Qassa/a.mp4")).toBeNull();
  });
  it("knows Android by its system", () => {
    expect(isAndroid(ANDROID)).toBe(true);
    expect(isAndroid(IPHONE)).toBe(false);
    expect(isAndroid(LINUX)).toBe(false);
  });
});

describe("phone or computer", () => {
  it("knows a phone by its system", () => {
    expect(isPhone(ANDROID, "")).toBe(true);
    expect(isPhone(IPHONE, "", 5)).toBe(true);
    expect(isPhone(LINUX, "", 0)).toBe(false);
  });
  it("tells an iPad from a Mac by its touch screen", () => {
    expect(isPhone(MAC_OR_IPAD, "", 5)).toBe(true);
    expect(isPhone(MAC_OR_IPAD, "", 0)).toBe(false);
    expect(isIos(MAC_OR_IPAD, 5)).toBe(true);
    expect(isIos(MAC_OR_IPAD, 0)).toBe(false);
    expect(isIos(IPHONE, 5)).toBe(true);
    expect(isIos(ANDROID, 5)).toBe(false);
  });
  it("can be forced from the address, to try the phone layout on a computer", () => {
    expect(isPhone(LINUX, "?phone=1")).toBe(true);
    expect(isPhone(ANDROID, "?phone=0")).toBe(false);
    expect(isPhone(LINUX, "?x=1&phone=1")).toBe(true);
  });
  it("marks the page for the phone layout", () => {
    const root = { classList: new Set<string>() } as unknown as HTMLElement;
    const list = root.classList as unknown as Set<string>;
    Object.assign(list, { toggle: (c: string, on: boolean) => (on ? list.add(c) : list.delete(c)) });
    expect(markPhone(root)).toBe(isPhone());
  });
});

describe("pairing by scanning", () => {
  it("reads the code from the computer's QR", () => {
    expect(codeFromScan("qassa://pair/123456789")).toBe("123456789");
    expect(codeFromScan("  QASSA://pair/123 456 789\n")).toBe("123456789");
  });
  it("takes the digits themselves too, as other QR apps show them", () => {
    expect(codeFromScan("123-456-789")).toBe("123456789");
    expect(codeFromScan("١٢٣٤٥٦٧٨٩")).toBe("123456789");
  });
  it("turns down anything else", () => {
    expect(codeFromScan("https://example.com/123456789")).toBeNull();
    expect(codeFromScan("qassa://pair/12345")).toBeNull();
    expect(codeFromScan("qassa://open/123456789")).toBeNull();
    expect(codeFromScan("")).toBeNull();
  });
});

describe("what a phone offers", () => {
  it("leaves out copied voices and moved lips, which need programs a phone does not have", () => {
    for (const id of ["home-voice", "home-presenter", "changeVoice", "lipSync", "fix-word-mine", "speak", "shortcuts"]) {
      expect(offered(id, true)).toBe(false);
      expect(offered(id, false)).toBe(true);
    }
    expect(offered("freeze", true)).toBe(true);
    expect(offered("home-brand", true)).toBe(true);
  });
});

describe("what the browser preview offers", () => {
  it("leaves heavy AI and recorders to the desktop app, and keeps editing", () => {
    for (const id of ["home-voice", "home-presenter", "home-ai", "changeVoice", "lipSync", "speak", "voice", "stage3d"]) {
      expect(offered(id, false, true)).toBe(false);
      expect(offered(id, false, false)).toBe(true);
    }
    for (const id of ["freeze", "marker", "postKit", "home-brand", "home-device", "shortcuts"]) expect(offered(id, false, true)).toBe(true);
  });

  it("is off unless the browser version started the app", () => {
    expect(isWeb()).toBe(false);
  });
});
