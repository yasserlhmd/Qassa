import { useEffect, useRef, useState } from "react";
import { MoreOptions } from "./MoreOptions";
import { listen as onEvent } from "@tauri-apps/api/event";
import { api, makeApi } from "../api";
import { MUSIC_MOODS, partReady, type MakeState, type MusicMood } from "../makeMath";
import { useT, type Key } from "../i18n";
import type { Snapshot, Time } from "../types";
import { MusicIcon } from "./Icons";
import { beatError } from "../chatMath";

export type Mood = "chill" | "upbeat" | "inspiring" | "arabic" | "calm" | "drums";

export const MOODS: { mood: Mood; name: Key; note: Key; tone: string }[] = [
  { mood: "calm", name: "moodCalm", note: "moodCalmNote", tone: "#5aa9e6" },
  { mood: "chill", name: "moodChill", note: "moodChillNote", tone: "#9b7bff" },
  { mood: "upbeat", name: "moodUpbeat", note: "moodUpbeatNote", tone: "#ff7a45" },
  { mood: "inspiring", name: "moodInspiring", note: "moodInspiringNote", tone: "#ffc145" },
  { mood: "arabic", name: "moodArabic", note: "moodArabicNote", tone: "#2fbf8f" },
  { mood: "drums", name: "moodDrums", note: "moodDrumsNote", tone: "#e0607e" },
];

/** Side panel: original music written for this video's length. Listen to a
 * mood, ask for another take, and put it under the video in one step. */
export type Effect = "whoosh" | "pop" | "ding" | "click" | "rise" | "boom";
export const EFFECTS: { effect: Effect; name: Key }[] = [
  { effect: "whoosh", name: "sfxWhoosh" },
  { effect: "pop", name: "sfxPop" },
  { effect: "ding", name: "sfxDing" },
  { effect: "click", name: "sfxClick" },
  { effect: "rise", name: "sfxRise" },
  { effect: "boom", name: "sfxBoom" },
];

export function MusicPanel(p: { snap: Snapshot; playhead: Time; onSnap: (s: Snapshot) => void; onError: (e: unknown) => void; onClose: () => void }) {
  const t = useT();
  const [mood, setMood] = useState<Mood>("calm");
  const [seeds, setSeeds] = useState<Record<string, number>>({});
  const [playing, setPlaying] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const audio = useRef<HTMLAudioElement | null>(null);
  const seed = (m: Mood) => seeds[m] ?? 1;
  const added = p.snap.timeline.tracks.find((tr) => tr.kind === "audio" && tr.name === "Music" && tr.clips.length > 0);

  useEffect(() => () => audio.current?.pause(), []);

  async function listen(m: Mood, s = seed(m)) {
    audio.current?.pause();
    const key = `${m}:${s}`;
    if (playing === key) {
      setPlaying(null);
      return;
    }
    setPlaying(key);
    try {
      const bytes = await api.musicPreview(m, s);
      const url = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
      const a = new Audio(url);
      a.onended = () => setPlaying((k) => (k === key ? null : k));
      audio.current = a;
      await a.play();
    } catch (e) {
      setPlaying(null);
      p.onError(e);
    }
  }

  function another(m: Mood) {
    const s = seed(m) + 1;
    setSeeds((o) => ({ ...o, [m]: s }));
    setMood(m);
    listen(m, s);
  }

  const [sfxNote, setSfxNote] = useState<string | null>(null);
  async function hear(e: Effect) {
    audio.current?.pause();
    setPlaying(null);
    try {
      const bytes = await api.sfxPreview(e);
      const a = new Audio(URL.createObjectURL(new Blob([bytes], { type: "audio/wav" })));
      audio.current = a;
      await a.play();
    } catch (err) {
      p.onError(err);
    }
  }
  async function addEffects(e?: Effect) {
    setBusy(true);
    try {
      const r = await api.addSoundEffects(e, e ? p.playhead : undefined);
      p.onSnap(r.snap);
      setSfxNote(r.placed > 0 ? t("sfxAdded", { n: r.placed }) : t("sfxNone"));
    } catch (err) {
      p.onError(err);
    } finally {
      setBusy(false);
    }
  }

  const [beatNote, setBeatNote] = useState<string | null>(null);
  async function cutToBeats() {
    setBusy(true);
    try {
      const r = await api.cutToBeats();
      p.onSnap(r.snap);
      setBeatNote(t("beatCutDone", { n: r.clips, bpm: Math.round(r.bpm) }));
    } catch (err) {
      const why = beatError(err);
      if (why) setBeatNote(t(`chatErr:${why}`));
      else p.onError(err);
    } finally {
      setBusy(false);
    }
  }

  async function add() {
    audio.current?.pause();
    setPlaying(null);
    setBusy(true);
    try {
      p.onSnap(await api.addMusic(mood, seed(mood)));
    } catch (e) {
      p.onError(e);
    } finally {
      setBusy(false);
    }
  }

  return (
    <aside className="side-panel" data-testid="music-panel" aria-label={t("music")}>
      <div className="panel-head">
        <span className="panel-title icon-text">
          <MusicIcon />
          {t("music")}
        </span>
        <button className="ghost icon-only" onClick={p.onClose} title={t("close")}>
          ✕
        </button>
      </div>
      <div className="panel-body">
        <p className="panel-note">{t("musicIntro")}</p>
        <div className="mood-list">
          {MOODS.map((m) => {
            const on = mood === m.mood;
            const isPlaying = playing === `${m.mood}:${seed(m.mood)}`;
            return (
              <div key={m.mood} className={on ? "mood on" : "mood"} style={{ ["--tone" as string]: m.tone }} data-mood={m.mood}>
                <button className="mood-pick" onClick={() => setMood(m.mood)} aria-pressed={on}>
                  <span className="mood-name">{t(m.name)}</span>
                  <span className="mood-note">{t(m.note)}</span>
                </button>
                <button
                  className={isPlaying ? "mood-play playing" : "mood-play"}
                  onClick={() => {
                    setMood(m.mood);
                    listen(m.mood);
                  }}
                  title={isPlaying ? t("musicStop") : t("musicListen")}
                  aria-label={isPlaying ? t("musicStop") : t("musicListen")}
                  data-testid="mood-play"
                >
                  {isPlaying ? "■" : "▶"}
                </button>
                {on && (
                  <button className="ghost mood-again" onClick={() => another(m.mood)} data-testid="mood-again">
                    {t("musicAnother")}
                    {seed(m.mood) > 1 && <span className="mood-take"> · {t("musicTake", { n: seed(m.mood) })}</span>}
                  </button>
                )}
              </div>
            );
          })}
        </div>
        <button className="primary" onClick={add} disabled={busy} data-testid="music-add">
          {busy ? t("musicWriting") : added ? t("musicReplace") : t("musicAdd")}
        </button>
        <p className="panel-note">{t("musicFits")}</p>
        <MusicFromWords onSnap={p.onSnap} onError={p.onError} />
        <MoreOptions id="music" hint="musicMoreHint">
          <div className="field-label">{t("beatCut")}</div>
          <p className="panel-note">{t("beatCutNote")}</p>
          <button onClick={cutToBeats} disabled={busy} data-testid="beat-cut">
            {t("beatCut")}
          </button>
          {beatNote && (
            <p className="panel-note" data-testid="beat-note">
              {beatNote}
            </p>
          )}
          <div className="field-label">{t("sfx")}</div>
          <p className="panel-note">{t("sfxIntro")}</p>
          <div className="sfx-grid">
            {EFFECTS.map((x) => (
              <div key={x.effect} className="sfx" data-sfx={x.effect}>
                <button className="ghost sfx-hear" onClick={() => hear(x.effect)} title={t("musicListen")} aria-label={t("musicListen")}>
                  ▶
                </button>
                <button className="sfx-add" onClick={() => addEffects(x.effect)} disabled={busy} title={t("sfxAtPlayhead")} data-testid="sfx-add">
                  {t(x.name)} <span className="muted">+</span>
                </button>
              </div>
            ))}
          </div>
          <button onClick={() => addEffects()} disabled={busy} data-testid="sfx-auto">
            {t("sfxAuto")}
          </button>
          {sfxNote && (
            <p className="panel-note" data-testid="sfx-note">
              {sfxNote}
            </p>
          )}
        </MoreOptions>
      </div>
    </aside>
  );
}

