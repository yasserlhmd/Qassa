import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, presenterApi, voiceApi } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { niceSize } from "../shortsMath";
import { recordingExt, serialQueue } from "../prompterMath";
import type { Snapshot } from "../types";
import { notHeardKey, readingVoices, voiceErrorKey, type VoiceProfile } from "../voiceMath";
import { MoreOptions } from "./MoreOptions";
import {
  lipSyncable,
  minutesFor,
  packVerdict,
  presenterErrorKey,
  stageKey,
  type PresenterDone,
  type PresenterState,
  type WordsSource,
} from "../presenterMath";

/** A presenter (or voice) error in words when it is one of ours, else as it came. */
function usePresenterError(onError: (e: unknown) => void) {
  const t = useT();
  return (e: unknown) => {
    const key = presenterErrorKey(e) ?? voiceErrorKey(e);
    onError(key ? t(key) : e);
  };
}

/** Progress of what runs in the background, from "presenter-progress". */
function usePresenterProgress(on: boolean) {
  const [job, setJob] = useState<{ stage: string; progress: number } | null>(null);
  useEffect(() => {
    if (!on) {
      setJob(null);
      return;
    }
    const un = listen<{ stage: string; progress: number }>("presenter-progress", (e) => setJob(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, [on]);
  return job;
}

function PresenterProgress(p: { job: { stage: string; progress: number } | null; onCancel: () => void }) {
  const t = useT();
  const pct = Math.round(Math.max(0, p.job?.progress ?? 0) * 100);
  return (
    <div className="voice-job" data-testid="presenter-progress">
      <div className="progress" aria-hidden>
        <div className="progress-bar" style={{ width: `${pct}%` }} />
      </div>
      <p className="panel-note" aria-live="polite">
        {t(stageKey(p.job?.stage ?? "faces"), { n: pct })}
      </p>
      <button className="ghost" onClick={p.onCancel} data-testid="presenter-cancel">
        {t("cancel")}
      </button>
    </div>
  );
}

function recorderType(): string {
  const types = ["video/webm;codecs=vp9,opus", "video/webm;codecs=vp8,opus", "video/webm", "video/mp4"];
  try {
    return types.find((m) => MediaRecorder.isTypeSupported(m)) ?? "";
  } catch {
    return "";
  }
}

/** "Your presenter" in Home's settings: the Presenter pack (what this
 * computer can do, the size, set up and remove), the people who agreed on
 * camera, and (behind More options) talking photos. */
export function YourPresenter(p: { onClose: () => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [state, setState] = useState<PresenterState | null>(null);
  const [asking, setAsking] = useState<"install" | "remove" | string | null>(null);
  const [installing, setInstalling] = useState(false);
  const [adding, setAdding] = useState(false);
  const { onError } = p;
  const fail = usePresenterError(onError);
  const job = usePresenterProgress(installing);
  const reload = () => presenterApi.state().then(setState, fail);
  useEffect(() => {
    presenterApi.state().then(setState, onError);
  }, [onError]);
  useEffect(() => {
    const un = listen<PresenterDone>("presenter-installed", (e) => {
      setInstalling(false);
      if (e.payload.error) fail(e.payload.error);
      presenterApi.state().then(setState, () => {});
    });
    return () => {
      un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (adding)
    return (
      <FaceConsent
        fake={state?.fake ?? false}
        onError={fail}
        onClose={() => {
          setAdding(false);
          reload();
        }}
      />
    );

  const pack = state?.pack;
  const verdict = pack ? packVerdict(pack) : null;
  const ready = !!pack?.installed;
  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && !installing && p.onClose()}>
      <div className="modal your-voice your-presenter" role="dialog" aria-label={t("yourPresenter")} data-testid="your-presenter">
        <div className="modal-title">{t("yourPresenter")}</div>
        <p className="panel-note">{t("presenterIntro")}</p>
        {pack && verdict && (
          <section className="presenter-pack" data-testid="presenter-pack" data-installed={ready ? "1" : "0"}>
            <div className="field-label strong">{t("presenterPack")}</div>
            <p className={verdict.canInstall || ready ? "panel-note" : "panel-note warn"} data-testid="presenter-verdict">
              {t(verdict.key)}
              {pack.fit.secondsPerSecond > 0 && ` ${t("presenterTimeNote", { n: minutesFor(60, pack.fit.secondsPerSecond) })}`}
            </p>
            {ready && <p className="panel-note">{t("presenterPackSize", { size: niceSize(pack.bytes) })}</p>}
            {installing ? (
              <PresenterProgress job={job} onCancel={() => presenterApi.cancel().catch(onError)} />
            ) : asking === "install" && pack.plan ? (
              <div className="voice-ask" data-testid="presenter-install-ask">
                <p className="panel-note">{t("presenterInstallAsk", { download: niceSize(pack.plan.downloadBytes), disk: niceSize(pack.plan.diskBytes) })}</p>
                <div className="modal-row">
                  <button className="ghost" onClick={() => setAsking(null)}>
                    {t("cancel")}
                  </button>
                  <button
                    className="primary"
                    onClick={() => {
                      setAsking(null);
                      setInstalling(true);
                      presenterApi.install().catch((e) => {
                        setInstalling(false);
                        fail(e);
                      });
                    }}
                    data-testid="presenter-install-yes"
                  >
                    {t("presenterInstallYes")}
                  </button>
                </div>
              </div>
            ) : (
              verdict.canInstall &&
              pack.plan && (
                <button className="primary" onClick={() => setAsking("install")} data-testid="presenter-install">
                  {t("presenterInstall", { size: niceSize(pack.plan.downloadBytes) })}
                </button>
              )
            )}
          </section>
        )}
        {state && (
          <section className="presenter-people">
            <div className="field-label strong">{t("presenterPeople")}</div>
            <p className="panel-note">{t(state.people.length ? "presenterPeopleNote" : "presenterPeopleNone")}</p>
            {state.people.length > 0 && (
              <ul className="voice-list" data-testid="presenter-people">
                {state.people.map((x) => (
                  <li key={x.id} className="voice-row" data-person={x.id}>
                    <span className="voice-name">
                      <bdi>{x.name}</bdi>
                    </span>
                    {asking === x.id ? (
                      <span className="voice-ask">
                        <button
                          className="soft danger"
                          onClick={() => {
                            setAsking(null);
                            presenterApi.removePerson(x.id).then(setState, fail);
                          }}
                          data-testid="presenter-person-delete-yes"
                        >
                          {t("presenterPersonDeleteYes")}
                        </button>
                        <button className="ghost" onClick={() => setAsking(null)}>
                          {t("cancel")}
                        </button>
                      </span>
                    ) : (
                      <button className="ghost" onClick={() => setAsking(x.id)} data-testid="presenter-person-delete">
                        {t("delete")}
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            )}
            <div className="modal-row voice-actions">
              <button className={ready ? "primary" : "soft"} onClick={() => setAdding(true)} disabled={!ready || installing} data-testid="presenter-add">
                {t("presenterAdd")}
              </button>
            </div>
            {!ready && <p className="panel-note">{t("presenterAddNeedsPack")}</p>}
          </section>
        )}
        {state && pack && (
          <MoreOptions id="presenter" hint="presenterMoreHint">
            <label className="check-row">
              <input
                type="checkbox"
                checked={state.photo}
                disabled={!pack.fit.photo && !state.photo}
                onChange={(e) => presenterApi.savePhoto(e.target.checked).then(setState, fail)}
                data-testid="presenter-photo"
              />
              <span>{t("presenterPhoto")}</span>
            </label>
            <p className="panel-note" data-testid="presenter-photo-note">
              {t(pack.fit.photo ? "presenterPhotoNote" : "presenterPhotoNeedsCard")}
            </p>
            {(ready || pack.outdated) &&
              (asking === "remove" ? (
                <span className="voice-ask">
                  <button
                    className="soft danger"
                    onClick={() => {
                      setAsking(null);
                      presenterApi.remove().then(setState, fail);
                    }}
                    data-testid="presenter-remove-yes"
                  >
                    {t("presenterRemoveYes", { size: niceSize(pack.bytes) })}
                  </button>
                  <button className="ghost" onClick={() => setAsking(null)}>
                    {t("cancel")}
                  </button>
                </span>
              ) : (
                <button className="soft" onClick={() => setAsking("remove")} disabled={installing} data-testid="presenter-remove">
                  {t("presenterRemove")}
                </button>
              ))}
          </MoreOptions>
        )}
        <div className="modal-row">
          <button onClick={p.onClose} disabled={installing} data-testid="presenter-close">
            {t("close")}
          </button>
        </div>
      </div>
    </div>
  );
}

type FaceStep = "name" | "consent" | "checking" | "done";

/** Adding a person: they say on camera, with a code shown only now, that
 * Qassa may move their lips; Qassa checks it heard the code and sees one
 * steady face, and keeps the face's fingerprints for later checks. */
function FaceConsent(p: { fake: boolean; onError: (e: unknown) => void; onClose: () => void }) {
  const t = useT();
  const { lang } = useLang();
  const [step, setStep] = useState<FaceStep>("name");
  const [speaker, setSpeaker] = useState("");
  const [owner, setOwner] = useState("");
  const [faceLang, setFaceLang] = useState<"ar" | "en">(lang === "ar" ? "ar" : "en");
  const [ask, setAsk] = useState<{ spaced: string; sentence: string } | null>(null);
  const [problem, setProblem] = useState<{ key: Key; missing: string[] } | null>(null);
  const [recording, setRecording] = useState(false);
  const [noCamera, setNoCamera] = useState(false);
  const video = useRef<HTMLVideoElement>(null);
  const stream = useRef<MediaStream | null>(null);
  const rec = useRef<{ recorder: MediaRecorder; id: string; pieces: ReturnType<typeof serialQueue> } | null>(null);
  const { onError, onClose } = p;

  const stopCamera = () => {
    stream.current?.getTracks().forEach((tr) => tr.stop());
    stream.current = null;
  };
  useEffect(() => () => {
    const r = rec.current;
    if (r) {
      if (r.recorder.state === "recording") r.recorder.stop();
      api.recordingCancel(r.id).catch(() => {});
    }
    stream.current?.getTracks().forEach((tr) => tr.stop());
  }, []);

  const close = () => {
    if (step !== "done") presenterApi.cancel().catch(() => {});
    // A take being saved is thrown away, not left half-written on disk.
    const r = rec.current;
    rec.current = null;
    if (r) {
      if (r.recorder.state === "recording") r.recorder.stop();
      r.pieces.end().finally(() => api.recordingCancel(r.id).catch(() => {}));
    }
    stopCamera();
    onClose();
  };

  async function start() {
    setProblem(null);
    try {
      const a = await presenterApi.consentStart(speaker, owner.trim() || null, faceLang);
      setAsk(a);
      setStep("consent");
      if (p.fake) {
        setRecording(true);
        return;
      }
      if (!navigator.mediaDevices?.getUserMedia) throw new Error("no camera");
      const s = stream.current ?? (await navigator.mediaDevices.getUserMedia({ video: true, audio: true }));
      stream.current = s;
      if (video.current) {
        video.current.srcObject = s;
        video.current.play().catch(() => {});
      }
      const type = recorderType();
      const recorder = type ? new MediaRecorder(s, { mimeType: type }) : new MediaRecorder(s);
      const id = await presenterApi.takeStart(recordingExt(type || recorder.mimeType || ""));
      const pieces = serialQueue();
      recorder.ondataavailable = (e) => {
        const blob = e.data;
        if (blob.size > 0) pieces.push(async () => api.recordingAppend(id, new Uint8Array(await blob.arrayBuffer())));
      };
      rec.current = { recorder, id, pieces };
      recorder.start(1000);
      setRecording(true);
    } catch (e) {
      if (String(e).includes("camera") || String(e).includes("NotAllowed") || String(e).includes("NotFound")) setNoCamera(true);
      else onError(e);
    }
  }

  async function check() {
    setRecording(false);
    setStep("checking");
    try {
      let take: string | null = null;
      const r = rec.current;
      if (r) {
        await new Promise<void>((done) => {
          r.recorder.onstop = () => done();
          r.recorder.stop();
        });
        const sent = await r.pieces.end();
        if (!sent.ok) throw sent.error;
        take = r.id;
        rec.current = null;
      }
      const res = await presenterApi.consentCheck(take);
      if (res.ok) {
        stopCamera();
        setStep("done");
      } else {
        setProblem({ key: res.face ? (`presenterFace_${res.face}` as Key) : notHeardKey(res), missing: res.face ? [] : res.missing });
        setStep("name");
      }
    } catch (e) {
      setStep("name");
      onError(e);
    }
  }

  return (
    <div className="modal-backdrop">
      <div className="modal voice-maker face-consent" role="dialog" aria-label={t("presenterAdd")} data-testid="face-consent" data-step={step}>
        <div className="modal-title">{t("presenterAdd")}</div>
        {step === "name" && (
          <>
            <p className="panel-note">{t("presenterConsentSteps")}</p>
            {problem && (
              <p className="panel-note warn" role="status" data-testid="face-consent-problem">
                {t(problem.key)}
                {problem.missing.length > 0 && ` ${t("consentMissing", { words: problem.missing.join(t("listComma")) })}`}
              </p>
            )}
            <label className="field-label" htmlFor="presenter-speaker">
              {t("presenterOnCamera")}
            </label>
            <input id="presenter-speaker" dir="auto" value={speaker} maxLength={40} onChange={(e) => setSpeaker(e.target.value)} data-testid="presenter-speaker" autoFocus />
            <MoreOptions id="face-owner" hint="presenterOwnerHint">
              <label className="field-label" htmlFor="presenter-owner">
                {t("presenterOwner")}
              </label>
              <input id="presenter-owner" dir="auto" value={owner} maxLength={40} onChange={(e) => setOwner(e.target.value)} data-testid="presenter-owner" />
              <p className="panel-note">{t("presenterOwnerNote")}</p>
            </MoreOptions>
            <div className="field-label">{t("myVoiceLanguage")}</div>
            <div className="chips" role="radiogroup" aria-label={t("myVoiceLanguage")}>
              {(["ar", "en"] as const).map((l) => (
                <button key={l} role="radio" aria-checked={faceLang === l} className={faceLang === l ? "chip on" : "chip"} onClick={() => setFaceLang(l)} data-testid={`presenter-lang-${l}`}>
                  {t(l === "ar" ? "myVoiceArabic" : "myVoiceEnglish")}
                </button>
              ))}
            </div>
            <div className="modal-row">
              <button className="ghost" onClick={close}>
                {t("cancel")}
              </button>
              <button className="primary" onClick={start} disabled={!speaker.trim()} data-testid="presenter-consent-start">
                {t("presenterCameraReady")}
              </button>
            </div>
          </>
        )}
        {step === "consent" && ask && (
          <>
            <p className="panel-note">{t("presenterConsentRead")}</p>
            {p.fake ? (
              <div className="presenter-camera stand-in" data-testid="presenter-camera">
                {t("presenterStandInCamera")}
              </div>
            ) : (
              <video ref={video} className="presenter-camera" muted playsInline data-testid="presenter-camera" />
            )}
            {noCamera && <p className="panel-note warn">{t("presenterNoCamera")}</p>}
            <blockquote className="consent-sentence" dir="auto" data-testid="presenter-sentence">
              {ask.sentence}
            </blockquote>
            <div className="consent-code" dir="ltr" data-testid="presenter-code" aria-label={t("myVoiceCode")}>
              {ask.spaced}
            </div>
            <div className="modal-row">
              <button className="ghost" onClick={close}>
                {t("cancel")}
              </button>
              <button className="primary" onClick={check} disabled={!recording} data-testid="presenter-said-it">
                {t("myVoiceSaidIt")}
              </button>
            </div>
          </>
        )}
        {step === "checking" && <p className="panel-note" aria-live="polite">{t("presenterChecking")}</p>}
        {step === "done" && (
          <>
            <p className="panel-note" data-testid="presenter-added">
              {t("presenterAdded", { name: speaker.trim() })}
            </p>
            <div className="modal-row">
              <button className="primary" onClick={onClose} data-testid="face-consent-close">
                {t("close")}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

/** The clip "Match lips to new voice" works on. */
export interface LipSyncClip {
  id: string;
  kind: string;
  speed: number;
  seconds: number;
}

/** "Match lips to new voice": the selected talking clip's lips follow new
 * words (read in a copied voice, recorded now, or the sound already under
 * it). Only for a person who agreed on camera; one undo step, marked as AI. */
export function LipSync(p: { clip: LipSyncClip | null; onDone: (s: Snapshot) => void; onError: (e: unknown) => void; onClose: () => void }) {
  const t = useT();
  const [state, setState] = useState<PresenterState | null>(null);
  const [voices, setVoices] = useState<VoiceProfile[]>([]);
  const [person, setPerson] = useState<string | null>(null);
  const [source, setSource] = useState<"voice" | "record" | "under">("record");
  const [voice, setVoice] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [tag, setTag] = useState(true);
  const [recording, setRecording] = useState(false);
  const [running, setRunning] = useState(false);
  const { onDone, onError, onClose } = p;
  const fail = usePresenterError(onError);
  const job = usePresenterProgress(running);
  useEffect(() => {
    presenterApi.state().then((s) => {
      setState(s);
      setPerson(s.people[0]?.id ?? null);
    }, onError);
    voiceApi.state().then((s) => {
      const vs = readingVoices(s.profiles);
      setVoices(vs);
      setVoice(vs[0]?.id ?? null);
      if (vs.length > 0) setSource("voice");
    }, () => {});
  }, [onError]);
  useEffect(() => {
    const un = listen<PresenterDone>("presenter-done", async (e) => {
      setRunning(false);
      if (e.payload.error) return fail(e.payload.error);
      if (e.payload.cancelled) return;
      onDone(await api.getProject());
      onClose();
    });
    return () => {
      un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [onDone, onClose]);
  // A recording left running stops when the box closes.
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

  const can = p.clip ? lipSyncable(p.clip.kind, p.clip.speed) : null;
  const photoMode = can === "photo";
  const ready = !!state && (state.pack.installed || state.fake);
  const photoBlocked = photoMode && !!state && !state.photo;
  const words: WordsSource | null =
    source === "voice" ? (voice && text.trim() ? { kind: "voice", profile: voice, text } : null) : source === "record" ? (recording ? { kind: "recorded" } : null) : { kind: "under" };
  const blocked = !p.clip || !ready || !person || (can !== "ok" && can !== "photo") || photoBlocked;

  async function go() {
    if (!p.clip || !person || !words) return;
    setRunning(true);
    setRecording(false);
    try {
      await presenterApi.lipSync(p.clip.id, person, words, tag ? t("presenterTagText") : null);
    } catch (e) {
      setRunning(false);
      fail(e);
    }
  }

  async function record() {
    try {
      await api.voiceStart();
      setRecording(true);
    } catch (e) {
      onError(e);
    }
  }

  const minutes = state && p.clip ? minutesFor(p.clip.seconds, state.pack.fit.secondsPerSecond) : 0;
  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && !running && !recording && onClose()}>
      <div className="modal change-voice lip-sync" role="dialog" aria-label={t("lipSyncTitle")} data-testid="lip-sync">
        <div className="modal-title">{t("lipSyncTitle")}</div>
        <p className="panel-note">{t(photoMode ? "lipSyncPhotoIntro" : "lipSyncIntro")}</p>
        {!p.clip && <p className="panel-note warn">{t("lipSyncPickClip")}</p>}
        {can === "notPicture" && <p className="panel-note warn">{t("presenterErrNotPicture")}</p>}
        {can === "speed" && <p className="panel-note warn">{t("presenterErrSpeed")}</p>}
        {photoBlocked && <p className="panel-note warn">{t("presenterErrPhotoOff")}</p>}
        {state && !ready && <p className="panel-note warn" data-testid="lip-sync-no-pack">{t("presenterErrNoPack")}</p>}
        {state && ready && state.people.length === 0 && <p className="panel-note warn" data-testid="lip-sync-no-person">{t("lipSyncNoPerson")}</p>}
        {state && state.people.length > 0 && (
          <>
            <div className="field-label">{t("lipSyncWho")}</div>
            <div className="chips" role="radiogroup" aria-label={t("lipSyncWho")}>
              {state.people.map((x) => (
                <button key={x.id} role="radio" aria-checked={person === x.id} className={person === x.id ? "chip on" : "chip"} onClick={() => setPerson(x.id)} disabled={running} data-testid="lip-sync-person">
                  <bdi>{x.name}</bdi>
                </button>
              ))}
            </div>
          </>
        )}
        <div className="field-label">{t("lipSyncWords")}</div>
        <div className="chips" role="radiogroup" aria-label={t("lipSyncWords")}>
          {(["voice", "record", "under"] as const).map((s) => (
            <button
              key={s}
              role="radio"
              aria-checked={source === s}
              className={source === s ? "chip on" : "chip"}
              onClick={() => setSource(s)}
              disabled={running || recording || (s === "voice" && voices.length === 0)}
              data-testid={`lip-sync-source-${s}`}
            >
              {t(s === "voice" ? "lipSyncMyVoice" : s === "record" ? "lipSyncRecord" : "lipSyncUnder")}
            </button>
          ))}
        </div>
        {source === "voice" && (
          <textarea dir="auto" rows={3} value={text} placeholder={t("lipSyncTextHint")} onChange={(e) => setText(e.target.value)} disabled={running} data-testid="lip-sync-text" />
        )}
        {source === "record" && (
          <p className="panel-note" data-testid="lip-sync-record-note">
            {t(recording ? "lipSyncRecording" : "lipSyncRecordNote")}
          </p>
        )}
        {source === "under" && <p className="panel-note">{t("lipSyncUnderNote")}</p>}
        <MoreOptions id="lip-sync" hint="lipSyncMoreHint">
          {source === "voice" && voices.length > 1 && (
            <>
              <div className="field-label">{t("lipSyncWhichVoice")}</div>
              <div className="chips" role="radiogroup" aria-label={t("lipSyncWhichVoice")}>
                {voices.map((v) => (
                  <button key={v.id} role="radio" aria-checked={voice === v.id} className={voice === v.id ? "chip on" : "chip"} onClick={() => setVoice(v.id)} disabled={running}>
                    <bdi>{v.name}</bdi>
                  </button>
                ))}
              </div>
            </>
          )}
          <label className="check-row">
            <input type="checkbox" checked={tag} onChange={(e) => setTag(e.target.checked)} disabled={running} data-testid="lip-sync-tag" />
            <span>{t("lipSyncTag")}</span>
          </label>
        </MoreOptions>
        <p className="panel-note" data-testid="lip-sync-note">
          {t("lipSyncConsentNote")}
          {minutes > 0 && ` ${t("lipSyncTime", { n: minutes })}`}
        </p>
        {running ? (
          <PresenterProgress job={job} onCancel={() => presenterApi.cancel().catch(onError)} />
        ) : (
          <div className="modal-row">
            <button className="ghost" onClick={onClose} disabled={recording}>
              {t("cancel")}
            </button>
            {source === "record" && !recording ? (
              <button className="primary" onClick={record} disabled={blocked} data-testid="lip-sync-record">
                {t("lipSyncStartRecording")}
              </button>
            ) : (
              <button className="primary" onClick={go} disabled={blocked || !words} data-testid="lip-sync-go">
                {t(source === "record" ? "lipSyncStopAndGo" : "lipSyncGo")}
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
