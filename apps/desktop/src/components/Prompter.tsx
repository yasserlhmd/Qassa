import { useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import { api, scriptApi, type VideoFormat } from "../api";
import { useT } from "../i18n";
import type { Snapshot } from "../types";
import { fileName } from "../types";
import {
  COUNTDOWN,
  SIZE_DEFAULT,
  SIZE_MAX,
  SIZE_MIN,
  WPM_DEFAULT,
  WPM_MAX,
  WPM_MIN,
  clamp,
  countWords,
  escapeCloses,
  nextOffset,
  pixelsPerSecond,
  readClock,
  readSeconds,
  recordingExt,
  serialQueue,
  shapeOf,
  wordsPerLine,
} from "../prompterMath";

const STORE = "qassa.prompter";
const LINE = 1.5;

interface Saved {
  script: string;
  wpm: number;
  size: number;
  mirror: boolean;
  countdown: boolean;
}

function load(): Saved {
  const base: Saved = { script: "", wpm: WPM_DEFAULT, size: SIZE_DEFAULT, mirror: false, countdown: true };
  try {
    const raw = localStorage.getItem(STORE);
    if (!raw) return base;
    const s = JSON.parse(raw) as Partial<Saved>;
    return {
      script: typeof s.script === "string" ? s.script : "",
      wpm: clamp(Number(s.wpm ?? WPM_DEFAULT), WPM_MIN, WPM_MAX),
      size: clamp(Number(s.size ?? SIZE_DEFAULT), SIZE_MIN, SIZE_MAX),
      mirror: s.mirror === true,
      countdown: s.countdown !== false,
    };
  } catch {
    return base;
  }
}

function store(s: Saved) {
  try {
    localStorage.setItem(STORE, JSON.stringify(s));
  } catch {
    /* storage unavailable */
  }
}

/** The first recording format this webview can make. */
function recorderType(): string {
  const types = ["video/webm;codecs=vp9,opus", "video/webm;codecs=vp8,opus", "video/webm", "video/mp4"];
  try {
    return types.find((m) => MediaRecorder.isTypeSupported(m)) ?? "";
  } catch {
    return "";
  }
}

type Phase = "edit" | "count" | "run";

/** Opens a saved recording as a new video in the editor. */
export async function openRecording(path: string, format: VideoFormat): Promise<Snapshot> {
  await api.createProject(format, fileName(path).replace(/\.[^.]+$/, ""));
  return api.importMedia([path]);
}

/** "Read from a script": a teleprompter that fills the window. The words
 * move up past a reading line at a chosen speed, over the camera if wanted,
 * and the camera can be recorded into the library. Each saved recording is
 * also given to `onSaved`, so it can still be found after closing. */
export function Prompter(p: {
  onClose: () => void;
  /** Without it there is no "Open in the editor" (the recording goes to `onSaved`). */
  onOpen?: (snap: Snapshot) => void;
  onError: (e: unknown) => void;
  onSaved?: (path: string, format: VideoFormat) => void;
  /** Words to read (Make an ad's beats); the saved script is left as it was. */
  script?: string;
  /** A heading in place of "Read from a script". */
  title?: string;
}) {
  const t = useT();
  const [saved] = useState(load);
  const [script, setScript] = useState(p.script ?? saved.script);
  const [wpm, setWpm] = useState(saved.wpm);
  const [size, setSize] = useState(saved.size);
  const [mirror, setMirror] = useState(saved.mirror);
  const [countdown, setCountdown] = useState(saved.countdown);
  const [phase, setPhase] = useState<Phase>("edit");
  const [count, setCount] = useState(COUNTDOWN);
  const [paused, setPaused] = useState(false);
  const [atEnd, setAtEnd] = useState(false);
  const [stream, setStream] = useState<MediaStream | null>(null);
  const [cameraBusy, setCameraBusy] = useState(false);
  const [cameraFailed, setCameraFailed] = useState(false);
  const [recording, setRecording] = useState(false);
  const [savingRec, setSavingRec] = useState(false);
  const [recPath, setRecPath] = useState<string | null>(null);
  const [recFailed, setRecFailed] = useState(false);
  const [recFormat, setRecFormat] = useState<VideoFormat>("landscape");

  const textRef = useRef<HTMLDivElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const offset = useRef(0);
  const wpmRef = useRef(wpm);
  const recorder = useRef<MediaRecorder | null>(null);
  /** A recording is being set up (so a double click starts only one). */
  const startingRec = useRef(false);
  const streamRef = useRef<MediaStream | null>(null);

  const given = p.script;
  const words = countWords(script);
  const empty = words === 0;
  const wordsRef = useRef(words);

  useEffect(() => {
    store({ script: given === undefined ? script : saved.script, wpm, size, mirror, countdown });
  }, [script, wpm, size, mirror, countdown, given, saved.script]);
  useEffect(() => {
    wpmRef.current = wpm;
    wordsRef.current = words;
  }, [wpm, words]);

  /** Moves the words to `px` without a React render. */
  const place = useCallback((px: number) => {
    offset.current = px;
    const el = textRef.current;
    if (!el) return;
    el.style.transform = `translateY(${-px}px)`;
    el.dataset.offset = String(Math.round(px));
  }, []);

  // 3, 2, 1, then go.
  useEffect(() => {
    if (phase !== "count") return;
    if (count <= 0) {
      setPhase("run");
      return;
    }
    const id = setTimeout(() => setCount((c) => c - 1), 1000);
    return () => clearTimeout(id);
  }, [phase, count]);

  // The scroll itself: one step per frame, at the speed the words need.
  useEffect(() => {
    if (phase !== "run" || paused) return;
    let raf = 0;
    let last = performance.now();
    const step = (now: number) => {
      const dt = Math.min(0.1, (now - last) / 1000);
      last = now;
      const el = textRef.current;
      if (el) {
        const height = el.offsetHeight;
        const line = (parseFloat(getComputedStyle(el).fontSize) || SIZE_DEFAULT) * LINE;
        const speed = pixelsPerSecond(wpmRef.current, wordsPerLine(wordsRef.current, height, line), line);
        const next = nextOffset(offset.current, dt, speed, height);
        place(next);
        if (next >= height) {
          setPaused(true);
          setAtEnd(true);
          return;
        }
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [phase, paused, place]);

  const start = useCallback(() => {
    if (empty) return;
    place(0);
    setAtEnd(false);
    setPaused(false);
    setCount(COUNTDOWN);
    setPhase(countdown ? "count" : "run");
  }, [empty, countdown, place]);

  const restart = () => {
    place(0);
    setAtEnd(false);
    if (phase === "run") setPaused(true);
  };

  const togglePause = useCallback(() => {
    if (phase !== "run") return;
    if (atEnd) {
      place(0);
      setAtEnd(false);
      setPaused(false);
      return;
    }
    setPaused((v) => !v);
  }, [phase, atEnd, place]);

  // The camera: on when asked, off when leaving.
  const stopCamera = useCallback(() => {
    streamRef.current?.getTracks().forEach((tr) => tr.stop());
    streamRef.current = null;
    setStream(null);
  }, []);

  async function toggleCamera() {
    if (stream) {
      if (recorder.current?.state === "recording") recorder.current.stop();
      stopCamera();
      return;
    }
    setCameraFailed(false);
    setCameraBusy(true);
    try {
      if (!navigator.mediaDevices?.getUserMedia) throw new Error("no camera support");
      let s: MediaStream;
      try {
        s = await navigator.mediaDevices.getUserMedia({ video: true, audio: true });
      } catch {
        // No microphone, or it is busy: the picture alone is still useful.
        s = await navigator.mediaDevices.getUserMedia({ video: true });
      }
      streamRef.current = s;
      setStream(s);
    } catch {
      setCameraFailed(true);
    } finally {
      setCameraBusy(false);
    }
  }

  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    v.srcObject = stream;
    if (stream) v.play().catch(() => {});
  }, [stream, phase]);

  useEffect(
    () => () => {
      if (recorder.current?.state === "recording") recorder.current.stop();
      streamRef.current?.getTracks().forEach((tr) => tr.stop());
    },
    [],
  );

  // Each piece goes to the file about every second, so a long recording is
  // never held in memory; stopping gives the file its name.
  async function startRecording() {
    if (!stream) return;
    setRecFailed(false);
    setRecPath(null);
    let rec: MediaRecorder;
    let id: string;
    const type = recorderType();
    try {
      rec = type ? new MediaRecorder(stream, { mimeType: type }) : new MediaRecorder(stream);
      id = await api.recordingStart(recordingExt(type || rec.mimeType || ""));
    } catch {
      setRecFailed(true);
      return;
    }
    const s = stream.getVideoTracks()[0]?.getSettings();
    const format = shapeOf(s?.width, s?.height);
    // The words read in this take, kept beside it for script-true captions.
    const read = script;
    const pieces = serialQueue();
    rec.ondataavailable = (e) => {
      const blob = e.data;
      if (blob.size > 0) pieces.push(async () => api.recordingAppend(id, new Uint8Array(await blob.arrayBuffer())));
    };
    rec.onstop = async () => {
      setRecording(false);
      recorder.current = null;
      setSavingRec(true);
      try {
        const sent = await pieces.end();
        if (!sent.ok) {
          await api.recordingCancel(id).catch(() => {});
          throw sent.error;
        }
        const path = await api.recordingFinish(id);
        await scriptApi.remember(path, read).catch(() => {});
        setRecPath(path);
        setRecFormat(format);
        p.onSaved?.(path, format);
      } catch (e) {
        setRecFailed(true);
        p.onError(e);
      } finally {
        setSavingRec(false);
      }
    };
    try {
      rec.start(1000);
    } catch {
      await api.recordingCancel(id).catch(() => {});
      setRecFailed(true);
      return;
    }
    recorder.current = rec;
    setRecording(true);
    if (phase === "edit") start();
  }

  function toggleRecording() {
    if (recorder.current?.state === "recording") recorder.current.stop();
    else if (!startingRec.current) {
      startingRec.current = true;
      void startRecording().finally(() => {
        startingRec.current = false;
      });
    }
  }

  async function openInEditor() {
    if (!recPath || !p.onOpen) return;
    try {
      p.onOpen(await openRecording(recPath, recFormat));
    } catch (e) {
      p.onError(e);
    }
  }

  // Leaving stops the recorder; what was recorded is still saved.
  const close = p.onClose;

  // Space pauses and goes on; Escape closes (not while typing or recording).
  useEffect(() => {
    const typing = (e: KeyboardEvent) => e.target instanceof HTMLTextAreaElement;
    const down = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        const tag = e.target instanceof Element ? e.target.tagName : undefined;
        if (!escapeCloses(tag, recording)) return;
        e.preventDefault();
        close();
      } else if (e.key === " " && phase !== "edit" && !typing(e)) {
        e.preventDefault();
        if (!e.repeat) togglePause();
      }
    };
    const up = (e: KeyboardEvent) => {
      if (e.key === " " && phase !== "edit" && !typing(e)) e.preventDefault();
    };
    window.addEventListener("keydown", down, true);
    window.addEventListener("keyup", up, true);
    return () => {
      window.removeEventListener("keydown", down, true);
      window.removeEventListener("keyup", up, true);
    };
  }, [phase, togglePause, close, recording]);

  const seconds = readSeconds(words, wpm);
  const style = { "--prompter-size": `${size}px`, "--prompter-line": LINE } as CSSProperties;

  return (
    <div className="prompter" data-testid="prompter" data-phase={phase} data-mirror={mirror ? "on" : "off"} style={style} role="dialog" aria-label={p.title ?? t("prompterTitle")}>
      <header className="prompter-top">
        <div className="prompter-heading">
          <div className="modal-title">{p.title ?? t("prompterTitle")}</div>
          <span className="panel-note">{t("prompterKeys")}</span>
        </div>
        <button className="ghost" onClick={close} data-testid="prompter-close">
          {t("close")}
        </button>
      </header>

      <main className="prompter-main">
        {phase === "edit" ? (
          <div className="prompter-edit">
            <p className="panel-note">{t("prompterIntro")}</p>
            <textarea
              className="prompter-script"
              dir="auto"
              value={script}
              onChange={(e) => setScript(e.target.value)}
              placeholder={t("prompterPlaceholder")}
              aria-label={t("prompterPlaceholder")}
              data-testid="prompter-script"
            />
            <p className="panel-note" data-testid="prompter-estimate">
              {empty ? t("prompterEmpty") : t("prompterWords", { n: words, time: readClock(seconds) })}
            </p>
          </div>
        ) : (
          <div className="prompter-stage">
            {stream && <video ref={videoRef} className="prompter-video" muted playsInline autoPlay />}
            <div className="prompter-flip">
              <div ref={textRef} className="prompter-text" dir="auto" data-testid="prompter-text" data-offset="0">
                {script}
              </div>
            </div>
            <div className="prompter-line" aria-hidden="true" />
            {phase === "count" && (
              <div className="prompter-countdown" data-testid="prompter-countdown" aria-live="assertive">
                {count}
              </div>
            )}
            {atEnd && <div className="prompter-end">{t("prompterEnd")}</div>}
          </div>
        )}
        {phase === "edit" && stream && <video ref={videoRef} className="prompter-preview" muted playsInline autoPlay />}
      </main>

      {(cameraFailed || recording || savingRec || recPath || recFailed) && (
        <div className="prompter-notes" aria-live="polite">
          {cameraFailed && <p className="panel-note warn" data-testid="prompter-camera-failed">{t("prompterCameraFailed")}</p>}
          {recording && <p className="panel-note prompter-rec-on">{t("prompterRecording")}</p>}
          {savingRec && <p className="panel-note">{t("prompterSaving")}</p>}
          {recFailed && <p className="panel-note warn">{t("prompterRecordFailed")}</p>}
          {recPath && !recording && (
            <p className="panel-note prompter-saved" data-testid="prompter-saved">
              <span>{t("prompterSaved", { name: fileName(recPath) })}</span>
              {p.onOpen && (
                <button className="soft" onClick={openInEditor} data-testid="prompter-open">
                  {t("prompterOpenEditor")}
                </button>
              )}
            </p>
          )}
        </div>
      )}

      <footer className="prompter-bar">
        <div className="prompter-buttons">
          {phase === "edit" ? (
            <button className="primary" onClick={start} disabled={empty} data-testid="prompter-start">
              {t("prompterStart")}
            </button>
          ) : (
            <>
              <button className="primary" onClick={togglePause} disabled={phase !== "run"} data-testid="prompter-pause">
                {paused ? t("prompterResume") : t("prompterPause")}
              </button>
              <button className="soft" onClick={restart} data-testid="prompter-restart">
                {t("prompterRestart")}
              </button>
              <button
                className="soft"
                onClick={() => {
                  setPhase("edit");
                  setPaused(false);
                  setAtEnd(false);
                }}
                data-testid="prompter-edit"
              >
                {t("prompterEdit")}
              </button>
            </>
          )}
          <button
            className={`soft prompter-record${recording ? " on" : ""}`}
            onClick={toggleRecording}
            disabled={!stream || savingRec || (empty && !recording)}
            title={stream ? undefined : t("prompterRecordNeedsCamera")}
            data-testid="prompter-record"
          >
            <span className="rec-dot" aria-hidden="true" />
            {recording ? t("prompterStopRecord") : t("prompterRecord")}
          </button>
        </div>

        <label className="prompter-slider">
          <span className="field-label">{t("prompterSpeed", { n: wpm })}</span>
          <input
            type="range"
            min={WPM_MIN}
            max={WPM_MAX}
            step={5}
            value={wpm}
            onChange={(e) => setWpm(clamp(Number(e.target.value), WPM_MIN, WPM_MAX))}
            data-testid="prompter-speed"
          />
        </label>
        <label className="prompter-slider">
          <span className="field-label">{t("prompterSize")}</span>
          <input
            type="range"
            min={SIZE_MIN}
            max={SIZE_MAX}
            step={2}
            value={size}
            onChange={(e) => setSize(clamp(Number(e.target.value), SIZE_MIN, SIZE_MAX))}
            data-testid="prompter-size"
          />
        </label>

        <div className="chips">
          <button className={`chip${mirror ? " on" : ""}`} aria-pressed={mirror} onClick={() => setMirror((m) => !m)} data-testid="prompter-mirror" title={t("prompterMirrorHint")}>
            {t("prompterMirror")}
          </button>
          <button className={`chip${countdown ? " on" : ""}`} aria-pressed={countdown} onClick={() => setCountdown((c) => !c)} data-testid="prompter-countdown-toggle">
            {t("prompterCountdownToggle")}
          </button>
          <button className={`chip${stream ? " on" : ""}`} aria-pressed={!!stream} onClick={toggleCamera} disabled={cameraBusy} data-testid="prompter-camera">
            {t("prompterCamera")}
          </button>
        </div>
      </footer>
    </div>
  );
}
