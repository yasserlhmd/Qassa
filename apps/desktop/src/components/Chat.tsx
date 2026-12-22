import { useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api } from "../api";
import { type ChatPlan, type RunContext } from "../chatRun";
import { stepName, resultText, SUGGESTIONS } from "../chatMath";
import { active, agentStatus, compile, merge, waitsFor, widestStep, AGENTS, type AgentId, type Blueprint, type Mode, type Status } from "../agents";
import { runBlueprint } from "../agentRun";
import { loadChat, saveChat, savedMode, saveMode } from "../chatStore";
import { newPlanTurn, turnId, type DebugTurn, type PlanTurn, type SayTurn, type Turn } from "../chatTurns";
import { investigators, report, type Finding, type Topic } from "../investigate";
import { LangContext, useT, type Key } from "../i18n";
import { readIntent } from "../intent";
import { isPhone, isWeb, offered } from "../platform";
import { followUps, runReply, splitForDevice, SLASH_REQUESTS, WEB_TOOLS } from "../replyMath";
import { formatClock, timelineEnd, type Snapshot, type Time } from "../types";
import { Composer, type AddItem, type SlashItem } from "./Composer";
import { ChatIcon, PlusIcon } from "./Icons";
import { Mark } from "./Logo";
import { SayBubble } from "./SayBubble";
import "../chat.css";

type Ctx = Omit<RunContext, "snap" | "update">;
/** A request handed to the chat. `run`: in the person's own mode, not always as a plan. */
export interface Ask {
  text: string;
  n: number;
  run?: boolean;
}

type TunePanel = "captions" | "titles" | "music";
const TUNES: [TunePanel, Key, string[]][] = [
  ["captions", "vibeTuneCaptions", ["captions", "captionStyle", "translate"]],
  ["titles", "vibeTuneTitles", ["title"]],
  ["music", "vibeTuneMusic", ["music"]],
];

/** Steps that only open a window or a panel: a plan to look at first would be one click too many. */
const OPENS = new Set(["export", "cover", "shorts"]);

/** The chat of one video: say what you want, in one of three modes. Plan
 * lists the smallest steps and changes nothing; Action runs a plan exactly,
 * with helpers that work side by side and a check after every step; Debug
 * investigates a problem and finds its most likely cause. Nothing is
 * hidden: a live checklist says what is done, what runs now and what is
 * next, and one button undoes a whole run. The chat is kept with its video. */
