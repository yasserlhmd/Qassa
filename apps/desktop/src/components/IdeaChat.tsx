import { useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState, type Ref } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, ideaApi, type TtsVoice } from "../api";
import { finalScript, num, sizeText } from "../adsMath";
import { turnId, type SayTurn } from "../chatTurns";
import { useLang, useT, type Key } from "../i18n";
import { IDEA_BEAT_KEYS, draftName, filled, ideaBrief, ideaErrorCode, isList, pointLines, voicesFor, type IdeaBrief, type IdeaPlan } from "../ideaMath";
import { plain, readIntent } from "../intent";
import { offered } from "../platform";
import type { Snapshot } from "../types";
import { AiModels } from "./AiModels";
import { SayBubble } from "./SayBubble";
import { SceneLookPicker, SceneTile, useSceneLook } from "./SceneLook";

type Phase = "way" | "ask" | "writing" | "script" | "making";

export interface IdeaChatHandle {
  /** What was typed in the message box. False: it is not about this idea. */
  say: (text: string) => boolean;
}

/** A video from an idea, as a conversation: Qassa asks for the points only
 * when it has none to suggest, shows a script and its look to change, and
 * makes the video from it. It uses the same
 * steps as the idea maker (which "I'll film it" opens). */
export function IdeaChat(p: {
  request: string;
  topic: string;
  handle: Ref<IdeaChatHandle>;
  onFilm: (topic: string) => void;
  /** The made video, with this conversation to carry into its chat. */
  onMade: (snap: Snapshot, said: SayTurn[]) => void;
  onBusy: (busy: boolean) => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const { lang } = useLang();
  const { onError, onBusy } = p;
  const [phase, setPhase] = useState<Phase>("way");
  const [turns, setTurns] = useState<SayTurn[]>(() => [{ kind: "say", id: turnId(), request: p.request, text: t("ideaChatWay") }]);
  const brief = useRef<IdeaBrief>({ ...ideaBrief(lang), topic: p.topic, voice: "textOnly" });
  /** The AI's settings, opened from here. */
  const [settingAi, setSettingAi] = useState(false);
  const [plan, setPlan] = useState<IdeaPlan | null>(null);
  const [angleAt, setAngleAt] = useState(0);
  const [hookAt, setHookAt] = useState(0);
  const [length, setLength] = useState(30);
  const [edits, setEdits] = useState<Record<string, Record<number, string>>>({});
  const [voices, setVoices] = useState<TtsVoice[]>([]);
  const [voice, setVoice] = useState<string | null>(null);
  const [reading, setReading] = useState<number | null>(null);
  /** How much of the voice has arrived, while it downloads. */
  const [getting, setGetting] = useState<number | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  /** The voice could not be had (no internet, mostly): the video can do without. */
  const [voiceless, setVoiceless] = useState(false);

  const busy = phase === "writing" || phase === "making";
  useEffect(() => onBusy(busy), [busy, onBusy]);
  useEffect(() => () => onBusy(false), [onBusy]);

  const fail = useCallback(
    (e: unknown) => {
      const code = ideaErrorCode(e);
      if (code === "cancelled") return;
      onError(code === "noCards" ? t("ideaErrNoCards") : code === "unknownVoice" ? t("ideaErrVoice") : code === "busy" ? t("ideaErrBusy") : e);
    },
    [onError, t],
  );
  /** What the person said, and what Qassa answers. */
  const push = (request: string, text: string) => setTurns((all) => [...all, { kind: "say", id: turnId(), request, text }]);

  /** Replaces what Qassa said last ("Thinking…") with the answer. */
  const answer = (text: string) => setTurns((all) => all.map((x, i) => (i === all.length - 1 ? { ...x, text } : x)));

  const angle = plan?.angles[angleAt] ?? null;
  const hook = angle?.hooks[hookAt % Math.max(1, angle.hooks.length)] ?? null;
  const base = angle?.scripts.find((s) => s.seconds === length) ?? angle?.scripts[0] ?? null;
  const editKey = `${angle?.id}:${hook?.id}:${base?.seconds}`;
  // Parts that still wait for a point ("[your third point]") are left out.
  const script = useMemo(() => (base ? finalScript(filled(base), hook, edits[editKey] ?? {}) : null), [base, hook, edits, editKey]);
  const scene = useSceneLook(script, p.topic, onError);
  const readers = useMemo(() => voicesFor(voices, plan?.scriptLanguage ?? lang).slice(0, 4), [voices, plan, lang]);
  const picked = readers.find((v) => v.id === voice);

  // A voice makes it a video rather than cards: the first is picked, one already on this
  // computer before one to download (its size is shown before anything is made).
  useEffect(() => {
    if (!plan || !offered("speak")) return;
    let live = true;
    api.ttsVoices().then((v) => {
      if (!live) return;
      setVoices(v);
      setVoice(voicesFor(v, plan.scriptLanguage)[0]?.id ?? null);
    }, () => {});
    return () => {
      live = false;
    };
  }, [plan]);
  useEffect(() => {
    const un = [
      listen<number>("idea-voice-read", (e) => {
        setGetting(null);
        setReading(e.payload);
      }),
      listen<number>("idea-voice-progress", (e) => setGetting(e.payload)),
    ];
    return () => {
      for (const u of un) u.then((f) => f());
    };
  }, []);

  async function start(said: string) {
    try {
      if (isList(brief.current.topic)) brief.current = await ideaApi.answer(brief.current, "goal", "list");
      push(said, t("ideaChatThinking"));
      setPhase("writing");
      // From the AI that is ready here, or Qassa's common points for an everyday subject.
      const none = { points: [], byAi: false };
      const found = await ideaApi.points(brief.current.topic, /\p{Script=Arabic}/u.test(brief.current.topic)).then((x) => x ?? none, () => none);
      if (found.points.length >= 2) {
        brief.current = await ideaApi.answer(brief.current, "points", found.points.join("\n"));
        return await write(null, found.byAi ? "ideaChatScript" : "ideaChatScriptCommon");
      }
      answer(t("ideaChatPoints"));
      setPhase("ask");
    } catch (e) {
      setPhase("way");
      fail(e);
    }
  }

  async function reply(said: string) {
    try {
      brief.current = await ideaApi.answer(brief.current, "points", pointLines(said));
      await write(said);
    } catch (e) {
      fail(e);
    }
  }

  /** `said` null: Qassa is already answering. */
  async function write(said: string | null, words: Key = "ideaChatScript") {
    const back = phase === "writing" ? "way" : phase;
    if (said === null) answer(t("ideaChatWriting"));
    else push(said, t("ideaChatWriting"));
    setPhase("writing");
    try {
      const made = await ideaApi.plan(brief.current, lang);
      setPlan(made);
      setAngleAt(0);
      setHookAt(0);
      setEdits({});
      setProblem(null);
      answer(t(words));
      setPhase("script");
    } catch (e) {
      setPhase(back);
      fail(e);
    }
  }

  async function make(said: string, by: string | null = voice) {
    if (!script || busy) return;
    if (scene.cards.length === 0) return fail("idea:noCards");
    setProblem(null);
    setVoiceless(false);
    setPhase("making");
    try {
      const issue = (await ideaApi.check(brief.current, script)).find((i) => i.blocks);
      if (issue) {
        setProblem(issue.text[lang]);
        return setPhase("script");
      }
      const cards = await scene.finished();
      const video = { cards, voice: by, speed: 1, background: scene.look, lang: plan?.scriptLanguage ?? lang };
      if (by) setReading(0);
      // The slow part first: a Stop or a failure leaves no empty project behind.
      let read: Awaited<ReturnType<typeof ideaApi.readCards>>;
      try {
        read = await ideaApi.readCards(video);
      } catch (e) {
        setPhase("script");
        // Said in the script card, where it stays, with a way on.
        if (by && !["cancelled", "busy", "noCards"].includes(ideaErrorCode(e) ?? "")) setVoiceless(true);
        else fail(e);
        return;
      }
      await api.createProject("vertical", draftName(brief.current.topic, t("ideaDraftName")));
      let snap = await ideaApi.textVideo(video, read);
      // Quiet music under it; the video is whole without it too.
      const music = await api.addMusic(by ? "calm" : "chill", 1).catch(() => null);
      snap = music ?? snap;
      p.onMade(snap, [...turns, { kind: "say", id: turnId(), request: said, text: t(music ? "ideaChatMade" : "ideaChatMadePlain", { n: cards.length }) }]);
    } catch (e) {
      setPhase("script");
      fail(e);
    } finally {
      setReading(null);
      setGetting(null);
    }
  }

  const film = () => p.onFilm(brief.current.topic);
  useImperativeHandle(p.handle, () => ({
    say: (text) => {
      if (busy) return true;
      const n = plain(text);
      const intent = readIntent(text, { footage: false });
      const yes = intent.kind === "do" && intent.what === "yes";
      if (phase === "way") {
        if (/\b(?:film|record|myself|camera|i will|i'll)\b|اصور|بصور|بنفسي|كاميرا/u.test(n)) film();
        else if (yes || /\b(?:you|make it|for me|do it)\b|انت|اصنعه|سوه|اعمله/u.test(n)) void start(text);
        else return false;
        return true;
      }
      if (phase === "ask") {
        void reply(text);
        return true;
      }
      // The script is on screen.
      if (yes || /^(?:make|create) (?:it|this|the video)|^(?:اصنعه|سوه|اعمله)$/u.test(n)) void make(text);
      else if (/\bshorter\b|اقصر/u.test(n)) setLength(15);
      else if (/\blonger\b|اطول/u.test(n)) setLength(60);
      else if (/\b(?:hook|opening)\b|افتتاحيه|بدايه/u.test(n)) setHookAt((i) => i + 1);
      else if (/\b(?:another|different)\b|ثاني|غيره/u.test(n)) nextAngle();
      else if (["idea", "maker", "open", "scene"].includes(intent.kind) && /\b(?:video|ad|reel)\b|فيديو|اعلان|ريل/u.test(n)) return false;
      else {
        // Anything else is something to say in the video: written in.
        void ideaApi.answer(brief.current, "points", [...brief.current.points, text].join("\n")).then((b) => {
          brief.current = b;
          return write(text);
        }, fail);
      }
      return true;
    },
  }));
  const nextAngle = () => {
    if (!plan) return;
    setAngleAt((i) => (i + 1) % plan.angles.length);
    setHookAt(0);
  };

  return (
    <>
      {turns.map((turn, i) => (
        <li key={turn.id} className="chat-turn" data-kind="say">
          <SayBubble turn={turn} pulse={i === turns.length - 1 && phase === "writing"}>
            {i === turns.length - 1 && (
              <div className="idea-chat" data-testid="idea-chat" data-phase={phase}>
                {phase === "way" && (
                  <div className="chat-chips">
                    <button className="primary" onClick={() => start(t("ideaChatMake"))} data-testid="idea-chat-make">
                      {t("ideaChatMake")}
                    </button>
                    <button className="soft" onClick={film} data-testid="idea-chat-film">
                      {t("ideaChatFilm")}
                    </button>
                  </div>
                )}
                {phase === "ask" && (
                  <>
                    <PointsForm onSend={(points) => reply(points.join("\n"))} />
                    {offered("home-ai") && (
                      <p className="panel-note">
                        {t("ideaChatAiOffer")}{" "}
                        <button className="link" onClick={() => setSettingAi(true)} data-testid="idea-chat-ai">
                          {t("ideaChatAiSet")}
                        </button>
                      </p>
                    )}
                  </>
                )}
                {(phase === "script" || phase === "making") && script && angle && (
                  <div className="script-card" data-testid="script-card">
                    <ol className="script-lines">
                      {script.beats.map((b, n) => (
                        <li key={n}>
                          <span className="script-scene">
                            <SceneTile scene={scene} card={n} disabled={busy} />
                            <span className="ad-beat-kind">{t(IDEA_BEAT_KEYS[b.kind])}</span>
                          </span>
                          <textarea
                            dir="auto"
                            rows={Math.max(1, Math.ceil(b.spoken.length / 52))}
                            value={b.spoken}
                            disabled={phase === "making"}
                            onChange={(e) => setEdits((m) => ({ ...m, [editKey]: { ...(m[editKey] ?? {}), [n]: e.target.value } }))}
                            aria-label={t(IDEA_BEAT_KEYS[b.kind])}
                            data-testid="script-line"
                          />
                        </li>
                      ))}
                    </ol>
                    <div className="chat-chips">
                      {angle.scripts.map((s) => (
                        <button key={s.seconds} className={s.seconds === base?.seconds ? "chip on" : "chip"} aria-pressed={s.seconds === base?.seconds} disabled={busy} onClick={() => setLength(s.seconds)}>
                          {t("adSeconds", { n: num(lang, s.seconds) })}
                        </button>
                      ))}
                      {angle.hooks.length > 1 && (
                        <button className="chip" disabled={busy} onClick={() => setHookAt((i) => i + 1)} data-testid="script-hook">
                          {t("ideaChatHook")}
                        </button>
                      )}
                      {plan && plan.angles.length > 1 && (
                        <button className="chip" disabled={busy} onClick={nextAngle} data-testid="script-angle">
                          {t("ideaChatAngle")}
                        </button>
                      )}
                    </div>
                    <SceneLookPicker scene={scene} disabled={busy} />
                    {readers.length > 0 && (
                      <div className="chat-chips" role="radiogroup" aria-label={t("ideaChatVoice")}>
                        <span className="field-label">{t("ideaChatVoice")}</span>
                        <button role="radio" aria-checked={!voice} className={!voice ? "chip on" : "chip"} disabled={busy} onClick={() => setVoice(null)} data-testid="script-no-voice">
                          {t("ideaChatNoVoice")}
                        </button>
                        {readers.map((v) => (
                          <button key={v.id} role="radio" aria-checked={voice === v.id} className={voice === v.id ? "chip on" : "chip"} disabled={busy} onClick={() => setVoice(v.id)} data-testid="script-voice">
                            <bdi>{v.name}</bdi>
                          </button>
                        ))}
                      </div>
                    )}
                    {picked && picked.missing > 0 && <p className="panel-note">{t("ideaDownload", { size: sizeText(lang, picked.missing) })}</p>}
                    {problem && (
                      <p className="chat-problem" role="alert" data-testid="script-problem">
                        {t("ideaChatFix", { what: problem })}
                      </p>
                    )}
                    {voiceless && (
                      <p className="chat-problem" role="alert" data-testid="script-voiceless">
                        {t("ideaChatVoiceless")}{" "}
                        <button
                          className="link"
                          onClick={() => {
                            setVoice(null);
                            void make(t("ideaChatNoVoiceMake"), null);
                          }}
                          data-testid="script-voiceless-make"
                        >
                          {t("ideaChatNoVoiceMake")}
                        </button>
                      </p>
                    )}
                    <button className="primary" onClick={() => make(t("ideaChatMakeIt"))} disabled={busy} data-testid="vibe-make">
                      {t(phase === "making" ? "ideaChatMaking" : "ideaChatMakeIt")}
                    </button>
                    {reading !== null && (
                      <p className="panel-note">
                        {getting !== null ? t("speakDownloading", { n: num(lang, Math.round(getting * 100)) }) : t("ideaReading", { p: num(lang, Math.round(reading * 100)) })}{" "}
                        <button className="link" onClick={() => api.ttsCancel().catch(onError)}>
                          {t("ideaStop")}
                        </button>
                      </p>
                    )}
                  </div>
                )}
              </div>
            )}
          </SayBubble>
        </li>
      ))}
      {settingAi && (
        <AiModels
          onError={onError}
          onClose={() => {
            setSettingAi(false);
            // With an AI ready now, it writes the points; without one the form is still here.
            void ideaApi.points(p.topic, /\p{Script=Arabic}/u.test(p.topic)).then((x) => {
              if (x.byAi) void start(t("ideaChatAiSet"));
            }, onError);
          }}
        />
      )}
    </>
  );
}

const POINT_HINTS: Key[] = ["ideaChatPoint1", "ideaChatPoint2", "ideaChatPoint3"];

/** Three lines to fill in, each with something to start from. */
function PointsForm(p: { onSend: (points: string[]) => void }) {
  const t = useT();
  const [points, setPoints] = useState(["", "", ""]);
  const given = points.map((x) => x.trim()).filter(Boolean);
  return (
    <form
      className="points-form"
      data-question="points"
      onSubmit={(e) => {
        e.preventDefault();
        if (given.length) p.onSend(given);
      }}
    >
      {POINT_HINTS.map((hint, i) => (
        <input key={hint} className="text-input" dir="auto" value={points[i]} placeholder={t(hint)} aria-label={t(hint)} onChange={(e) => setPoints((all) => all.map((x, k) => (k === i ? e.target.value : x)))} data-testid="idea-chat-point" />
      ))}
      <button className="primary" disabled={given.length === 0} data-testid="idea-chat-points">
        {t("ideaChatPointsGo")}
      </button>
    </form>
  );
}
