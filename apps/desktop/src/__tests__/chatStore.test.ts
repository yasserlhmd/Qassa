import { describe, expect, it } from "vitest";
import { KEEP_CHATS, KEEP_TURNS, loadChat, moveChat, saveChat, settled } from "../chatStore";
import type { Turn } from "../chatTurns";

function box() {
  const m = new Map<string, string>();
  return {
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
    key: (i: number) => [...m.keys()][i] ?? null,
    get length() {
      return m.size;
    },
  };
}
const say = (id: number) => ({ kind: "say", id, request: `ask ${id}`, text: "ok" }) as unknown as Turn;

describe("each video keeps its chat", () => {
  it("comes back, follows a rename, and stays apart from other videos", () => {
    const s = box();
    saveChat("/a", [say(1)], s);
    expect(loadChat("/a", s)).toHaveLength(1);
    expect(loadChat("/b", s)).toEqual([]);
    moveChat("/a", "/b", s);
    expect(loadChat("/a", s)).toEqual([]);
    expect(loadChat("/b", s)).toHaveLength(1);
  });

  it("keeps the newest messages and the newest chats", () => {
    const s = box();
    saveChat("/long", Array.from({ length: KEEP_TURNS + 5 }, (_, i) => say(i)), s, 1);
    expect((loadChat("/long", s)[0] as { id: number }).id).toBe(5);
    for (let i = 0; i < KEEP_CHATS; i++) saveChat(`/v${i}`, [say(i)], s, 10 + i);
    expect(loadChat("/long", s)).toEqual([]);
    expect(loadChat("/v0", s)).toHaveLength(1);
  });

  it("a damaged entry is an empty chat", () => {
    const s = box();
    s.setItem("qassa.chat:/a", "{nope");
    expect(loadChat("/a", s)).toEqual([]);
  });

  it("nothing is still running after a reopen, and an old Undo is not offered", () => {
    const [t] = settled([{ kind: "plan", id: 1, request: "x", ran: true, finished: false, stopped: false, status: { a: "done", b: "run" }, undoable: 2, bp: { tasks: [] } } as unknown as Turn]);
    expect(t).toMatchObject({ finished: true, stopped: true, undoable: 0, status: { a: "done", b: "skip" } });
  });
});