const WORD_MOODS: Record<MusicMood, Key> = { calm: "moodCalm", upbeat: "moodUpbeat", warm: "moodWarm", epic: "moodEpic", lofi: "moodLofi" };

/** "Music from words": shown once that part is downloaded. Music in the
 * mood picked, made on this computer for the video's length, with no
 * singing, put on the Music track and marked as AI-made. */
function MusicFromWords(p: { onSnap: (s: Snapshot) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [state, setState] = useState<MakeState | null>(null);
  const [words, setWords] = useState("");
  const [mood, setMood] = useState<MusicMood>("calm");
  const [progress, setProgress] = useState<number | null>(null);
  useEffect(() => {
    makeApi.state().then(setState, () => setState(null));
    const un = onEvent<{ kind: string; stage: string; progress: number }>("make-progress", (e) => {
      if (e.payload.kind === "music" && e.payload.stage === "make") setProgress(e.payload.progress);
    });
    return () => {
      un.then((f) => f());
    };
  }, []);
  if (!partReady(state, "music")) return null;

  async function make() {
    setProgress(0);
    try {
      p.onSnap(await makeApi.music(words.trim(), mood, null));
    } catch (e) {
      if (String(e) !== "make:cancelled") p.onError(e);
    } finally {
      setProgress(null);
    }
  }

  return (
    <div className="ad-q" data-testid="music-words">
      <div className="field-label strong">{t("musicWords")}</div>
      <input className="text-input" dir="auto" value={words} onChange={(e) => setWords(e.target.value)} placeholder={t("musicWordsHint")} aria-label={t("musicWords")} data-testid="music-words-input" />
      <div className="chips" role="radiogroup" aria-label={t("musicWords")}>
        {MUSIC_MOODS.map((m) => (
          <button key={m} role="radio" aria-checked={mood === m} className={`chip${mood === m ? " on" : ""}`} onClick={() => setMood(m)} data-testid={`music-words-${m}`}>
            {t(WORD_MOODS[m])}
          </button>
        ))}
      </div>
      {progress === null ? (
        <button className="soft" onClick={make} disabled={!words.trim()} data-testid="music-words-add">
          {t("musicWordsAdd")}
        </button>
      ) : (
        <>
          <p className="panel-note" data-testid="music-words-making">{t("musicWordsMaking", { n: String(Math.round(progress * 100)) })}</p>
          <button className="soft" onClick={() => makeApi.cancel().catch(() => {})} data-testid="music-words-stop">
            {t("makeStop")}
          </button>
        </>
      )}
      <p className="panel-note">{t("musicWordsNote")}</p>
    </div>
  );
}
