import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { recordingExt, serialQueue } from "../prompterMath";
import { countdownSteps, recordClock } from "../sceneMath";

/** The first recording format this webview can make. */
function recorderType(): string {
  const types = ["video/webm;codecs=vp9,opus", "video/webm;codecs=vp8,opus", "video/webm", "video/mp4"];
  try {
    return types.find((m) => MediaRecorder.isTypeSupported(m)) ?? "";
  } catch {
    return "";
  }
}

/** End-to-end tests (no screen to share there) hand in a prepared recording. */
const testRecording = () => (window as { __qassaScreenRecording?: () => string }).__qassaScreenRecording;

/** A finished recording; `seconds` is the recorder's own clock, used when
 * the file does not say its length. */
export interface ScreenTake { path: string; width: number; height: number; seconds?: number }

/**
 * My screen: the system's own picker chooses a window or the whole screen
 * (on Linux the desktop portal, which works on Wayland too), the voice is
 * added from the microphone when asked, a 3-2-1 countdown, then a Stop
 * button. Everything stays on this computer: the recording is saved in the
 * library's Recordings folder as it goes.
 */
export function ScreenRecorder(p: { withVoice: boolean; onDone: (take: ScreenTake) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [phase, setPhase] = useState<"idle" | "count" | "run" | "saving">("idle");
  const [count, setCount] = useState(3);
  const [elapsed, setElapsed] = useState(0);
  const [failed, setFailed] = useState(false);
  const streams = useRef<MediaStream[]>([]);
  const rec = useRef<{ recorder: MediaRecorder | null; id: string | null; started: number; size: [number, number] } | null>(null);
  /** False once the panel is closed: nothing may start or finish after that. */
  const alive = useRef(true);
  const canShare = typeof navigator !== "undefined" && !!navigator.mediaDevices?.getDisplayMedia;

  const stopStreams = () => {
    streams.current.forEach((s) => s.getTracks().forEach((tr) => tr.stop()));
    streams.current = [];
  };
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      // Closed while recording: stop and throw the half-saved file away.
      if (rec.current?.recorder?.state === "recording") rec.current.recorder.stop();
      rec.current = null;
      stopStreams();
    };
  }, []);
  useEffect(() => {
    if (phase !== "run") return;
    const id = window.setInterval(() => setElapsed((Date.now() - (rec.current?.started ?? Date.now())) / 1000), 250);
    return () => window.clearInterval(id);
  }, [phase]);

  async function countdown() {
    setPhase("count");
    for (const n of countdownSteps(3)) {
      setCount(n);
      await new Promise((r) => window.setTimeout(r, 1000));
    }
  }

  async function start() {
    setFailed(false);
    if (testRecording()) {
      await countdown();
      if (!alive.current) return;
      rec.current = { recorder: null, id: null, started: Date.now(), size: [1280, 720] };
      setElapsed(0);
      setPhase("run");
      return;
    }
    let screen: MediaStream;
    try {
      // The system asks which window or screen; nothing is shared until then.
      screen = await navigator.mediaDevices.getDisplayMedia({ video: { frameRate: 30 }, audio: false });
    } catch {
      setFailed(true);
      return;
    }
    streams.current = [screen];
    const tracks = [...screen.getVideoTracks()];
    if (p.withVoice) {
      try {
        const mic = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true } });
        streams.current.push(mic);
        tracks.push(...mic.getAudioTracks());
      } catch {
        /* no microphone: the screen alone is still useful */
      }
    }
    // Sharing stopped from the system's own bar ends the recording too.
    screen.getVideoTracks()[0]?.addEventListener("ended", () => {
      if (rec.current?.recorder?.state === "recording") rec.current.recorder.stop();
    });
    await countdown();
    // Closed during 3-2-1: nothing is recorded.
    if (!alive.current) {
      stopStreams();
      return;
    }
    const stream = new MediaStream(tracks);
    const type = recorderType();
    let recorder: MediaRecorder;
    let id: string;
    try {
      recorder = type ? new MediaRecorder(stream, { mimeType: type }) : new MediaRecorder(stream);
      id = await api.recordingStart(recordingExt(type || recorder.mimeType || ""));
      if (!alive.current) {
        stopStreams();
        await api.recordingCancel(id).catch(() => {});
        return;
      }
    } catch (e) {
      stopStreams();
      setPhase("idle");
      p.onError(e);
      return;
    }
    const s = screen.getVideoTracks()[0]?.getSettings();
    const pieces = serialQueue();
    recorder.ondataavailable = (e) => {
      const blob = e.data;
      if (blob.size > 0) pieces.push(async () => api.recordingAppend(id, new Uint8Array(await blob.arrayBuffer())));
    };
    recorder.onstop = async () => {
      stopStreams();
      const seconds = (Date.now() - started) / 1000;
      if (!alive.current) {
        await pieces.end();
        await api.recordingCancel(id).catch(() => {});
        return;
      }
      setPhase("saving");
      try {
        const sent = await pieces.end();
        if (!sent.ok) {
          await api.recordingCancel(id).catch(() => {});
          throw sent.error;
        }
        const path = await api.recordingFinish(id);
        // Closed while saving: it stays in Recordings, nothing more.
        if (!alive.current) return;
        p.onDone({ path, width: s?.width ?? 1920, height: s?.height ?? 1080, seconds });
      } catch (e) {
        if (alive.current) p.onError(e);
      } finally {
        if (alive.current) setPhase("idle");
      }
    };
    const started = Date.now();
    rec.current = { recorder, id, started, size: [s?.width ?? 1920, s?.height ?? 1080] };
    recorder.start(1000);
    setElapsed(0);
    setPhase("run");
  }

  function stop() {
    const r = rec.current;
    if (!r) return;
    const hook = testRecording();
    if (!r.recorder && hook) {
      rec.current = null;
      setPhase("idle");
      p.onDone({ path: hook(), width: r.size[0], height: r.size[1], seconds: (Date.now() - r.started) / 1000 });
      return;
    }
    if (r.recorder?.state === "recording") r.recorder.stop();
  }

  return (
    <div className="nf-screen" data-testid="nf-screen-recorder" data-phase={phase}>
      {phase === "idle" && (
        <button className="primary" onClick={start} disabled={!canShare && !testRecording()} data-testid="nf-record-screen">
          {t("nfRecordScreen")}
        </button>
      )}
      {phase === "count" && (
        <div className="nf-countdown" role="status" aria-live="assertive" data-testid="nf-countdown">
          {count}
        </div>
      )}
      {phase === "run" && (
        <div className="ad-row">
          <span className="nf-rec-dot" aria-hidden />
          <bdi dir="ltr" className="nf-rec-clock">
            {recordClock(elapsed)}
          </bdi>
          <button className="primary" onClick={stop} data-testid="nf-stop-screen">
            {t("nfStopScreen")}
          </button>
        </div>
      )}
      {phase === "saving" && <p className="panel-note">{t("nfSavingScreen")}</p>}
      {(failed || (!canShare && !testRecording())) && (
        <p className="panel-note warn" data-testid="nf-screen-failed">
          {t("nfScreenCantRecord")}
        </p>
      )}
    </div>
  );
}
