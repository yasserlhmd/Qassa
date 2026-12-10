import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { pickFile } from "../pick";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { adsApi, api, ideaApi, voiceApi, type TtsVoice } from "../api";
import { profileVoice, readingVoices, type VoiceProfile } from "../voiceMath";
import { useLang, useT, type Key } from "../i18n";
import type { Snapshot } from "../types";
import { fileName } from "../types";
import { Prompter } from "./Prompter";
import { beatSeconds, finalScript, makeDraft, num, shotFor, sizeText, sortIssues, type AdIssue, type AdQuestion, type BeatKind } from "../adsMath";
import { offered as deviceOffers } from "../platform";
import { CALM, cssFade } from "../sceneMath";
import { draftName, ideaBrief, ideaErrorCode, startVoice, textCards, voicesFor, wayFor, type IdeaBrief, type IdeaPlan, type IdeaVoice, type IdeaWay } from "../ideaMath";

const STEPS = ["idea", "questions", "plan", "make"] as const;
type Step = (typeof STEPS)[number];
const STEP_KEYS: Record<Step, Key> = { idea: "ideaStepIdea", questions: "ideaStepQuestions", plan: "ideaStepPlan", make: "ideaStepMake" };
const BEAT_KEYS: Record<BeatKind, Key> = { hook: "adBeatHook", problem: "adBeatProblem", fix: "adBeatFix", proof: "adBeatProof", cta: "adBeatCta" };
const VOICE_KEYS: Record<IdeaVoice, Key> = { face: "ideaFace", voiceOnly: "ideaVoiceOnly", textOnly: "ideaTextOnly" };
// The same calm fades as the no-filming scenes (sceneMath), in the engine's order.
const BACKGROUNDS = CALM.map(cssFade);
const CLIP_EXTENSIONS = ["mp4", "mov", "m4v", "webm", "mkv", "avi", "jpg", "jpeg", "png"];
/** "My own voice": no read-aloud voice. */
const OWN = "";

/** End-to-end tests answer the file picker themselves. */
async function pickClip(name: string): Promise<string | null> {
  const hook = (window as { __qassaPickFiles?: () => string[] }).__qassaPickFiles;
  if (hook) return hook()[0] ?? null;
  return pickFile({ filters: [{ name, extensions: CLIP_EXTENSIONS }] });
}

/** "Make a video from an idea": idea → questions → plan → make. Make is
 * filming (teleprompter or clips) or, with no filming, a text-and-voice
 * video. Either way it ends as a draft project on the timeline. */
