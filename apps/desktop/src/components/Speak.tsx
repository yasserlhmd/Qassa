import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, voiceApi, type TtsVoice } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { languageName } from "../langNames";
import { niceSize } from "../shortsMath";
import { looksArabic } from "../speakMath";
import { formatClock, type Snapshot, type Time } from "../types";
import { isProfileVoice, profileVoice, readingVoices, type VoiceState } from "../voiceMath";

const SPEEDS: { speed: number; label: Key }[] = [
  { speed: 0.85, label: "speakSlower" },
  { speed: 1, label: "speakNormal" },
  { speed: 1.15, label: "speakFaster" },
];

/** "Read text aloud": type or paste words, pick a voice, hear it, put it at the playhead. */
export function Speak(p: { at: Time; start: string; onDone: (s: Snapshot) => void; onError: (e: unknown) => void; onClose: () => void }) {
  const t = useT();
  const { lang } = useLang();
  const [text, setText] = useState(p.start);
  const [voices, setVoices] = useState<TtsVoice[]>([]);
  const [voiceId, setVoiceId] = useState<string | null>(null);
  const [speed, setSpeed] = useState(1);
  const [job, setJob] = useState<{ stage: "download" | "speak"; progress: number; place: boolean } | null>(null);
  const audio = useRef<HTMLAudioElement | null>(null);
  const { onDone, onError, onClose } = p;
  const place = useRef(false);
  // Copied voices ("Read in my voice"), when the person made any.
  const [mine, setMine] = useState<VoiceState | null>(null);
  const [fellBack, setFellBack] = useState(false);

  useEffect(() => {
    api.ttsVoices().then(setVoices, onError);
    voiceApi.state().then(setMine, () => setMine(null));
  }, [onError]);
  // Follow the text's language until the person picks a voice themselves.
  const picked = useRef(false);
  useEffect(() => {
    if (picked.current || voices.length === 0) return;
    const want = looksArabic(text) || (!text.trim() && lang === "ar") ? "ar" : "en";
    setVoiceId(voices.find((v) => v.language === want)?.id ?? voices[0].id);
  }, [text, voices, lang]);

  useEffect(() => {
    const unP = listen<{ stage: "download" | "speak"; progress: number }>("tts-progress", (e) => setJob((j) => ({ ...e.payload, place: j?.place ?? false })));
    const unD = listen<{ error: string | null; cancelled: boolean; preview: boolean; fellBack?: boolean }>("tts-done", async (e) => {
      setJob(null);
      setFellBack(!!e.payload.fellBack);
      setVoices((vs) => vs.map((v) => (v.id === voiceId ? { ...v, missing: 0 } : v)));
      if (e.payload.error) return onError(e.payload.error);
      if (e.payload.cancelled) return;
      if (e.payload.preview) {
        const bytes = await api.ttsPreview();
        audio.current?.pause();
        audio.current = new Audio(URL.createObjectURL(new Blob([bytes], { type: "audio/wav" })));
        audio.current.play().catch(() => {});
      } else if (place.current) {
        onDone(await api.getProject());
        onClose();
      }
    });
    return () => {
      unP.then((f) => f());
      unD.then((f) => f());
      audio.current?.pause();
    };
  }, [onDone, onError, onClose, voiceId]);

  const copies = readingVoices(mine?.profiles ?? []);
  const copy = isProfileVoice(voiceId) ? (copies.find((c) => profileVoice(c.id) === voiceId) ?? null) : null;
  const piper = voices.find((v) => v.id === voiceId) ?? null;
  const voice = copy ? { id: profileVoice(copy.id), missing: mine?.makeBytes ?? 0 } : piper;
  async function run(onTimeline: boolean) {
    if (!voice) return;
    place.current = onTimeline;
    setFellBack(false);
    setJob({ stage: voice.missing > 0 ? "download" : "speak", progress: 0, place: onTimeline });
    try {
      await api.ttsSpeak(text, voice.id, speed, onTimeline ? p.at : null);
    } catch (e) {
      setJob(null);
      onError(e);
    }
  }
  const busy = job !== null;
  const empty = !text.trim();
  const byLang = ["ar", "en"].map((l) => ({ l, vs: voices.filter((v) => v.language === l) }));

  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && !busy && onClose()}>
      <div className="modal speak-modal" role="dialog" aria-label={t("speakTitle")} data-testid="speak-modal">
        <h2>{t("speakTitle")}</h2>
        <textarea
          className="speak-text"
          dir="auto"
          rows={5}
          value={text}
          placeholder={t("speakPlaceholder")}
          onChange={(e) => setText(e.target.value)}
          disabled={busy}
          data-testid="speak-text"
          autoFocus
        />
        {copies.length > 0 && (
          <div className="speak-voices" data-testid="speak-mine">
            <div className="field-label">{t("myVoiceRead")}</div>
            <div className="chips">
              {copies.map((c) => (
                <button
                  key={c.id}
                  className={profileVoice(c.id) === voiceId ? "chip on" : "chip"}
                  onClick={() => {
                    picked.current = true;
                    setVoiceId(profileVoice(c.id));
                  }}
                  disabled={busy}
                  data-voice-id={profileVoice(c.id)}
                >
                  {c.own ? t("myVoiceChip", { name: c.name }) : c.name}
                </button>
              ))}
            </div>
          </div>
        )}
        {byLang.map(({ l, vs }) => (
          <div key={l} className="speak-voices">
            <div className="field-label">{languageName(l, lang)}</div>
            <div className="chips">
              {vs.map((v) => (
                <button
                  key={v.id}
                  className={v.id === voiceId ? "chip on" : "chip"}
                  onClick={() => {
                    picked.current = true;
                    setVoiceId(v.id);
                  }}
                  disabled={busy}
                  data-voice-id={v.id}
                >
                  {v.name} · {t(v.female ? "speakWoman" : "speakMan")}
                </button>
              ))}
            </div>
          </div>
        ))}
        {copy && (
          <p className="panel-note" data-testid="speak-licence">
            {t("myVoiceMarked")}
            {(mine?.makeBytes ?? 0) > 0 && ` ${t("speakDownload", { size: niceSize(mine?.makeBytes ?? 0) })}`}
          </p>
        )}
        {!copy && piper && (
          <p className="panel-note" data-testid="speak-licence">
            {t(piper.free ? "speakFree" : "speakCheck", { licence: piper.licence })}
            {piper.missing > 0 && ` ${t("speakDownload", { size: niceSize(piper.missing) })}`}
          </p>
        )}
        {fellBack && (
          <p className="panel-note warn" role="status" data-testid="speak-fell-back">
            {t("myVoiceFellBack")}
          </p>
        )}
        <div className="field-label">{t("speakPace")}</div>
        <div className="chips">
          {SPEEDS.map((s) => (
            <button key={s.speed} className={speed === s.speed ? "chip on" : "chip"} onClick={() => setSpeed(s.speed)} disabled={busy}>
              {t(s.label)}
            </button>
          ))}
        </div>
        {job && (
          <>
            <div className="progress" aria-hidden>
              <div className="progress-bar" style={{ width: `${Math.round((job.stage === "speak" ? 1 : job.progress) * 100)}%` }} />
            </div>
            <p className="panel-note" data-testid="speak-progress">
              {job.stage === "download" ? t("speakDownloading", { n: Math.round(job.progress * 100) }) : t("speakWorking")}
            </p>
          </>
        )}
        <div className="modal-row">
          <button className="ghost" onClick={() => (busy ? api.ttsCancel().catch(onError) : onClose())}>
            {t("cancel")}
          </button>
          <button onClick={() => run(false)} disabled={busy || empty || !voice} data-testid="speak-hear">
            {t("speakHear")}
          </button>
          <button className="primary" onClick={() => run(true)} disabled={busy || empty || !voice} data-testid="speak-add">
            {t("speakAdd", { at: formatClock(p.at) })}
          </button>
        </div>
      </div>
    </div>
  );
}
