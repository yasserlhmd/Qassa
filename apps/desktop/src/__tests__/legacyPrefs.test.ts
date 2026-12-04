import { describe, expect, it } from "vitest";
import { carryOverOldPrefs } from "../legacyPrefs";

function memory(init: Record<string, string>): Storage {
  const m = new Map(Object.entries(init));
  return {
    get length() { return m.size; },
    key: (i: number) => [...m.keys()][i] ?? null,
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
    clear: () => m.clear(),
  };
}

describe("choices saved before the rename", () => {
  it("carry over once and never overwrite newer ones", () => {
    const s = memory({ "sard.lang": "ar", "sard.tips.done": "1", "sard.export": "{}", "qassa.export": '{"fps":30}', other: "x" });
    carryOverOldPrefs(s);
    expect(s.getItem("qassa.lang")).toBe("ar");
    expect(s.getItem("qassa.tips.done")).toBe("1");
    expect(s.getItem("qassa.export")).toBe('{"fps":30}');
    expect(s.getItem("qassa.other")).toBeNull();
  });
});
