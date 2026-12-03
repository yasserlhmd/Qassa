import { describe, expect, it } from "vitest";
import { clock, momentSpan, niceSize } from "../shortsMath";
import { TICKS_PER_SECOND } from "../types";

const s = (x: number) => x * TICKS_PER_SECOND;

describe("shorts panel text", () => {
  it("shows times like a player", () => {
    expect(clock(0)).toBe("0:00");
    expect(clock(s(65.4))).toBe("1:05");
    expect(clock(-5)).toBe("0:00");
  });
  it("describes a moment's place and length", () => {
    expect(momentSpan({ start: s(41), end: s(75) })).toBe("0:41–1:15 · 34 s");
    expect(momentSpan({ start: s(0), end: s(20) }, "ث")).toBe("0:00–0:20 · 20 ث");
  });
  it("gives download sizes in words people know", () => {
    expect(niceSize(2_497_280_256)).toBe("2.5 GB");
    expect(niceSize(574_041_195)).toBe("574 MB");
  });
});
