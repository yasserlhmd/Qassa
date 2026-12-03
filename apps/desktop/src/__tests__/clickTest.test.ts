import { describe, expect, it } from "vitest";
import { TASKS, isRight, score, weakTasks, type Click, type ClickResult } from "../clickTest";
import { translate } from "../i18n";

const click = (task: string, target: string): Click => ({
  task,
  target,
  right: isRight(TASKS.find((t) => t.id === task)!, target),
  ms: 1000,
  x: 0.5,
  y: 0.5,
});

describe("first-click test", () => {
  it("every task is asked in plain words in both languages, without naming its button", () => {
    for (const t of TASKS) {
      for (const lang of ["en", "ar"] as const) {
        const ask = translate(lang, t.ask);
        expect(ask.length).toBeGreaterThan(10);
        // The ask must not give away the label of the button it tests.
        for (const id of t.right) {
          const labels: Record<string, string> = { captions: "captions", shorts: "shorts", undo: "undo", export: "export", cut: "cut" };
          const key = labels[id];
          if (key) expect(ask.toLowerCase()).not.toContain(translate(lang, key as never).toLowerCase());
        }
      }
    }
  });
  it("scores right first clicks and finds the tasks under 80%", () => {
    const a: ClickResult = { when: "", lang: "en", window: { width: 1, height: 1 }, clicks: [click("captions", "captions"), click("undo", "back")], score: 0 };
    expect(score(a.clicks)).toBe(0.5);
    const b = { ...a, clicks: [click("captions", "captions"), click("undo", "undo")] };
    expect(weakTasks([a, b])).toEqual([{ task: "undo", share: 0.5 }]);
  });
});
