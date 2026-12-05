import { describe, expect, it } from "vitest";
import { profileLabel, swatchesFor } from "./brandMath";
import { DEFAULT_BRAND } from "./types";

describe("brand helpers", () => {
  it("names a profile by name, handle, then number", () => {
    const n = (k: number) => `Brand ${k}`;
    expect(profileLabel({ id: "p1", name: "Client", brand: DEFAULT_BRAND }, 0, n)).toBe("Client");
    expect(profileLabel({ id: "p1", name: " ", brand: { ...DEFAULT_BRAND, handle: "@me" } }, 0, n)).toBe("@me");
    expect(profileLabel({ id: "p2", name: "", brand: DEFAULT_BRAND }, 1, n)).toBe("Brand 2");
  });
  it("puts the brand's colours first without repeats", () => {
    expect(swatchesFor({ ...DEFAULT_BRAND, colours: ["#AA0000", "#ffffff"] }, ["#ffffff", "#000000"])).toEqual(["#aa0000", "#ffffff", "#000000"]);
    expect(swatchesFor(DEFAULT_BRAND, ["#000000"])).toEqual(["#000000"]);
  });
});
