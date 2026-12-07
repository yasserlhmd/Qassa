import { describe, expect, it } from "vitest";
import { popCap } from "./popFit";

describe("popCap", () => {
  it("leaves a pop-over that fits alone", () => {
    expect(popCap(40, 500)).toBeNull();
    expect(popCap(8, 500)).toBeNull();
  });
  it("caps one that starts above the window so its top is 8 px down", () => {
    // The CI window case: a 461 px pop-over whose bottom sits at 422 px.
    expect(popCap(-39, 422)).toBe(414);
  });
  it("never squeezes below 120 px", () => {
    expect(popCap(-300, 60)).toBe(120);
  });
});