export function IdeaMaker(p: { onClose: () => void; onOpen: (snap: Snapshot) => void; onError: (e: unknown) => void; /** Starts with this idea typed in (from "Coming up"). */ topic?: string }) {
  const t = useT();
  const { lang } = useLang();
  const { onError: showError } = p;
  const onError = useCallback(
    (e: unknown) => {
      const code = ideaErrorCode(e);
      if (code === "cancelled") return;
      const key = code === "noCards" ? "ideaErrNoCards" : code === "unknownVoice" ? "ideaErrVoice" : code === "busy" ? "ideaErrBusy" : null;
      showError(key ? t(key) : e);
    },
    [showError, t],
  );
  const [step, setStep] = useState<Step>("idea");
  const [brief, setBrief] = useState<IdeaBrief>(() => ({ ...ideaBrief(lang), topic: p.topic ?? "" }));
  const [busy, setBusy] = useState<string | null>(null);
  const fail = useCallback(
    (e: unknown) => {
      setBusy(null);
      onError(e);
    },
    [onError],
  );

  // Questions
  const [questions, setQuestions] = useState<AdQuestion[] | null>(null);
  const [picked, setPicked] = useState<Record<string, string>>({});
  const [typed, setTyped] = useState<Record<string, string>>({});

  // Plan
  const [plan, setPlan] = useState<IdeaPlan | null>(null);
  const [angleAt, setAngleAt] = useState(0);
  const [length, setLength] = useState(30);
  const [chosenHook, setChosenHook] = useState<Record<string, string>>({});
  const [edits, setEdits] = useState<Record<string, Record<number, string>>>({});

  // Make
  const [way, setWay] = useState<IdeaWay>("film");
  const [issues, setIssues] = useState<AdIssue[] | null>(null);
  const [clips, setClips] = useState<(string | null)[]>([]);
  const [whole, setWhole] = useState<string | null>(null);
  const [prompting, setPrompting] = useState<number | "whole" | null>(null);
  const [voices, setVoices] = useState<TtsVoice[]>([]);
  const [voiceId, setVoiceId] = useState<string | null>(null);
  // Copied voices that can read ("Read in my voice").
  const [copies, setCopies] = useState<VoiceProfile[]>([]);
  const [background, setBackground] = useState(0);
  const [reading, setReading] = useState<number | null>(null);

  const angle = plan?.angles[angleAt] ?? null;
  const hook = angle ? (angle.hooks.find((h) => h.id === chosenHook[angle.id]) ?? angle.hooks[0] ?? null) : null;
  const baseScript = angle?.scripts.find((s) => s.seconds === length) ?? angle?.scripts[0] ?? null;
  const editKey = `${angle?.id}:${baseScript?.seconds}`;
  const script = useMemo(() => (baseScript ? finalScript(baseScript, hook, edits[editKey] ?? {}) : null), [baseScript, hook, edits, editKey]);
  const beatLabels = useMemo(() => Object.fromEntries(Object.entries(BEAT_KEYS).map(([k, key]) => [k, t(key)])) as Record<BeatKind, string>, [t]);
  const scriptLang = plan?.scriptLanguage ?? lang;
  const offered = useMemo(() => voicesFor(voices, scriptLang), [voices, scriptLang]);
  // Piper reads aloud only on a computer (the same as "Read aloud").
  const piper = deviceOffers("speak");

  // ---- Idea and questions ----

  // Answers go one after another, each on the brief the last one left.
  const latest = useRef(brief);
  const answers = useRef<Promise<IdeaBrief>>(Promise.resolve(brief));
  function answer(id: string, value: string): Promise<IdeaBrief> {
    answers.current = answers.current.then(async (b) => {
      try {
        const next = await ideaApi.answer(b, id, value);
        latest.current = next;
        setBrief(next);
        setPicked((m) => ({ ...m, [id]: value }));
        return next;
      } catch (e) {
        onError(e);
        return b;
      }
    });
    return answers.current;
  }
  /** Typing the idea changes only the topic, on top of answers on their way. */
  function setTopic(topic: string) {
    latest.current = { ...latest.current, topic };
    answers.current = answers.current.then((b) => ({ ...b, topic }));
    setBrief((b) => ({ ...b, topic }));
  }

  async function toQuestions() {
    const b = await answer("topic", latest.current.topic);
    try {
      setQuestions(await ideaApi.questions(b, lang));
      setStep("questions");
    } catch (e) {
      onError(e);
    }
  }

  async function toPlan() {
    setBusy("plan");
    try {
      // Words typed but not sent with OK still count.
      for (const [id, value] of Object.entries(typed)) if (value.trim() && picked[id] !== value) await answer(id, value);
      const b = await answers.current;
      const made = await ideaApi.plan(b, lang);
      setPlan(made);
      setAngleAt(0);
      setChosenHook({});
      setEdits({});
      setStep("plan");
      setBusy(null);
    } catch (e) {
      fail(e);
    }
  }

  // ---- Make ----

  function toMake() {
    if (!script) return;
    setClips((c) => script.beats.map((_, i) => c[i] ?? null));
    setWay(wayFor(brief.voice));
    setStep("make");
  }

  useEffect(() => {
    if (step !== "make" || !script) return;
    let live = true;
    setIssues(null);
    ideaApi
      .check(latest.current, script)
      .then((found) => live && setIssues(sortIssues(found)))
      .catch(onError);
    return () => {
      live = false;
    };
  }, [step, script, onError]);

  useEffect(() => {
    if (step !== "make" || way !== "text" || voices.length) return;
    if (piper) api.ttsVoices().then(setVoices, onError);
    voiceApi.state().then((s) => setCopies(readingVoices(s.profiles)), () => setCopies([]));
  }, [step, way, voices.length, onError, piper]);
  useEffect(() => {
    if (voiceId !== null) return;
    const first = startVoice(offered, piper, OWN);
    if (first !== null) setVoiceId(first);
  }, [offered, voiceId, piper]);

  useEffect(() => {
    const un = listen<number>("idea-voice-read", (e) => setReading(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, []);

  // Dropped files fill the parts still empty, in order.
  useEffect(() => {
    if (step !== "make" || way !== "film") return;
    const un = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type !== "drop") return;
      const dropped = e.payload.paths.slice();
      setClips((c) => c.map((x) => x ?? dropped.shift() ?? null));
    });
    return () => {
      un.then((f) => f());
    };
  }, [step, way]);

  const blocking = issues?.filter((i) => i.blocks).length ?? 0;
  const name = draftName(brief.topic, t("ideaDraftName"));

  async function filmDraft() {
    if (!script) return;
    setBusy("draft");
    try {
      const draft = makeDraft(script, beatLabels, clips, whole, hook);
      await adsApi.checkDraft(draft);
      await api.createProject("vertical", name);
      const snap = await adsApi.draft(draft);
      setBusy(null);
      p.onOpen(snap);
    } catch (e) {
      fail(e);
    }
  }

  async function textDraft() {
    if (!script) return;
    const cards = textCards(script);
    if (cards.length === 0) return onError("idea:noCards");
    setBusy("draft");
    setReading(0);
    try {
      const video = { cards, voice: voiceId === OWN ? null : voiceId, speed: 1, background, lang: scriptLang };
      // The slow part first: a Stop or a failure leaves no empty project behind.
      const voices = await ideaApi.readCards(video);
      await api.createProject("vertical", name);
      const snap = await ideaApi.textVideo(video, voices);
      setBusy(null);
      setReading(null);
      p.onOpen(snap);
    } catch (e) {
      setReading(null);
      fail(e);
    }
  }

  // ---- Layout ----

  const at = STEPS.indexOf(step);
  const chosenVoice = offered.find((v) => v.id === voiceId) ?? null;

  return (
    <div className="ad-maker idea-maker" role="dialog" aria-label={t("ideaTitle")} data-testid="idea-maker" data-step={step}>
      <header className="ad-top">
        <div className="modal-title">{t("ideaTitle")}</div>
        <ol className="ad-steps" aria-label={t("adSteps")}>
          {STEPS.map((s, i) => (
            <li key={s} className={i === at ? "on" : i < at ? "done" : ""} aria-current={i === at ? "step" : undefined}>
              <bdi className="ad-step-n">{num(lang, i + 1)}</bdi>
              <span>{t(STEP_KEYS[s])}</span>
            </li>
          ))}
        </ol>
        <button
          className="ghost"
          onClick={() => {
            // Closing while cards are read stops the reading too.
            if (reading !== null) api.ttsCancel().catch(() => {});
            p.onClose();
          }}
          data-testid="idea-close"
        >
          {t("close")}
        </button>
      </header>

      <main className="ad-main">
        {step === "idea" && (
          <section className="ad-page">
            <h2 className="ad-h">{t("ideaWhat")}</h2>
            <textarea
              className="text-input idea-topic"
              dir="auto"
              rows={3}
              value={brief.topic}
              onChange={(e) => setTopic(e.target.value)}
              placeholder={t("ideaWhatHint")}
              aria-label={t("ideaWhat")}
              data-testid="idea-topic"
            />
            <div className="ad-q">
              <div className="field-label strong">{t("ideaHow")}</div>
              <div className="chips">
                {(["face", "voiceOnly", "textOnly"] as const).map((v) => (
                  <button key={v} className={`chip${brief.voice === v ? " on" : ""}`} aria-pressed={brief.voice === v} onClick={() => answer("voice", v)} data-testid={`idea-voice-${v}`}>
                    {t(VOICE_KEYS[v])}
                  </button>
                ))}
              </div>
              {brief.voice === "textOnly" && <p className="panel-note">{t("ideaTextOnlyNote")}</p>}
            </div>
            <div className="ad-q">
              <div className="field-label strong">{t("adDialect")}</div>
              <div className="chips">
                {(["gulf", "msa", "english"] as const).map((d) => (
                  <button key={d} className={`chip${brief.dialect === d ? " on" : ""}`} aria-pressed={brief.dialect === d} onClick={() => answer("dialect", d)}>
                    {t(d === "gulf" ? "adDialectGulf" : d === "msa" ? "adDialectMsa" : "adDialectEnglish")}
                  </button>
                ))}
              </div>
            </div>
          </section>
        )}

        {step === "questions" && (
          <section className="ad-page">
            <h2 className="ad-h">{t("ideaQuestionsTitle")}</h2>
            {questions?.length === 0 && <p className="panel-note">{t("ideaNoQuestions")}</p>}
            {questions?.map((q) => (
              <div key={q.id} className="ad-q" data-testid="idea-question" data-question={q.id}>
                <div className="field-label strong">{q.text}</div>
                {q.chips.length > 0 && (
                  <div className="chips">
                    {q.chips.map((c) => (
                      <button key={c} className={`chip${picked[q.id] === c ? " on" : ""}`} aria-pressed={picked[q.id] === c} onClick={() => answer(q.id, c)} data-testid="idea-chip">
                        <bdi>{c}</bdi>
                      </button>
                    ))}
                  </div>
                )}
                {q.allowOther && (
                  <div className="ad-row">
                    {q.id === "points" ? (
                      <textarea
                        className="text-input grow"
                        dir="auto"
                        rows={4}
                        value={typed[q.id] ?? ""}
                        onChange={(e) => setTyped((m) => ({ ...m, [q.id]: e.target.value }))}
                        aria-label={q.text}
                        data-testid="idea-points"
                      />
                    ) : (
                      <input
                        className="text-input grow"
                        dir="auto"
                        value={typed[q.id] ?? ""}
                        onChange={(e) => setTyped((m) => ({ ...m, [q.id]: e.target.value }))}
                        onKeyDown={(e) => e.key === "Enter" && answer(q.id, typed[q.id] ?? "")}
                        placeholder={q.chips.length ? t("adOther") : t("adTypeAnswer")}
                        aria-label={q.text}
                        data-testid="idea-other"
                      />
                    )}
                    <button className="soft" disabled={!(typed[q.id] ?? "").trim()} onClick={() => answer(q.id, typed[q.id] ?? "")}>
                      {t("adOk")}
                    </button>
                  </div>
                )}
              </div>
            ))}
          </section>
        )}

        {step === "plan" && plan && angle && script && (
          <section className="ad-page">
            <h2 className="ad-h">{t("adPickAngle")}</h2>
            <p className="panel-note">{t("ideaPlanBy")}</p>
            <div className="ad-angles">
              {plan.angles.map((a, i) => (
                <button key={a.id} className={`ad-angle${i === angleAt ? " on" : ""}`} aria-pressed={i === angleAt} onClick={() => setAngleAt(i)} data-testid="idea-angle">
                  <span className="ad-angle-name">{a.name}</span>
                  <span className="panel-note">{a.reason}</span>
                </button>
              ))}
            </div>
            <div className="ad-row">
              <span className="field-label strong">{t("adLength")}</span>
              <div className="chips">
                {angle.scripts.map((s) => (
                  <button key={s.seconds} className={`chip${s.seconds === baseScript?.seconds ? " on" : ""}`} aria-pressed={s.seconds === baseScript?.seconds} onClick={() => setLength(s.seconds)} data-testid={`idea-length-${s.seconds}`}>
                    {t("adSeconds", { n: num(lang, s.seconds) })}
                  </button>
                ))}
              </div>
            </div>

            <h3 className="ad-h3">{t("adHooks")}</h3>
            <p className="panel-note">{t("adHooksIntro")}</p>
            <div className="ad-hooks" role="radiogroup" aria-label={t("adHooks")}>
              {angle.hooks.map((h) => (
                <button key={h.id} role="radio" aria-checked={h.id === hook?.id} className={`ad-hook${h.id === hook?.id ? " on" : ""}`} onClick={() => setChosenHook((m) => ({ ...m, [angle.id]: h.id }))} data-testid="idea-hook">
                  <bdi className="ad-hook-said" dir="auto">
                    {h.spoken}
                  </bdi>
                  <span className="panel-note">
                    {t("adOnScreen")}: <bdi dir="auto">{h.onScreen}</bdi>
                  </span>
                </button>
              ))}
            </div>

            <h3 className="ad-h3">{t("adScript")}</h3>
            <ol className="ad-beats">
              {script.beats.map((b, i) => (
                <li key={i} className="ad-beat" data-testid="idea-beat">
                  <span className="ad-beat-kind">{beatLabels[b.kind]}</span>
                  <textarea
                    className="text-input ad-beat-said"
                    dir="auto"
                    rows={2}
                    value={b.spoken}
                    onChange={(e) => setEdits((m) => ({ ...m, [editKey]: { ...(m[editKey] ?? {}), [i]: e.target.value } }))}
                    aria-label={beatLabels[b.kind]}
                  />
                  <span className="panel-note">
                    {t("adOnScreen")}: <bdi dir="auto">{b.onScreen}</bdi>
                  </span>
                </li>
              ))}
            </ol>
            <p className="panel-note">{t("ideaScriptNote")}</p>

            <h3 className="ad-h3">{t("adShots")}</h3>
            <ul className="ad-shots">
              {angle.shots.map((s) => (
                <li key={s.id}>
                  <span className="ad-beat-kind">{beatLabels[s.beat]}</span> {s.what}
                  {s.tip && <span className="panel-note"> · {s.tip}</span>}
                </li>
              ))}
            </ul>
          </section>
        )}

        {step === "make" && script && angle && (
          <section className="ad-page">
            <h2 className="ad-h">{t("ideaCheckTitle")}</h2>
            <div className="ad-issues" data-testid="idea-issues" data-blocking={blocking}>
              {issues === null && <p className="panel-note">{t("adChecking")}</p>}
              {issues?.length === 0 && <p className="panel-note ok">{t("adAllClear")}</p>}
              {issues?.map((is, i) => (
                <div key={i} className={`ad-issue${is.blocks ? " blocks" : ""}`} data-testid="idea-issue" data-code={is.code} data-blocks={is.blocks ? "yes" : "no"}>
                  <span className={`ad-badge ${is.blocks ? "must" : "check"}`}>{t(is.blocks ? "adMustFix" : "adCheckIt")}</span>
                  <span className="grow">
                    {is.text[lang]}
                    {is.beat !== null && script.beats[is.beat] && <span className="panel-note"> · {beatLabels[script.beats[is.beat].kind]}</span>}
                  </span>
                </div>
              ))}
            </div>

            <div className="chips idea-ways" role="radiogroup" aria-label={t("ideaHowMake")}>
              {(["film", "text"] as const).map((w) => (
                <button key={w} role="radio" aria-checked={way === w} className={`chip${way === w ? " on" : ""}`} onClick={() => setWay(w)} data-testid={`idea-way-${w}`}>
                  {t(w === "film" ? "ideaWayFilm" : "ideaWayText")}
                </button>
              ))}
            </div>

            {way === "film" && (
              <>
                <p className="panel-note">{t("adFilmIntro")}</p>
                <div className="ad-whole">
                  <button className="soft" onClick={() => setPrompting("whole")} data-testid="idea-film-whole">
                    {t("adFilmWhole")}
                  </button>
                  {whole && (
                    <span className="ad-clip">
                      <bdi>{fileName(whole)}</bdi>
                      <button className="ghost mini-btn" onClick={() => setWhole(null)} aria-label={t("adRemove")}>
                        ✕
                      </button>
                    </span>
                  )}
                </div>
                <ol className="ad-beats">
                  {script.beats.map((b, i) => {
                    const shot = shotFor(angle, b.kind);
                    return (
                      <li key={i} className={`ad-beat${whole ? " muted" : ""}`} data-testid="idea-film-beat">
                        <span className="ad-beat-kind">
                          {beatLabels[b.kind]} · {t("adSeconds", { n: num(lang, beatSeconds(script)[i]) })}
                        </span>
                        <bdi className="ad-beat-text" dir="auto">
                          {b.spoken}
                        </bdi>
                        {shot && (
                          <span className="panel-note">
                            {shot.what}
                            {shot.tip ? ` · ${shot.tip}` : ""}
                          </span>
                        )}
                        <div className="ad-row">
                          <button className="soft" onClick={() => setPrompting(i)} disabled={!!whole}>
                            {t("adFilmRead")}
                          </button>
                          <button
                            className="soft"
                            onClick={async () => {
                              const path = await pickClip(t("adClips"));
                              if (path) setClips((c) => c.map((x, j) => (j === i ? path : x)));
                            }}
                            disabled={!!whole}
                            data-testid="idea-add-clip"
                          >
                            {t("adAddClip")}
                          </button>
                          {clips[i] && (
                            <span className="ad-clip" data-testid="idea-clip">
                              <bdi>{fileName(clips[i] as string)}</bdi>
                              <button className="ghost mini-btn" onClick={() => setClips((c) => c.map((x, j) => (j === i ? null : x)))} aria-label={t("adRemove")}>
                                ✕
                              </button>
                            </span>
                          )}
                        </div>
                      </li>
                    );
                  })}
                </ol>
                <p className="panel-note">{clips.some(Boolean) || whole ? t("adDropNote") : t("adNoClipsNote")}</p>
              </>
            )}

            {way === "text" && (
              <>
                <p className="panel-note">{t("ideaTextIntro")}</p>
                <div className="field-label strong">{t("ideaVoice")}</div>
                <div className="chips" role="radiogroup" aria-label={t("ideaVoice")}>
                  {offered.map((v) => (
                    <button key={v.id} role="radio" aria-checked={voiceId === v.id} className={`chip${voiceId === v.id ? " on" : ""}`} onClick={() => setVoiceId(v.id)} data-testid="idea-tts-voice">
                      <bdi>{v.name}</bdi>
                    </button>
                  ))}
                  {copies.map((c) => (
                    <button
                      key={c.id}
                      role="radio"
                      aria-checked={voiceId === profileVoice(c.id)}
                      className={`chip${voiceId === profileVoice(c.id) ? " on" : ""}`}
                      onClick={() => setVoiceId(profileVoice(c.id))}
                      data-testid="idea-copied-voice"
                    >
                      {c.own ? t("myVoiceChip", { name: c.name }) : <bdi>{c.name}</bdi>}
                    </button>
                  ))}
                  <button role="radio" aria-checked={voiceId === OWN} className={`chip${voiceId === OWN ? " on" : ""}`} onClick={() => setVoiceId(OWN)} data-testid="idea-own-voice">
                    {t("ideaOwnVoice")}
                  </button>
                </div>
                {voiceId === OWN && <p className="panel-note">{t("ideaOwnVoiceNote")}</p>}
                {copies.some((c) => profileVoice(c.id) === voiceId) && <p className="panel-note">{t("myVoiceMarked")}</p>}
                {chosenVoice && chosenVoice.missing > 0 && <p className="panel-note">{t("ideaDownload", { size: sizeText(lang, chosenVoice.missing) })}</p>}
                <div className="field-label strong">{t("ideaBackground")}</div>
                <div className="idea-bgs" role="radiogroup" aria-label={t("ideaBackground")}>
                  {BACKGROUNDS.map((bg, i) => (
                    <button
                      key={i}
                      role="radio"
                      aria-checked={background === i}
                      aria-label={t("ideaBgN", { n: num(lang, i + 1) })}
                      className={`idea-bg${background === i ? " on" : ""}`}
                      style={{ background: bg }}
                      onClick={() => setBackground(i)}
                      data-testid="idea-bg"
                    />
                  ))}
                </div>
                <ol className="idea-cards">
                  {textCards(script).map((c, i) => (
                    <li key={i} className="idea-card" style={{ background: BACKGROUNDS[background] }} data-testid="idea-card">
                      <bdi dir="auto">{c.onScreen || c.spoken}</bdi>
                    </li>
                  ))}
                </ol>
                {reading !== null && (
                  <p className="panel-note" data-testid="idea-reading">
                    {t("ideaReading", { p: num(lang, Math.round(reading * 100)) })}{" "}
                    <button className="link" onClick={() => api.ttsCancel().catch(onError)} data-testid="idea-stop">
                      {t("ideaStop")}
                    </button>
                  </p>
                )}
              </>
            )}
          </section>
        )}
        <footer className="ad-bar">
          {at > 0 && (
            <button className="ghost" onClick={() => setStep(STEPS[at - 1])} disabled={busy === "draft"} data-testid="idea-back">
              {t("adBack")}
            </button>
          )}
          <span className="grow" />
          {step === "idea" && (
            <button className="primary" onClick={toQuestions} disabled={!brief.topic.trim()} data-testid="idea-next">
              {t("adNext")}
            </button>
          )}
          {step === "questions" && (
            <button className="primary" onClick={toPlan} disabled={busy === "plan"} data-testid="idea-next">
              {t("ideaMakePlan")}
            </button>
          )}
          {step === "plan" && (
            <button className="primary" onClick={toMake} data-testid="idea-next">
              {t("ideaToMake")}
            </button>
          )}
          {step === "make" && (
            <button
              className="primary"
              onClick={way === "film" ? filmDraft : textDraft}
              disabled={blocking > 0 || issues === null || busy === "draft" || (way === "text" && voiceId === null)}
              title={blocking > 0 ? t("adFixFirst") : undefined}
              data-testid="idea-draft"
            >
              {way === "film" ? t("adPutOnTimeline") : t("ideaMakeVideo")}
            </button>
          )}
        </footer>
      </main>

      {prompting !== null && script && (
        <Prompter
          title={prompting === "whole" ? t("adFilmWhole") : beatLabels[script.beats[prompting].kind]}
          script={prompting === "whole" ? script.beats.map((b) => b.spoken).join("\n\n") : script.beats[prompting].spoken}
          onClose={() => setPrompting(null)}
          onError={onError}
          onSaved={(path) => {
            if (prompting === "whole") setWhole(path);
            else setClips((c) => c.map((x, j) => (j === prompting ? path : x)));
          }}
        />
      )}
    </div>
  );
}
