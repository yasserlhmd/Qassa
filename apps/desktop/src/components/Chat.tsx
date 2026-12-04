import { useContext, useEffect, useRef, useState } from "react";
import { api } from "../api";
import { runStep, type ChatPlan, type RunContext, type StepResult } from "../chatRun";
import { stepName, resultText, SUGGESTIONS } from "../chatMath";
import { LangContext, useT } from "../i18n";
import type { Snapshot } from "../types";
import { ChatIcon } from "./Icons";

type Status = "wait" | "run" | "done" | "skip" | "fail";

interface Turn {
  id: number;
  request: string;
  plan: ChatPlan | null;
  status: Status[];
  notes: string[];
  /** How many steps changed the video. */
  undoable: number;
  /** Undo steps there were before the request: Undo all goes back to here. */
  depth: number;
  /** The project revision right after the last step, so Undo all only
   * offers itself while nothing else changed since. */
  after: number | null;
  finished: boolean;
  stopped: boolean;
  undone: boolean;
}

type Ctx = Omit<RunContext, "snap" | "update">;

/** Side panel: say what you want, Qassa shows the steps it understood and then
 * does them with the same edits the buttons make. Nothing is hidden: each
 * step says what happened, and one button undoes the lot. */
export function ChatPanel(p: { hidden: boolean; snap: Snapshot; onSnap: (s: Snapshot) => void; ctx: Ctx; onClose: () => void }) {
  const t = useT();
  const { lang } = useContext(LangContext);
  const [text, setText] = useState("");
  const [turns, setTurns] = useState<Turn[]>([]);
  const [working, setWorking] = useState(false);
  const latest = useRef(p.snap);
  latest.current = p.snap;
  const stop = useRef(false);
  const list = useRef<HTMLOListElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (!p.hidden) input.current?.focus();
  }, [p.hidden]);
  useEffect(() => {
    list.current?.lastElementChild?.scrollIntoView({ block: "end" });
  }, [turns]);

  const change = (id: number, f: (t: Turn) => Turn) => setTurns((all) => all.map((x) => (x.id === id ? f(x) : x)));

  async function ask(request: string, given?: ChatPlan) {
    request = request.trim();
    if (!request || working) return;
    setText("");
    setWorking(true);
    stop.current = false;
    const id = Date.now();
    setTurns((all) => [...all, { id, request, plan: null, status: [], notes: [], undoable: 0, depth: latest.current.undoDepth, after: null, finished: false, stopped: false, undone: false }]);
    try {
      const plan = given ?? (await api.chatPlan(request));
      change(id, (x) => ({ ...x, plan, status: plan.steps.map(() => "wait"), notes: plan.steps.map(() => "") }));
      const ctx: RunContext = {
        ...p.ctx,
        snap: () => latest.current,
        update: (s) => {
          latest.current = s;
          p.onSnap(s);
        },
      };
      let undoable = 0;
      for (let i = 0; i < plan.steps.length; i++) {
        if (stop.current) {
          change(id, (x) => ({ ...x, stopped: true, status: x.status.map((s, j) => (j >= i ? "skip" : s)) }));
          break;
        }
        change(id, (x) => ({ ...x, status: x.status.map((s, j) => (j === i ? "run" : s)) }));
        const r: StepResult = await runStep(plan.steps[i], ctx);
        if (r.ok && r.undoable) undoable++;
        const status: Status = !r.ok ? "fail" : r.note === "nothingFound" || r.note === "noCuts" ? "skip" : "done";
        const note = resultText(t, r);
        change(id, (x) => ({
          ...x,
          undoable,
          after: latest.current.revision,
          status: x.status.map((s, j) => (j === i ? status : s)),
          notes: x.notes.map((n, j) => (j === i ? note : n)),
        }));
      }
    } catch (e) {
      change(id, (x) => ({ ...x, plan: x.plan ?? { steps: [], unknown: [request], by: "rules" }, notes: [String(e)] }));
    } finally {
      change(id, (x) => ({ ...x, finished: true }));
      setWorking(false);
    }
  }

  async function undoAll(turn: Turn) {
    setWorking(true);
    try {
      let s = latest.current;
      while (s.undoDepth > turn.depth && s.canUndo) s = await api.undo();
      latest.current = s;
      p.onSnap(s);
      change(turn.id, (x) => ({ ...x, undone: true }));
    } finally {
      setWorking(false);
    }
  }

  return (
    <aside className="side-panel chat-panel" hidden={p.hidden} data-testid="chat-panel" aria-label={t("chat")}>
      <div className="panel-head">
        <span className="panel-title icon-text">
          <ChatIcon />
          {t("chat")}
        </span>
        <button className="ghost icon-only" onClick={p.onClose} title={t("close")}>
          ✕
        </button>
      </div>
      <div className="panel-body chat-body">
        <button className={turns.length ? "chat-ready small" : "chat-ready"} onClick={() => ask(t("readyRequest"))} disabled={working} data-testid="make-ready">
          <span className="chat-ready-title">{t("ready")}</span>
          {turns.length === 0 && <span className="chat-ready-sub">{t("readyHint")}</span>}
        </button>
        {turns.length === 0 && (
          <>
            <p className="panel-text">{t("chatIntro")}</p>
            <div className="chat-suggestions">
              {SUGGESTIONS[lang].map((s) => (
                <button key={s} className="chat-suggestion" onClick={() => ask(s)} disabled={working} data-testid="chat-suggestion">
                  {s}
                </button>
              ))}
            </div>
            <p className="panel-note">{t("chatPrivacy")}</p>
          </>
        )}
        <ol className="chat-list" ref={list} aria-live="polite">
          {turns.map((turn) => (
            <li key={turn.id} className="chat-turn">
              <div className="chat-me" dir="auto">{turn.request}</div>
              <div className="chat-qassa" data-testid="chat-answer">
                {!turn.plan && <span className="chat-thinking">{t("chatThinking")}</span>}
                {turn.plan && turn.plan.steps.length > 0 && (
                  <>
                    <span className="chat-by">{t(turn.plan.by === "ai" ? "chatByAi" : "chatByRules")}</span>
                    <ol className="chat-steps">
                      {turn.plan.steps.map((step, i) => (
                        <li key={i} className={`chat-step ${turn.status[i]}`} data-testid="chat-step" data-tool={step.tool} data-status={turn.status[i]}>
                          <span className="chat-step-mark" aria-hidden>
                            {turn.status[i] === "done" ? "✓" : turn.status[i] === "fail" ? "!" : turn.status[i] === "skip" ? "–" : turn.status[i] === "run" ? "" : "○"}
                          </span>
                          <span className="chat-step-text">
                            <span>{stepName(t, step)}</span>
                            {turn.notes[i] && <span className="chat-step-note">{turn.notes[i]}</span>}
                          </span>
                        </li>
                      ))}
                    </ol>
                  </>
                )}
                {turn.plan && turn.plan.steps.length === 0 && turn.finished && (
                  <span className="chat-step-note">{turn.notes[0] || t("chatNothing")}</span>
                )}
                {turn.plan && turn.plan.unknown.length > 0 && (
                  <span className="chat-unknown" data-testid="chat-unknown">
                    {t("chatUnknown")} <q dir="auto">{turn.plan.unknown.join(", ")}</q>
                  </span>
                )}
                {!turn.finished && turn.plan && turn.plan.steps.length > 0 && (
                  <button className="ghost chat-stop" onClick={() => (stop.current = true)} data-testid="chat-stop">
                    {t("chatStop")}
                  </button>
                )}
                {turn.finished && turn.stopped && <span className="chat-step-note">{t("chatStopped")}</span>}
                {turn.finished && turn.undoable > 0 && !turn.undone && (
                  <button
                    className="soft chat-undo"
                    onClick={() => undoAll(turn)}
                    disabled={working || p.snap.revision !== turn.after}
                    title={p.snap.revision !== turn.after ? t("chatUndoLater") : undefined}
                    data-testid="chat-undo-all"
                  >
                    {t("chatUndoAll", { n: turn.undoable })}
                  </button>
                )}
                {turn.undone && <span className="chat-step-note">{t("chatUndone")}</span>}
              </div>
            </li>
          ))}
        </ol>
      </div>
      <form
        className="chat-input"
        onSubmit={(e) => {
          e.preventDefault();
          ask(text);
        }}
      >
        <textarea
          ref={input}
          dir="auto"
          rows={2}
          value={text}
          placeholder={t("chatPlaceholder")}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              ask(text);
            }
          }}
          data-testid="chat-input"
        />
        <button className="primary" type="submit" disabled={working || !text.trim()} data-testid="chat-send">
          {t("chatSend")}
        </button>
      </form>
    </aside>
  );
}
