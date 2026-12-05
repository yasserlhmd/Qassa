import { describe, expect, it } from "vitest";
import { dueForCheck, readUpdatePrefs, worthShowing } from "./updateMath";

const now = 1_800_000_000_000;
describe("update checks", () => {
  it("checks at most once a day and never when turned off", () => {
    expect(dueForCheck({}, now)).toBe(true);
    expect(dueForCheck({ lastCheck: now - 1000 }, now)).toBe(false);
    expect(dueForCheck({ lastCheck: now - 25 * 3600_000 }, now)).toBe(true);
    expect(dueForCheck({ lastCheck: now + 3600_000 }, now)).toBe(true);
    expect(dueForCheck({ off: true }, now)).toBe(false);
  });
  it("skips a version the person said no to", () => {
    expect(worthShowing({ skip: "0.2.0" }, "0.2.0")).toBe(false);
    expect(worthShowing({ skip: "0.2.0" }, "0.3.0")).toBe(true);
  });
  it("survives broken saved settings", () => {
    expect(readUpdatePrefs("{oops")).toEqual({});
    expect(readUpdatePrefs(null)).toEqual({});
    expect(readUpdatePrefs("42")).toEqual({});
  });
});
