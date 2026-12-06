import { describe, expect, it } from "vitest";
import { codeFromScan, isPhone, markPhone, offered } from "../platform";

const ANDROID = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";

describe("phone or computer", () => {
  it("knows a phone by its system", () => {
    expect(isPhone(ANDROID, "")).toBe(true);
    expect(isPhone("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)", "")).toBe(true);
    expect(isPhone(LINUX, "")).toBe(false);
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
