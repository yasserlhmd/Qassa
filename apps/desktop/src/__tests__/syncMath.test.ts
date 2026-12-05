import { describe, expect, it } from "vitest";
import { deviceState, percent, planPrefs, readCode, showCode } from "../syncMath";
import type { SyncDevice } from "../api";

const dev = (p: Partial<SyncDevice>): SyncDevice => ({ id: "x", name: "Laptop", platform: "linux", me: false, online: false, lastSync: null, problem: null, ...p });

describe("pairing codes", () => {
  it("reads codes however they are typed", () => {
    expect(readCode("123 456 789")).toBe("123456789");
    expect(readCode("123-456-789")).toBe("123456789");
    expect(readCode("١٢٣ ٤٥٦ ٧٨٩")).toBe("123456789");
    expect(readCode("۱۲۳۴۵۶۷۸۹")).toBe("123456789");
    expect(readCode("12345678")).toBeNull();
    expect(readCode("12345678x")).toBeNull();
  });
  it("shows codes in threes", () => {
    expect(showCode("123456789")).toBe("123 456 789");
    expect(showCode("12345")).toBe("123 45");
  });
});

describe("device list", () => {
  it("says how each device is doing", () => {
    expect(deviceState(dev({ me: true }))).toBe("me");
    expect(deviceState(dev({ online: true, lastSync: 5 }))).toBe("synced");
    expect(deviceState(dev({ online: false, lastSync: 5 }))).toBe("offline");
    expect(deviceState(dev({}))).toBe("never");
  });
  it("shows download progress only while downloading", () => {
    expect(percent(0, 0)).toBeNull();
    expect(percent(50, 200)).toBe(25);
    expect(percent(300, 200)).toBe(100);
  });
});

describe("shared settings", () => {
  it("shares what changed here", () => {
    const r = planPrefs({ "qassa.lang": "ar" }, { "qassa.lang": "en" }, { "qassa.lang": "en" });
    expect(r.share).toEqual({ "qassa.lang": "ar" });
    expect(r.take).toEqual({});
    expect(r.seen["qassa.lang"]).toBe("ar");
  });
  it("takes what changed on another device", () => {
    const r = planPrefs({ "qassa.lang": "en" }, { "qassa.lang": "ar", other: "x" }, { "qassa.lang": "en" });
    expect(r.take).toEqual({ "qassa.lang": "ar" });
    expect(r.share).toEqual({});
  });
  it("a device that just joined takes the group's settings instead of pushing its defaults", () => {
    const r = planPrefs({ "qassa.lang": "en" }, { "qassa.lang": "ar" }, {});
    expect(r.share).toEqual({});
    expect(r.take).toEqual({ "qassa.lang": "ar" });
  });
  it("a first run shares local settings and leaves agreed ones alone", () => {
    expect(planPrefs({ "qassa.lang": "ar" }, {}, {}).share).toEqual({ "qassa.lang": "ar" });
    const same = planPrefs({ "qassa.lang": "ar" }, { "qassa.lang": "ar" }, { "qassa.lang": "ar" });
    expect(same.share).toEqual({});
    expect(same.take).toEqual({});
  });
});
