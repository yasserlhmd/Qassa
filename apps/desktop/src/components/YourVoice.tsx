import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, voiceApi, type VoiceDone } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { niceSize } from "../shortsMath";
import type { Snapshot } from "../types";
import { MoreOptions } from "./MoreOptions";
import { offered } from "../platform";
import {
  READING_SCRIPT,
  cleanNotes,
  myVoice,
  notHeardKey,
  readingStage,
  stepAfterFailedMake,
  voiceErrorKey,
  type VoiceProfile,
  type VoiceState,
  type WordNote,
} from "../voiceMath";

/** A voice error in words when it is one of ours, else as it came. */
export function useVoiceError(onError: (e: unknown) => void) {
  const t = useT();
  return (e: unknown) => {
    const key = voiceErrorKey(e);
    onError(key ? t(key) : e);
  };
}

type Stage = "download" | "listen" | "make" | "speak" | "change";
const STAGE_KEYS: Record<Stage, Key> = {
  download: "myVoiceStageDownload",
  listen: "myVoiceStageListen",
  make: "myVoiceStageMake",
  speak: "myVoiceStageSpeak",
  change: "myVoiceStageChange",
};

/** Progress of the voice job running in the background, from "voice-progress". */
export function useVoiceProgress(on: boolean) {
  const [job, setJob] = useState<{ stage: Stage; progress: number } | null>(null);
  useEffect(() => {
    if (!on) {
      setJob(null);
      return;
    }
    const un = listen<{ stage: Stage; progress: number }>("voice-progress", (e) => setJob(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, [on]);
  return job;
}

export function VoiceProgress(p: { job: { stage: Stage; progress: number } | null; onCancel: () => void }) {
  const t = useT();
  const stage = p.job?.stage ?? "listen";
  const pct = Math.round((p.job?.progress ?? 0) * 100);
  return (
    <div className="voice-job" data-testid="voice-progress">
      <div className="progress" aria-hidden>
        <div className="progress-bar" style={{ width: `${pct}%` }} />
      </div>
      <p className="panel-note" aria-live="polite">
        {t(STAGE_KEYS[stage], { n: pct })}
      </p>
      <button className="ghost" onClick={p.onCancel} data-testid="voice-cancel">
        {t("cancel")}
      </button>
    </div>
  );
}

/** Polls the microphone while `on`: loudness 0..1 and seconds recorded. */
function useMic(on: boolean, onError: (e: unknown) => void) {
  const [level, setLevel] = useState(0);
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    if (!on) {
      setLevel(0);
      setSeconds(0);
      return;
    }
    let live = true;
    const id = setInterval(async () => {
      try {
        const l = await api.voiceLevel();
        if (!live) return;
        if (l.error) {
          clearInterval(id);
          onError(l.error);
          return;
        }
        setLevel((old) => Math.max(l.peak, old * 0.6));
        setSeconds(l.seconds);
      } catch {
        /* the microphone stopped */
      }
    }, 150);
    return () => {
      live = false;
      clearInterval(id);
    };
  }, [on, onError]);
  return { level, seconds };
}

function Meter(p: { level: number }) {
  return (
    <div className="voice-meter" aria-hidden>
      <div style={{ width: `${Math.round(Math.min(1, p.level) * 100)}%` }} />
    </div>
  );
}

/** "Your voice" in Home's settings: the copied voices, making one, and
 * (behind More options) the word notes and keeping voices in sync. */
export function YourVoice(p: { onClose: () => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [state, setState] = useState<VoiceState | null>(null);
  const [making, setMaking] = useState<"own" | "other" | null>(null);
  const [asking, setAsking] = useState<string | null>(null);
  const { onError } = p;
  const fail = useVoiceError(onError);
  useEffect(() => {
    voiceApi.state().then(setState, onError);
  }, [onError]);

  if (making)
    return (
      <VoiceMaker
        own={making === "own"}
        downloadBytes={state?.makeBytes ?? 0}
        onError={fail}
        onClose={() => {
          setMaking(null);
          voiceApi.state().then(setState, onError);
        }}
      />
    );

  const mine = state?.profiles ?? [];
  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && p.onClose()}>
      <div className="modal your-voice" role="dialog" aria-label={t("yourVoice")} data-testid="your-voice">
        <div className="modal-title">{t("yourVoice")}</div>
        <p className="panel-note">{t("myVoiceIntro")}</p>
        {mine.length === 0 && state && <p className="panel-note">{t("myVoiceNone")}</p>}
        {mine.length > 0 && (
          <ul className="voice-list" data-testid="voice-list">
            {mine.map((v) => (
              <li key={v.id} className="voice-row" data-voice={v.id}>
                <span className="voice-name">
                  <bdi>{v.name}</bdi>
                  <span className="ai-tag">{t(v.own ? "myVoiceOwnTag" : "myVoiceOtherTag")}</span>
                </span>
                {asking === v.id ? (
                  <span className="voice-ask">
                    <button
                      className="soft danger"
                      onClick={() => {
                        setAsking(null);
                        voiceApi.remove(v.id).then(setState, fail);
                      }}
                      data-testid="voice-delete-yes"
                    >
                      {t("myVoiceDeleteYes")}
                    </button>
                    <button className="ghost" onClick={() => setAsking(null)}>
                      {t("cancel")}
                    </button>
                  </span>
                ) : (
                  <button className="ghost" onClick={() => setAsking(v.id)} data-testid="voice-delete">
                    {t("delete")}
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
        <div className="modal-row voice-actions">
          <button className="primary" onClick={() => setMaking("own")} disabled={!state} data-testid="voice-make">
            {t("myVoiceMake")}
          </button>
          <button className="soft" onClick={() => setMaking("other")} disabled={!state} data-testid="voice-make-other">
            {t("myVoiceOther")}
          </button>
        </div>
        {state && (
          <MoreOptions id="voice" hint="myVoiceMoreHint">
            <WordNotes notes={state.notes} onSaved={setState} onError={fail} />
            <label className="check-row">
              <input
                type="checkbox"
                checked={state.sync}
                onChange={(e) => voiceApi.saveSync(e.target.checked).then(setState, fail)}
                data-testid="voice-sync"
              />
              <span>{t("myVoiceSync")}</span>
            </label>
            <p className="panel-note">{t("myVoiceSyncNote")}</p>
          </MoreOptions>
        )}
        <div className="modal-row">
          <button onClick={p.onClose} data-testid="your-voice-close">
            {t("close")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** The person's word notes: how to say a word, for reading aloud and for
 * captions. Kept when "Save" is pressed; "Try" reads a sentence through them. */
function WordNotes(p: { notes: WordNote[]; onSaved: (s: VoiceState) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [rows, setRows] = useState<WordNote[]>(() => [...p.notes, { written: "", say: "" }]);
  const [trial, setTrial] = useState("");
  const [tried, setTried] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const set = (i: number, k: keyof WordNote, v: string) => {
    setSaved(false);
    setRows((rs) => {
      const next = rs.map((r, j) => (j === i ? { ...r, [k]: v } : r));
      const last = next[next.length - 1];
      return last.written || last.say ? [...next, { written: "", say: "" }] : next;
    });
  };
  return (
    <section className="word-notes" data-testid="word-notes">
      <div className="field-label strong">{t("notesTitle")}</div>
      <p className="panel-note">{t("notesIntro")}</p>
      {rows.map((r, i) => (
        <div key={i} className="note-row">
          <input dir="auto" value={r.written} placeholder={t("notesWritten")} aria-label={t("notesWritten")} onChange={(e) => set(i, "written", e.target.value)} data-testid="note-written" />
          <span aria-hidden>→</span>
          <input dir="auto" value={r.say} placeholder={t("notesSay")} aria-label={t("notesSay")} onChange={(e) => set(i, "say", e.target.value)} data-testid="note-say" />
        </div>
      ))}
      <div className="modal-row">
        <button
          className="soft"
          onClick={() =>
            voiceApi.saveNotes(cleanNotes(rows)).then((s) => {
              setSaved(true);
              p.onSaved(s);
            }, p.onError)
          }
          data-testid="notes-save"
        >
          {saved ? t("notesSaved") : t("notesSave")}
        </button>
      </div>
      <div className="note-try">
        <input dir="auto" value={trial} placeholder={t("notesTry")} aria-label={t("notesTry")} onChange={(e) => setTrial(e.target.value)} data-testid="notes-try-text" />
        <button className="soft" onClick={() => voiceApi.tryNotes(trial).then(setTried, p.onError)} disabled={!trial.trim()} data-testid="notes-try">
          {t("notesTryButton")}
        </button>
      </div>
      {tried !== null && (
        <p className="panel-note" dir="auto" data-testid="notes-tried">
          {t("notesTried", { text: tried })}
        </p>
      )}
    </section>
  );
}

type Step = "download" | "name" | "consent" | "reading" | "making" | "done";

/** Making a copy of a voice: the person whose voice it is says, with a
 * code shown only now, that they agree; then reads the script for about a
 * minute; then the voice is made on this computer. */
export function VoiceMaker(p: { own: boolean; downloadBytes: number; onError: (e: unknown) => void; onClose: () => void }) {
  const t = useT();
  const { lang } = useLang();
  const [step, setStep] = useState<Step>(p.downloadBytes > 0 ? "download" : "name");
  const [speaker, setSpeaker] = useState("");
  const [owner, setOwner] = useState("");
  const [voiceLang, setVoiceLang] = useState<"ar" | "en">(lang === "ar" ? "ar" : "en");
  const [ask, setAsk] = useState<{ spaced: string; sentence: string } | null>(null);
  const [heard, setHeard] = useState<{ heard: string; codeHeard: boolean; missing: string[] } | null>(null);
  const [recording, setRecording] = useState(false);
  const [checking, setChecking] = useState(false);
  const [made, setMade] = useState<VoiceDone | null>(null);
  const { onError, onClose } = p;
  const mic = useMic(recording, onError);
  const job = useVoiceProgress(step === "making");
  const script = READING_SCRIPT[voiceLang];

  // Leaving throws away a consent or reading not finished.
  const close = () => {
    if (step !== "done") voiceApi.cancel().catch(() => {});
    onClose();
  };

  useEffect(() => {
    const un = listen<VoiceDone>("voice-made", (e) => {
      if (e.payload.error) {
        // The consent still holds: read again (or start over when it ran out).
        onError(e.payload.error);
        setStep(stepAfterFailedMake(e.payload.error));
      } else if (e.payload.cancelled) {
        setStep("name");
      } else {
        setMade(e.payload);
        setStep("done");
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, [onError]);

  async function startConsent() {
    setHeard(null);
    try {
      const a = await voiceApi.consentStart(speaker, p.own ? null : owner, voiceLang);
      setAsk(a);
      setRecording(true);
      setStep("consent");
    } catch (e) {
      onError(e);
    }
  }

  async function checkConsent() {
    setRecording(false);
    setChecking(true);
    try {
      const r = await voiceApi.consentCheck();
      if (r.ok) setStep("reading");
      else setHeard(r);
    } catch (e) {
      onError(e);
    } finally {
      setChecking(false);
    }
  }

  async function startReading() {
    try {
      await voiceApi.readingStart();
      setRecording(true);
    } catch (e) {
      onError(e);
      setStep(stepAfterFailedMake(e));
    }
  }

  async function finishReading() {
    setRecording(false);
    try {
      await voiceApi.make(script);
      setStep("making");
    } catch (e) {
      onError(e);
    }
  }

  const reading = readingStage(mic.seconds);
  const named = speaker.trim().length > 0 && (p.own || owner.trim().length > 0);
  const title = t(p.own ? "myVoiceMake" : "myVoiceOther");

  return (
    <div className="modal-backdrop">
      <div className="modal voice-maker" role="dialog" aria-label={title} data-testid="voice-maker" data-step={step}>
        <div className="modal-title">{title}</div>

        {step === "download" && (
          <>
            <p className="panel-note" data-testid="voice-download">
              {t("myVoiceDownload", { size: niceSize(p.downloadBytes) })}
            </p>
            <div className="modal-row">
              <button className="ghost" onClick={close}>
                {t("cancel")}
              </button>
              <button className="primary" onClick={() => setStep("name")} data-testid="voice-download-ok">
                {t("myVoiceDownloadOk")}
              </button>
            </div>
          </>
        )}

        {step === "name" && (
          <>
            <p className="panel-note">{t(p.own ? "myVoiceStepsOwn" : "myVoiceStepsOther")}</p>
            <label className="field-label" htmlFor="voice-speaker">
              {t(p.own ? "myVoiceYourName" : "myVoiceTheirName")}
            </label>
            <input id="voice-speaker" dir="auto" value={speaker} maxLength={40} onChange={(e) => setSpeaker(e.target.value)} data-testid="voice-speaker" autoFocus />
            {!p.own && (
              <>
                <label className="field-label" htmlFor="voice-owner">
                  {t("myVoiceYourName")}
                </label>
                <input id="voice-owner" dir="auto" value={owner} maxLength={40} onChange={(e) => setOwner(e.target.value)} data-testid="voice-owner" />
              </>
            )}
            <div className="field-label">{t("myVoiceLanguage")}</div>
            <div className="chips" role="radiogroup" aria-label={t("myVoiceLanguage")}>
              {(["ar", "en"] as const).map((l) => (
                <button key={l} role="radio" aria-checked={voiceLang === l} className={voiceLang === l ? "chip on" : "chip"} onClick={() => setVoiceLang(l)} data-testid={`voice-lang-${l}`}>
                  {t(l === "ar" ? "myVoiceArabic" : "myVoiceEnglish")}
                </button>
              ))}
            </div>
            <div className="modal-row">
              <button className="ghost" onClick={close}>
                {t("cancel")}
              </button>
              <button className="primary" onClick={startConsent} disabled={!named} data-testid="voice-consent-start">
                {t("myVoiceReady")}
              </button>
            </div>
          </>
        )}

        {step === "consent" && ask && (
          <>
            <p className="panel-note">{t(p.own ? "myVoiceConsentOwn" : "myVoiceConsentOther")}</p>
            <blockquote className="consent-sentence" dir="auto" data-testid="consent-sentence">
              {ask.sentence}
            </blockquote>
            <div className="consent-code" dir="ltr" data-testid="consent-code" aria-label={t("myVoiceCode")}>
              {ask.spaced}
            </div>
            {recording && <Meter level={mic.level} />}
            {heard && (
              <p className="panel-note warn" role="status" data-testid="consent-not-heard">
                {t(notHeardKey(heard))}
                {heard.missing.length > 0 && ` ${t("consentMissing", { words: heard.missing.join(t("listComma")) })}`}
                {heard.heard && ` ${t("myVoiceHeard", { text: heard.heard })}`}
              </p>
            )}
            <div className="modal-row">
              <button className="ghost" onClick={close}>
                {t("cancel")}
              </button>
              {recording ? (
                <button className="primary" onClick={checkConsent} disabled={checking} data-testid="consent-done">
                  {t("myVoiceSaidIt")}
                </button>
              ) : (
                <button className="primary" onClick={startConsent} disabled={checking} data-testid="consent-again">
                  {checking ? t("myVoiceChecking") : t("myVoiceTryAgain")}
                </button>
              )}
            </div>
          </>
        )}

        {step === "reading" && (
          <>
            <p className="panel-note">{t("myVoiceReadIntro")}</p>
            <Teleprompter text={script} rolling={recording} />
            {recording && (
              <div className="reading-meter" data-testid="reading-meter" data-stage={reading}>
                <Meter level={mic.level} />
                <span>{t(`myVoiceReading_${reading}` as Key, { s: Math.floor(mic.seconds) })}</span>
              </div>
            )}
            <div className="modal-row">
              <button className="ghost" onClick={close}>
                {t("cancel")}
              </button>
              {recording ? (
                <button className="primary" onClick={finishReading} data-testid="reading-done">
                  {t("myVoiceMakeIt")}
                </button>
              ) : (
                <button className="primary" onClick={startReading} data-testid="reading-start">
                  {t("myVoiceStartReading")}
                </button>
              )}
            </div>
          </>
        )}

        {step === "making" && <VoiceProgress job={job} onCancel={() => voiceApi.cancel().catch(onError)} />}

        {step === "done" && (
          <>
            <p className="panel-note" data-testid="voice-made" data-profile={made?.profile ?? ""}>
              {t(p.own ? "myVoiceMadeOwn" : "myVoiceMadeOther")}
            </p>
            <div className="modal-row">
              <button className="primary" onClick={onClose} data-testid="voice-maker-close">
                {t("close")}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

/** The reading script, big, scrolling on its own at an easy pace while recording. */
function Teleprompter(p: { text: string; rolling: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!p.rolling) return;
    const el = box.current;
    if (!el) return;
    el.scrollTop = 0;
    let last = performance.now();
    let frame = 0;
    // About 90 seconds from top to bottom.
    const step = (now: number) => {
      const room = el.scrollHeight - el.clientHeight;
      el.scrollTop = Math.min(room, el.scrollTop + (room / 90) * ((now - last) / 1000));
      last = now;
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [p.rolling]);
  return (
    <div className="voice-prompter" dir="auto" ref={box} data-testid="voice-prompter">
      {p.text.split("\n").map((line, i) => (
        <p key={i}>{line}</p>
      ))}
    </div>
  );
}

/** "Change voice": the selected clip's speech, in another person's
 * consented voice. The clip's own sound is turned off, one undo step. */
export function ChangeVoice(p: { clip: string | null; onDone: (s: Snapshot) => void; onError: (e: unknown) => void; onClose: () => void }) {
  const t = useT();
  const [voices, setVoices] = useState<VoiceProfile[] | null>(null);
  const [pick, setPick] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [bytes, setBytes] = useState(0);
  const { onDone, onError, onClose } = p;
  const fail = useVoiceError(onError);
  const job = useVoiceProgress(running);
  useEffect(() => {
    voiceApi.state().then((s) => {
      const vs = s.profiles.filter((v) => !v.own && v.canChange);
      setVoices(vs);
      setBytes(s.changeBytes);
      setPick(vs[0]?.id ?? null);
    }, onError);
  }, [onError]);
  useEffect(() => {
    const un = listen<VoiceDone>("voice-changed", async (e) => {
      setRunning(false);
      if (e.payload.error) return fail(e.payload.error);
      if (e.payload.cancelled) return;
      onDone(await api.getProject());
      onClose();
    });
    return () => {
      un.then((f) => f());
    };
    // `fail` is made fresh each render; the listener only needs the latest.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [onDone, onClose]);

  async function go() {
    if (!p.clip || !pick) return;
    setRunning(true);
    try {
      await voiceApi.changeClip(p.clip, pick);
    } catch (e) {
      setRunning(false);
      fail(e);
    }
  }

  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && !running && onClose()}>
      <div className="modal change-voice" role="dialog" aria-label={t("changeVoiceTitle")} data-testid="change-voice">
        <div className="modal-title">{t("changeVoiceTitle")}</div>
        <p className="panel-note">{t("changeVoiceIntro")}</p>
        {!p.clip && <p className="panel-note warn">{t("changeVoicePickClip")}</p>}
        {voices && voices.length === 0 && <p className="panel-note warn">{t("changeVoiceNone")}</p>}
        {voices && voices.length > 0 && (
          <div className="chips" role="radiogroup" aria-label={t("changeVoiceTitle")}>
            {voices.map((v) => (
              <button key={v.id} role="radio" aria-checked={pick === v.id} className={pick === v.id ? "chip on" : "chip"} onClick={() => setPick(v.id)} disabled={running} data-testid="change-voice-pick">
                <bdi>{v.name}</bdi>
              </button>
            ))}
          </div>
        )}
        {bytes > 0 && !running && <p className="panel-note">{t("speakDownload", { size: niceSize(bytes) })}</p>}
        {running ? (
          <VoiceProgress job={job} onCancel={() => voiceApi.cancel().catch(onError)} />
        ) : (
          <div className="modal-row">
            <button className="ghost" onClick={onClose}>
              {t("cancel")}
            </button>
            <button className="primary" onClick={go} disabled={!p.clip || !pick} data-testid="change-voice-go">
              {t("changeVoiceGo")}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

/** "Fix one word", under the text panel's selection: say it again into
 * the microphone, or let a copy of your voice say it. Either is one undo
 * step; the new sound is blended in with short fades. */
export function FixWord(p: {
  target: { asset: string; index: number; count: number };
  text: string;
  onSnap: (s: Snapshot) => void;
  onError: (e: unknown) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [word, setWord] = useState(p.text);
  const [recording, setRecording] = useState(false);
  const [running, setRunning] = useState(false);
  const [mine, setMine] = useState<VoiceProfile | null>(null);
  const { onSnap, onError, onClose } = p;
  const fail = useVoiceError(onError);
  const mic = useMic(recording, onError);
  const job = useVoiceProgress(running);
  useEffect(() => {
    // A copied voice can't read on a phone.
    if (!offered("fix-word-mine")) return;
    voiceApi.state().then((s) => setMine(myVoice(s.profiles)), () => setMine(null));
  }, []);
  useEffect(() => {
    const un = listen<VoiceDone>("voice-fixed", async (e) => {
      setRunning(false);
      if (e.payload.error) return fail(e.payload.error);
      if (e.payload.cancelled) return;
      onSnap(await api.getProject());
      onClose();
    });
    return () => {
      un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [onSnap, onClose]);
  // Stop a recording left running when the box closes.
  const live = useRef(false);
  useEffect(() => {
    live.current = recording;
  }, [recording]);
  useEffect(
    () => () => {
      if (live.current) api.voiceCancel().catch(() => {});
    },
    [],
  );

  async function sayAgain() {
    if (!recording) {
      try {
        await api.voiceStart();
        setRecording(true);
      } catch (e) {
        onError(e);
      }
      return;
    }
    setRecording(false);
    try {
      onSnap(await voiceApi.fixRecord(p.target.asset, p.target.index, p.target.count, word));
      onClose();
    } catch (e) {
      fail(e);
    }
  }

  async function useMine() {
    if (!mine) return;
    setRunning(true);
    try {
      await voiceApi.fixVoice(p.target.asset, p.target.index, p.target.count, word, mine.id);
    } catch (e) {
      setRunning(false);
      fail(e);
    }
  }

  return (
    <div className="fix-word" data-testid="fix-word">
      <label className="field-label" htmlFor="fix-word-text">
        {t("fixWordRight")}
      </label>
      <input id="fix-word-text" dir="auto" value={word} onChange={(e) => setWord(e.target.value)} disabled={recording || running} data-testid="fix-word-text" />
      {recording && (
        <div className="reading-meter">
          <Meter level={mic.level} />
          <span>{t("fixWordSayNow")}</span>
        </div>
      )}
      {running ? (
        <VoiceProgress job={job} onCancel={() => voiceApi.cancel().catch(onError)} />
      ) : (
        <div className="modal-row">
          <button className="ghost" onClick={onClose} disabled={recording}>
            {t("cancel")}
          </button>
          <button className={recording ? "primary" : "soft"} onClick={sayAgain} disabled={!word.trim()} data-testid="fix-word-say">
            {recording ? t("fixWordDone") : t("fixWordSay")}
          </button>
          {mine && (
            <button className="soft" onClick={useMine} disabled={recording || !word.trim()} data-testid="fix-word-mine">
              {t("fixWordMine")}
            </button>
          )}
        </div>
      )}
      <p className="panel-note">{t(mine ? "fixWordNoteMine" : "fixWordNote")}</p>
    </div>
  );
}