export function ChatPanel(p: {
  hidden: boolean;
  /** Beside the video for good (the chat view), not a panel that closes. */
  docked: boolean;
  snap: Snapshot;
  onSnap: (s: Snapshot) => void;
  ctx: Ctx;
  onClose: () => void;
  ask?: Ask | null;
  /** What was said before this video existed. */
  said?: SayTurn[];
  add: AddItem[];
  onAddClips: () => void;
  /** Clips are being added right now. */
  adding: boolean;
  onPlay: (on: boolean) => void;
  /** Opens the panel that fine-tunes what a run just made. */
  onTune: (panel: TunePanel) => void;
  onNewVideo: (request: string) => void;
  onBusy: (busy: boolean) => void;
}) {
  const t = useT();
  const { lang } = useContext(LangContext);
  const web = isWeb();
  const [mode, setModeState] = useState<Mode>(savedMode);
  const [text, setText] = useState("");
  const path = p.snap.projectPath;
  const [turns, setTurns] = useState<Turn[]>(() => [...loadChat(path), ...(p.said ?? [])]);
  const [working, setWorking] = useState(false);
  /** An edit asked for before there were clips. */
  const [pending, setPending] = useState<string | null>(null);
  const latest = useRef(p.snap);
  latest.current = p.snap;
  const stop = useRef(false);
  const list = useRef<HTMLOListElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const turnsRef = useRef(turns);
  turnsRef.current = turns;

  const setMode = (m: Mode) => {
    setModeState(m);
    saveMode(m);
  };

  useEffect(() => saveChat(path, turns), [path, turns]);
  const { onBusy } = p;
  useEffect(() => onBusy(working), [working, onBusy]);
  useEffect(() => {
    // On a phone the keyboard would cover the video: it opens on a tap.
    if (!p.hidden && !isPhone()) input.current?.focus();
  }, [p.hidden, mode]);
  // The newest words stay in sight, also when the answer or the panel changes
  // size later; scrolling up to read stops that until the next turn.
  useEffect(() => {
    const el = list.current;
    const body = el?.parentElement;
    if (!el || !body || p.hidden || turns.length === 0) return;
    let follow = true;
    let top = 0;
    const down = () => { if (follow) body.scrollTop = body.scrollHeight; };
    const onScroll = () => {
      const near = body.scrollHeight - body.scrollTop - body.clientHeight < 40;
      follow = near || (follow && body.scrollTop >= top);
      top = body.scrollTop;
    };
    down();
    const ro = new ResizeObserver(down);
    ro.observe(el);
    ro.observe(body);
    body.addEventListener("scroll", onScroll);
    return () => {
      ro.disconnect();
      body.removeEventListener("scroll", onScroll);
    };
  }, [turns, p.hidden]);

  const change = <T extends Turn>(id: number, f: (t: T) => T) => setTurns((all) => all.map((x) => (x.id === id ? f(x as T) : x)));
  const say = (request: string, words: string, offer?: SayTurn["offer"]) => setTurns((all) => [...all, { kind: "say", id: turnId(), request, text: words, offer }]);

  const take = (s: Snapshot) => {
    latest.current = s;
    p.onSnap(s);
  };
  const runCtx = (): RunContext => ({ ...p.ctx, snap: () => latest.current, update: take });
  const isEmpty = (s: Snapshot) => s.timeline.tracks.every((tr) => tr.clips.length === 0) && !(s.timeline.stages ?? []).length;
  const empty = isEmpty(p.snap);

  /** The last plan that hasn't run yet: Plan mode adds to it. */
  const openPlan = (): PlanTurn | null => {
    const last = turnsRef.current[turnsRef.current.length - 1];
    return last && last.kind === "plan" && !last.ran && last.bp && last.bp.tasks.length > 0 && !last.error && !last.closed ? last : null;
  };

  // A request from outside the message box: the opening screen's (in the mode
  // chosen there), or a job's "Do it for me" (always a plan first).
  const asked = useRef(0);
  useEffect(() => {
    const a = p.ask;
    if (!a || a.n === asked.current) return;
    asked.current = a.n;
    if (a.run) return void submit(a.text);
    setMode("plan");
    void plan(a.text, false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.ask]);

  // Clips arrived: what was asked before they were there is done now.
  useEffect(() => {
    if (!pending || empty || working || p.adding) return;
    setPending(null);
    void plan(pending, mode === "action");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pending, empty, working, p.adding]);

  async function submit(request: string) {
    request = request.trim();
    if (!request || working) return;
    setText("");
    const none = isEmpty(latest.current);
    const intent = readIntent(request, { footage: !none });
    switch (intent.kind) {
      case "say":
        return say(request, t(intent.what === "hello" ? "sayHelloVideo" : intent.what === "thanks" ? "sayThanks" : "sayHelp"));
      case "do":
        return act(request, intent.what);
      case "idea":
      case "maker":
        return say(request, t("sayNewVideo"), "newVideo");
      case "scene":
        if (!offered("stage3d")) return say(request, t("sayScene3dElsewhere"));
        return plan(request, mode === "action");
    }
    if (none) {
      setPending(request);
      return say(request, t("sayNeedClipsHere"), "addClips");
    }
    if (mode === "debug" || intent.kind === "debug") return investigate(request);
    return plan(request, mode === "action");
  }

  /** Short words that are not edits: undo, play, yes. */
  async function act(request: string, what: "undo" | "redo" | "play" | "pause" | "yes" | "no") {
    if (what === "play" || what === "pause") {
      p.onPlay(what === "play");
      return say(request, t(what === "play" ? "sayPlaying" : "sayPaused"));
    }
    if (what === "yes" || what === "no") {
      const waiting = openPlan();
      if (what === "no") return say(request, t("sayNo"));
      return waiting ? runPlan(waiting) : say(request, t("sayNoPlan"));
    }
    const s = latest.current;
    if (what === "undo" ? !s.canUndo : !s.canRedo) return say(request, t("sayNothingUndo"));
    take(await (what === "undo" ? api.undo() : api.redo()));
    say(request, t(what === "undo" ? "sayUndone" : "sayRedone"));
  }

  async function plan(request: string, andRun: boolean, given?: ChatPlan) {
    setWorking(true);
    const adding = !andRun && !given ? openPlan() : null;
    const id = adding?.id ?? turnId();
    if (adding) change<PlanTurn>(id, (x) => ({ ...x, request: `${x.request}\n${request}` }));
    else setTurns((all) => [...all, newPlanTurn(id, request, latest.current.undoDepth)]);
    try {
      const got = given ?? (await api.chatPlan(request));
      const by = got.by === "ai" ? "ai" : "rules";
      const { can, cannot } = splitForDevice(got.steps, web);
      const elsewhere = cannot.map((s) => stepName(t, s));
      const bp = adding?.bp ? merge(adding.bp, can, latest.current, got.unknown, by) : compile(can, latest.current, got.unknown, by);
      change<PlanTurn>(id, (x) => ({
        ...x,
        bp,
        elsewhere: [...new Set([...(x.elsewhere ?? []), ...elsewhere])],
        status: Object.fromEntries(bp.tasks.map((k) => [k.id, "wait" as Status])),
      }));
      const onlyOpens = bp.tasks.length > 0 && bp.tasks.every((k) => OPENS.has(k.step.tool));
      if (bp.tasks.length > 0 && (andRun || onlyOpens)) await execute(id, bp);
    } catch (e) {
      change<PlanTurn>(id, (x) => ({ ...x, error: String(e), finished: true }));
    } finally {
      setWorking(false);
    }
  }

  /** Action: runs exactly the plan shown. */
  async function execute(id: number, bp: Blueprint) {
    setWorking(true);
    stop.current = false;
    const was: Time = timelineEnd(latest.current.timeline);
    change<PlanTurn>(id, (x) => ({ ...x, ran: true, was, depth: latest.current.undoDepth }));
    try {
      const r = await runBlueprint(bp, runCtx(), {
        shouldStop: () => stop.current,
        onUpdate: (u) =>
          change<PlanTurn>(id, (x) => ({
            ...x,
            after: latest.current.revision,
            status: { ...x.status, [u.id]: u.status },
            notes: u.result ? { ...x.notes, [u.id]: resultText(t, u.result) } : x.notes,
            checks: u.check !== undefined ? { ...x.checks, [u.id]: u.check } : x.checks,
            blockedBy: u.blockedBy !== undefined ? { ...x.blockedBy, [u.id]: u.blockedBy } : x.blockedBy,
          })),
      });
      change<PlanTurn>(id, (x) => ({ ...x, undoable: r.undoable, stopped: r.stopped, after: latest.current.revision }));
    } finally {
      change<PlanTurn>(id, (x) => ({ ...x, finished: true, now: timelineEnd(latest.current.timeline) }));
      setWorking(false);
    }
  }

  /** Stop: no new step starts, and a long one that can be stopped is. */
  function halt() {
    stop.current = true;
    if (web) return;
    for (const cancel of [api.cancelCaptions, api.cancelVertical, api.ttsCancel]) cancel().catch(() => {});
  }

  async function runPlan(turn: PlanTurn) {
    if (!turn.bp || working) return;
    setMode("action");
    await execute(turn.id, turn.bp);
  }

  function toggle(turn: PlanTurn, taskId: number) {
    if (!turn.bp || turn.ran) return;
    const bp = { ...turn.bp, tasks: turn.bp.tasks.map((k) => (k.id === taskId ? { ...k, off: !k.off } : k)) };
    change<PlanTurn>(turn.id, (x) => ({ ...x, bp }));
  }

  async function investigate(request: string) {
    setWorking(true);
    const id = turnId();
    setTurns((all) => [...all, { kind: "debug", id, request, topics: null, by: "rules", looking: {}, report: null }]);
    try {
      const found = await api.chatDiagnose(request);
      const topics = found.topics.filter((x): x is Topic => ["sound", "captions", "picture", "size", "timing", "files", "export"].includes(x));
      const teams = investigators(found.by === "all" ? [] : topics);
      change<DebugTurn>(id, (x) => ({
        ...x,
        topics,
        by: found.by,
        looking: Object.fromEntries(teams.map((tm) => [tm.topic, { status: "run" as Status, checks: tm.probes.length, found: [] }])),
      }));
      const snap = latest.current;
      // Every investigator only reads, so they all run at once.
      const all = await Promise.all(
        teams.map(async (tm) => {
          const cleanup = tm.topic === "timing" && Object.keys(snap.timeline.transcripts ?? {}).length ? await api.cleanupSummary().catch(() => null) : null;
          const got = tm.probes.flatMap((pr) => pr.run(snap, { cleanup }));
          change<DebugTurn>(id, (x) => ({ ...x, looking: { ...x.looking, [tm.topic]: { status: "done", checks: tm.probes.length, found: got } } }));
          return got;
        }),
      );
      const rep = report(all.flat(), found.by === "all" ? [] : topics);
      change<DebugTurn>(id, (x) => ({ ...x, report: rep }));
    } catch (e) {
      change<DebugTurn>(id, (x) => ({ ...x, report: { findings: [], cause: null, fix: [] }, by: String(e) }));
    } finally {
      setWorking(false);
    }
  }

  async function fix(turn: DebugTurn, andRun: boolean) {
    if (!turn.report?.fix.length || working) return;
    setMode(andRun ? "action" : "plan");
    await plan(t("debugFixIt"), andRun, { steps: turn.report.fix, unknown: [], by: "rules" });
  }

  /** Takes a run back, and everything done after it. */
  async function undoAll(turn: PlanTurn) {
    setWorking(true);
    try {
      let s = latest.current;
      while (s.undoDepth > turn.depth && s.canUndo) s = await api.undo();
      take(s);
      setTurns((all) => all.map((x) => (x.kind === "plan" && x.ran && !x.closed && x.id >= turn.id ? { ...x, undone: true } : x)));
    } finally {
      setWorking(false);
    }
  }

  const submitRef = useRef(submit);
  submitRef.current = submit;
  const clear = useCallback(() => setTurns([]), []);
  const slash = useMemo<SlashItem[]>(
    () => [
      ...SLASH_REQUESTS.filter((r) => !web || WEB_TOOLS.has(r.tool)).map((r) => ({
        id: r.id,
        label: t(`slash_${r.id}` as Key),
        go: () => (r.fill ? setText(r[lang]) : void submitRef.current(r[lang])),
      })),
      { id: "clear", label: t("slash_clear"), go: clear },
    ],
    [web, t, lang, clear],
  );

  const last = turns[turns.length - 1];
  const doneTools = useMemo(() => (last?.kind === "plan" && last.bp ? last.bp.tasks.map((k) => k.step.tool) : []), [last]);
  const next = !working && !empty && last && (last.kind === "plan" ? last.finished && !last.error : last.kind === "say" && !last.offer) ? followUps(p.snap, lang, { web, done: doneTools }) : [];
  // The panel that fine-tunes what was just made, one tap away.
  const tune =
    last?.kind === "plan" && last.finished && !last.undone && !last.closed
      ? TUNES.filter(([, , tools]) => last.bp?.tasks.some((k) => tools.includes(k.step.tool) && last.status[k.id] === "done"))
      : [];
  const suggestions = mode === "debug" ? t("debugSuggestions").split("|") : web ? t("vibeStartersWeb").split("|").slice(1, 3) : SUGGESTIONS[lang];
  const clips = p.snap.timeline.tracks.filter((tr) => tr.kind === "video").reduce((n, tr) => n + tr.clips.length, 0);
  const intro = empty ? t("introEmpty") : t(clips > 1 ? "introClips" : "introClipsOne", { time: formatClock(timelineEnd(p.snap.timeline)), n: clips });

  return (
    <aside className={p.docked ? "chat-panel docked" : "side-panel chat-panel"} hidden={p.hidden} data-testid="chat-panel" aria-label={t("chat")}>
      {!p.docked && (
        <div className="panel-head">
          <span className="panel-title icon-text">
            <ChatIcon />
            {t("chat")}
          </span>
          <button className="ghost icon-only" onClick={p.onClose} title={t("close")} aria-label={t("close")}>
            ✕
          </button>
        </div>
      )}
      <div className="panel-body chat-body">
        {turns.length === 0 && (p.docked || empty) && (
          <div className="chat-answer chat-intro">
            <Mark size={24} />
            <div className="chat-qassa chat-say">
              <p className="chat-text" data-testid="chat-intro">{intro}</p>
              {empty && (
                <button className="primary icon-text" onClick={p.onAddClips} disabled={p.adding} data-testid="say-add-clips">
                  <PlusIcon />
                  {p.adding ? t("importing") : t("vibeAddClips")}
                </button>
              )}
            </div>
          </div>
        )}
        {mode !== "debug" && !web && !empty && (turns.length === 0 || !p.docked) && (
          <button
            className={turns.length ? "chat-ready small" : "chat-ready"}
            onClick={() => plan(t("readyRequest"), mode === "action")}
            disabled={working}
            data-testid="make-ready"
          >
            <span className="chat-ready-title">{t("ready")}</span>
            {turns.length === 0 && <span className="chat-ready-sub">{t("readyHint")}</span>}
          </button>
        )}
        {turns.length === 0 && !empty && (
          <>
            <div className="chat-suggestions">
              {suggestions.map((s) => (
                <button key={s} className="chat-suggestion" onClick={() => submit(s)} disabled={working} data-testid="chat-suggestion">
                  {s}
                </button>
              ))}
            </div>
            <p className="panel-note">{t("chatPrivacy")}</p>
          </>
        )}
        <ol className="chat-list" ref={list} aria-live="polite">
          {turns.map((turn, i) => {
            const newest = i === turns.length - 1;
            return (
              <li key={turn.id} className="chat-turn" data-kind={turn.kind}>
                {turn.kind === "say" ? (
                  <SayBubble turn={turn}>
                    {newest && turn.offer === "addClips" && (
                      <button className="primary icon-text" onClick={p.onAddClips} disabled={p.adding} data-testid="say-add-clips">
                        <PlusIcon />
                        {p.adding ? t("importing") : t("vibeAddClips")}
                      </button>
                    )}
                    {newest && turn.offer === "newVideo" && (
                      <button className="primary" onClick={() => p.onNewVideo(turn.request)} data-testid="say-new-video">
                        {t("sayNewVideoGo")}
                      </button>
                    )}
                  </SayBubble>
                ) : (
                  <>
                    <div className="chat-me" dir="auto">
                      {turn.request}
                    </div>
                    <div className="chat-answer">
                      <Mark size={24} />
                      <div className="chat-qassa" data-testid="chat-answer">
                        {turn.kind === "plan" ? (
                          <>
                            <PlanWords turn={turn} />
                            <Folded fold={!newest && turn.finished && !turn.error} label={t("vibeSteps")}>
                              <PlanView
                                turn={turn}
                                working={working}
                                revision={p.snap.revision}
                                onToggle={(k) => toggle(turn, k)}
                                onRun={() => runPlan(turn)}
                                onStop={halt}
                                onUndo={() => undoAll(turn)}
                              />
                            </Folded>
                            {turn.ran && turn.finished && turn.undoable > 0 && !turn.undone && !turn.closed && p.snap.revision !== turn.after && p.snap.undoDepth > turn.depth && (
                              <button className="link chat-rewind" onClick={() => undoAll(turn)} disabled={working} data-testid="chat-rewind">
                                {t("vibeRewind")}
                              </button>
                            )}
                          </>
                        ) : (
                          <Folded fold={!newest && !!turn.report} label={t("vibeSteps")}>
                            <DebugView turn={turn} working={working} onFix={(run) => fix(turn, run)} onAgain={() => investigate(turn.request)} />
                          </Folded>
                        )}
                      </div>
                    </div>
                  </>
                )}
              </li>
            );
          })}
        </ol>
        {(next.length > 0 || tune.length > 0) && (
          <div className="chat-next" aria-label={t("vibeNextLabel")}>
            {tune.map(([panel, name]) => (
              <button key={panel} className="chip" onClick={() => p.onTune(panel)} data-testid={`tune-${panel}`}>
                {t(name)}
              </button>
            ))}
            {next.map((s) => (
              <button key={s} className="chip" onClick={() => submit(s)} data-testid="chat-next">
                {s}
              </button>
            ))}
          </div>
        )}
      </div>
      <Composer
        value={text}
        onChange={setText}
        onSend={() => submit(text)}
        placeholder={t(p.docked && mode !== "debug" ? "vibePlaceholderChat" : (`placeholder_${mode}` as Key))}
        mode={mode}
        onMode={setMode}
        working={working}
        onStop={halt}
        add={p.add}
        slash={slash}
        sendLabel={t(`send_${mode}` as Key)}
        input={input}
        hint={t(`modeHint_${mode}` as Key)}
      />
    </aside>
  );
}

/** What Qassa says about a plan, in a sentence. */
function PlanWords({ turn }: { turn: PlanTurn }) {
  const t = useT();
  if (turn.error || !turn.bp) return null;
  const names = turn.elsewhere?.length ? turn.elsewhere.join(" · ") : null;
  const n = turn.bp.tasks.length;
  if (n === 0) return names ? <p className="chat-text" data-testid="chat-said">{t("vibeOnlyElsewhere", { names })}</p> : null;
  return (
    <>
      <p className="chat-text" dir="auto" data-testid="chat-said">
        {turn.finished ? runReply(t, turn) : turn.ran ? t("vibeWorking") : t(n === 1 ? "vibePlanLeadOne" : "vibePlanLead")}
      </p>
      {names && <p className="chat-step-note">{t("vibeElsewhere", { names })}</p>}
    </>
  );
}

/** Older answers keep their steps behind one line. */
function Folded(p: { fold: boolean; label: string; children: ReactNode }) {
  if (!p.fold) return <>{p.children}</>;
  return (
    <details className="chat-fold">
      <summary>{p.label}</summary>
      {p.children}
    </details>
  );
}

const MARK: Record<Status, string> = { done: "✓", fail: "!", skip: "–", run: "", wait: "○" };

/** A plan as a live checklist, grouped by the helper doing each step. */
function PlanView(p: { turn: PlanTurn; working: boolean; revision: number; onToggle: (id: number) => void; onRun: () => void; onStop: () => void; onUndo: () => void }) {
  const t = useT();
  const { turn } = p;
  if (turn.error) return <span className="chat-step-note">{turn.error}</span>;
  if (!turn.bp) return <span className="chat-thinking">{t("chatThinking")}</span>;
  const bp = turn.bp;
  const live = active(bp);
  const tasks = turn.ran ? bp.tasks.filter((k) => !k.off) : bp.tasks;
  const name = (id: number) => stepName(t, bp.tasks[id].step);
  const status = (id: number): Status => turn.status[id] ?? "wait";
  const helpers = AGENTS.filter((a) => tasks.some((k) => k.agent === a));
  const done = live.filter((k) => ["done", "skip", "fail"].includes(status(k.id))).length;
  const now = live.filter((k) => status(k.id) === "run");
  const next = live.find((k) => status(k.id) === "wait");
  const together = widestStep(live);

  if (bp.tasks.length === 0 && turn.elsewhere?.length) return <Unknown list={bp.unknown} />;
  if (bp.tasks.length === 0)
    return (
      <>
        <span className="chat-step-note">{t("chatNothing")}</span>
        <Unknown list={bp.unknown} />
      </>
    );

  return (
    <div className="board" data-testid="board" data-ran={turn.ran}>
      <div className="board-head">
        <span className="chat-by">{t(bp.by === "ai" ? "chatByAi" : "chatByRules")}</span>
        <span className="board-helpers" title={t("boardHelpersHint")}>
          {helpers.length === 1 ? t("boardHelperOne") : t("boardHelpers", { n: helpers.length })}
          {together > 1 && ` · ${t("boardTogether", { n: together })}`}
        </span>
      </div>
      {turn.ran && (
        <div className="board-progress" data-testid="board-progress">
          <div className="progress">
            <div className="progress-bar" style={{ width: `${live.length ? Math.round((done / live.length) * 100) : 0}%` }} />
          </div>
          <span>{t("boardProgress", { done, n: live.length })}</span>
        </div>
      )}
      {turn.ran && !turn.finished && (now.length > 0 || next) && (
        <div className="board-now" data-testid="board-now">
          {now.length > 0 && (
            <span>
              <b>{t("boardNow")}</b> {now.map((k) => name(k.id)).join(" · ")}
            </span>
          )}
          {next && (
            <span className="board-next">
              <b>{t("boardNext")}</b> {name(next.id)}
            </span>
          )}
        </div>
      )}
      {helpers.map((agent) => (
        <Helper key={agent} agent={agent} turn={turn} tasks={tasks.filter((k) => k.agent === agent)} live={live} status={status} name={name} onToggle={p.onToggle} />
      ))}
      <Unknown list={bp.unknown} />
      {!turn.ran && !turn.closed && (
        <div className="board-actions">
          <span className="panel-note">{live.length ? t("planEditHint") : t("planEmpty")}</span>
          <button className="primary" onClick={p.onRun} disabled={p.working || live.length === 0} data-testid="plan-run">
            {live.length === 1 ? t("planRunOne") : t("planRun", { n: live.length })}
          </button>
        </div>
      )}
      {turn.ran && !turn.finished && (
        <button className="ghost chat-stop" onClick={p.onStop} data-testid="chat-stop">
          {t("chatStop")}
        </button>
      )}
      {turn.finished && turn.stopped && <span className="chat-step-note">{t("chatStopped")}</span>}
      {turn.finished && turn.undoable > 0 && !turn.undone && (
        <button
          className="soft chat-undo"
          onClick={p.onUndo}
          disabled={p.working || p.revision !== turn.after}
          title={p.revision !== turn.after ? t("chatUndoLater") : undefined}
          data-testid="chat-undo-all"
        >
          {t("chatUndoAll", { n: turn.undoable })}
        </button>
      )}
      {turn.undone && <span className="chat-step-note">{t("chatUndone")}</span>}
    </div>
  );
}

const CHECK_OF: Record<string, Key> = {
  listen: "checkWords",
  takes: "checkShorter",
  pauses: "checkShorter",
  fillers: "checkShorter",
  captions: "checkCaptions",
  captionStyle: "checkCaptions",
  translate: "checkTranslated",
  vertical: "checkVertical",
  cleanVoice: "checkVoice",
  music: "checkMusic",
  duck: "checkDuck",
  title: "checkTitle",
  look: "checkLook",
  speed: "checkSpeed",
  transitions: "checkTransitions",
  fadeIn: "checkMotion",
  fadeOut: "checkMotion",
  zoomIn: "checkMotion",
  punchIn: "checkMotion",
  autoZoom: "checkMotion",
  background: "checkBackground",
  steady: "checkSteady",
  greenScreen: "checkGreenScreen",
  progressBar: "checkProgress",
  sfx: "checkSfx",
};

function Helper(p: {
  agent: AgentId;
  turn: PlanTurn;
  tasks: Blueprint["tasks"];
  live: Blueprint["tasks"];
  status: (id: number) => Status;
  name: (id: number) => string;
  onToggle: (id: number) => void;
}) {
  const t = useT();
  const { turn } = p;
  const mine = p.tasks.filter((k) => !k.off);
  const st = mine.length ? agentStatus(mine.map((k) => p.status(k.id))) : "skip";
  const after = waitsFor(p.live, p.agent).map((a) => t(`agent_${a}` as Key));
  const label =
    !turn.ran
      ? after.length
        ? t("agentAfter", { names: after.join(", ") })
        : ""
      : st === "run"
        ? t("agentWorking")
        : st === "done"
          ? t("agentDone")
          : st === "fail"
            ? t("agentFailed")
            : st === "skip"
              ? t("agentSkipped")
              : after.length
                ? t("agentAfter", { names: after.join(", ") })
                : t("agentWaiting");
  return (
    <section className={`helper ${turn.ran ? st : ""}`} data-testid="helper" data-agent={p.agent} data-status={turn.ran ? st : "plan"}>
      <header className="helper-head">
        <span className="helper-dot" aria-hidden />
        <span className="helper-name">{t(`agent_${p.agent}` as Key)}</span>
        {label && <span className="helper-state">{label}</span>}
      </header>
      <ol className="chat-steps">
        {p.tasks.map((k) => {
          const s = turn.ran ? p.status(k.id) : "wait";
          const check = turn.checks[k.id];
          const what = check ? t((check.key === "checkShorter" && Number(check.vars?.s) > 0 ? "checkShorterBy" : check.key) as Key, check.vars) : null;
          const planned = CHECK_OF[k.step.tool];
          const blocker = turn.blockedBy[k.id];
          return (
            <li key={k.id} className={`chat-step ${s}${k.off ? " off" : ""}`} data-testid="chat-step" data-tool={k.step.tool} data-status={s} data-auto={k.auto ? "" : undefined}>
              {turn.ran ? (
                <span className="chat-step-mark" aria-hidden>
                  {MARK[s]}
                </span>
              ) : (
                <input
                  type="checkbox"
                  className="chat-step-tick"
                  checked={!k.off}
                  onChange={() => p.onToggle(k.id)}
                  aria-label={k.off ? t("planStepOn") : t("planStepOff")}
                  title={k.off ? t("planStepOn") : t("planStepOff")}
                  data-testid="plan-toggle"
                />
              )}
              <span className="chat-step-text">
                <span>
                  {p.name(k.id)}
                  {k.auto && <span className="chat-step-badge">{t("planNeeded")}</span>}
                </span>
                {turn.notes[k.id] && <span className="chat-step-note">{turn.notes[k.id]}</span>}
                {blocker !== undefined && <span className="chat-step-note">{t("blockedBy", { name: p.name(blocker) })}</span>}
                {what && (
                  <span className={check?.ok ? "chat-step-check ok" : "chat-step-check bad"} data-testid="chat-check" data-ok={check?.ok}>
                    {t(check?.ok ? "checkPassed" : "checkFailed", { what })}
                  </span>
                )}
                {!turn.ran && !k.off && planned && <span className="chat-step-check">{t("checkWill", { what: t(planned, { n: Number(k.step.value) || 1.5 }) })}</span>}
              </span>
            </li>
          );
        })}
      </ol>
    </section>
  );
}

function Unknown({ list }: { list: string[] }) {
  const t = useT();
  if (!list.length) return null;
  return (
    <span className="chat-unknown" data-testid="chat-unknown">
      {t("chatUnknown")} <q dir="auto">{list.join(", ")}</q>
    </span>
  );
}

/** An investigation: who looked where, what they found, the likely cause and the fix. */
function DebugView(p: { turn: DebugTurn; working: boolean; onFix: (run: boolean) => void; onAgain: () => void }) {
  const t = useT();
  const { turn } = p;
  if (!turn.topics) return <span className="chat-thinking">{t("debugThinking")}</span>;
  const teams = Object.entries(turn.looking) as [Topic, { status: Status; checks: number; found: Finding[] }][];
  const checks = teams.reduce((n, [, v]) => n + v.checks, 0);
  const rep = turn.report;
  const how = (f: Finding): string | null => {
    const key = (f.key === "findShapeMismatch" ? "findShapeHow" : `${f.key}How`) as Key;
    const s = t(key);
    return s === key ? null : s;
  };
  const line = (f: Finding) => t(f.key as Key, f.vars);
  return (
    <div className="board debug" data-testid="debug-board">
      <div className="board-head">
        <span className="chat-by">{t(turn.by === "ai" ? "debugByAi" : turn.by === "all" ? "debugByAll" : "debugByRules")}</span>
        <span className="board-helpers">{t("debugChecks", { n: checks })}</span>
      </div>
      {teams.map(([topic, v]) => (
        <section key={topic} className={`helper ${v.status}`} data-testid="investigator" data-topic={topic} data-status={v.status}>
          <header className="helper-head">
            <span className="helper-dot" aria-hidden />
            <span className="helper-name">{t(`topic_${topic}` as Key)}</span>
            <span className="helper-state">
              {v.status === "run" ? t("agentWorking") : v.found.length ? t("debugFoundSome", { n: v.found.length }) : t("debugFoundNone")}
            </span>
          </header>
        </section>
      ))}
      {rep && rep.cause && (
        <div className="debug-report" data-testid="debug-report">
          <div className="debug-cause" data-testid="debug-cause" data-probe={rep.cause.probe}>
            <span className="debug-label">{t("debugCause")}</span>
            <span>{line(rep.cause)}</span>
            {!rep.cause.fix.length && how(rep.cause) && <span className="chat-step-note">{t("debugByHand", { how: how(rep.cause) ?? "" })}</span>}
          </div>
          {rep.findings.length > 1 && (
            <div className="debug-also">
              <span className="debug-label">{t("debugAlso")}</span>
              <ul>
                {rep.findings.slice(1).map((f, i) => (
                  <li key={i} data-testid="debug-finding" data-probe={f.probe}>
                    {line(f)}
                  </li>
                ))}
              </ul>
            </div>
          )}
          {rep.fix.length > 0 && (
            <>
              <span className="chat-step-note">{t("debugFixSteps", { steps: rep.fix.map((s) => stepName(t, s)).join(" · ") })}</span>
              <div className="board-actions">
                <button className="ghost" onClick={() => p.onFix(false)} disabled={p.working} data-testid="debug-plan">
                  {t("debugPlanFix")}
                </button>
                <button className="primary" onClick={() => p.onFix(true)} disabled={p.working} data-testid="debug-fix">
                  {t("debugFixIt")}
                </button>
              </div>
            </>
          )}
        </div>
      )}
      {rep && !rep.cause && (
        <span className="chat-step-note" data-testid="debug-none">
          {t("debugNoCause", { n: checks })}
        </span>
      )}
      {rep && (
        <button className="ghost chat-stop" onClick={p.onAgain} disabled={p.working} data-testid="debug-again">
          {t("debugRecheck")}
        </button>
      )}
    </div>
  );
}
