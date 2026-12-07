import { useEffect, useRef, useState } from "react";
import { MoreOptions } from "./MoreOptions";
import { useT } from "../i18n";
import type { AudioSetup, Clip, Ears, Sound, Time, VoicePreset } from "../types";
import { SoundMix } from "./SoundMix";

const VOICES: { id: VoicePreset; label: "voiceStudio" | "voiceNatural" | "voicePodcast"; hint: "voiceStudioHint" | "voiceNaturalHint" | "voicePodcastHint" }[] = [
  { id: "studio", label: "voiceStudio", hint: "voiceStudioHint" },
  { id: "natural", label: "voiceNatural", hint: "voiceNaturalHint" },
  { id: "podcast", label: "voicePodcast", hint: "voicePodcastHint" },
];
const EARS: { id: Ears; label: "earsBoth" | "earsLeft" | "earsRight"; hint: "earsBothHint" | "earsLeftHint" | "earsRightHint" }[] = [
  { id: "both", label: "earsBoth", hint: "earsBothHint" },
  { id: "left", label: "earsLeft", hint: "earsLeftHint" },
  { id: "right", label: "earsRight", hint: "earsRightHint" },
];
import { VolumeIcon } from "./Icons";
import { useDismiss } from "../hooks";

/** Highest volume offered: twice as loud as recorded. */
export const MAX_VOLUME = 2;

/** A "Volume" button that opens a slider for the selected clips. The change
 * is saved as one undo step when the slider is let go. */
export function VolumeControl(props: {
  clips: Clip[];
  onSet: (volume: number) => void;
  /** Voice clean-up of the selected clips, and whether copies are still being made. */
  onClean: (clean: boolean, voice?: VoicePreset) => void;
  cleaning: boolean;
  /** Ducking of the selected clips' tracks, or null when none is a music track. */
  duck: boolean | null;
  onDuck: (duck: boolean) => void;
  /** The sound of the first selected clip's file, or null when it has none. */
  audio: AudioSetup | null;
  onAudio: (pick: { track?: number; ears?: Ears }) => void;
  /** Fades, balance, bass and treble, volume over time. */
  playhead?: Time;
  onSound?: (sound: Sound | null) => void;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const current = props.clips[0]?.volume ?? 1;
  const [draft, setDraft] = useState(current);
  const box = useRef<HTMLDivElement>(null);
  const ids = props.clips.map((c) => c.id).join();
  // Keyboard changes are saved once, when the slider is left, not per key.
  const pending = useRef<number | null>(null);

  useEffect(() => setDraft(current), [current, ids]);
  useEffect(() => {
    if (props.clips.length === 0) setOpen(false);
  }, [props.clips.length]);
  useDismiss(open, box, () => close());

  const commit = (v: number) => {
    pending.current = null;
    if (Math.abs(v - current) > 0.001 || props.clips.some((c) => c.volume !== props.clips[0].volume)) props.onSet(v);
  };
  const flush = () => pending.current !== null && commit(pending.current);
  function close() {
    flush();
    setOpen(false);
  }
  const muted = draft === 0;
  return (
    <div className="volume" ref={box}>
      <button
        className="soft icon-text"
        onClick={() => (open ? close() : setOpen(true))}
        disabled={props.clips.length === 0}
        title={t("volumeHint")}
        aria-expanded={open}
        data-testid="volume"
      >
        <VolumeIcon muted={props.clips.length > 0 && current === 0} />
        <span>{t("volume")}</span>
      </button>
      {open && (
        <div className="volume-pop sound-pop" role="dialog" aria-label={t("volume")}>
          <button
            className="ghost icon-only"
            title={muted ? t("soundOn") : t("mute")}
            onClick={() => {
              const v = muted ? 1 : 0;
              setDraft(v);
              commit(v);
            }}
            data-testid="mute"
          >
            <VolumeIcon muted={muted} />
          </button>
          <input
            type="range"
            dir="ltr"
            min={0}
            max={MAX_VOLUME * 100}
            step={5}
            value={Math.round(draft * 100)}
            aria-label={t("volume")}
            onChange={(e) => {
              const v = Number(e.target.value) / 100;
              setDraft(v);
              pending.current = v;
            }}
            onPointerUp={(e) => commit(Number(e.currentTarget.value) / 100)}
            onBlur={flush}
            data-testid="volume-slider"
          />
          <span className="volume-value" dir="ltr">
            {Math.round(draft * 100)}%
          </span>
          <div className="volume-extras">
            <label className="switch" title={t("cleanVoiceHint")}>
              <input
                type="checkbox"
                checked={props.clips.length > 0 && props.clips.every((c) => c.cleanVoice)}
                onChange={(e) => props.onClean(e.target.checked)}
                data-testid="clean-voice"
              />
              <span>{props.cleaning ? t("cleaningVoice") : t("cleanVoice")}</span>
            </label>
            {props.clips.length > 0 && props.clips.every((c) => c.cleanVoice) && (
              <div className="chips voice-presets" role="radiogroup" aria-label={t("cleanVoice")}>
                {VOICES.map((v) => {
                  const on = props.clips.every((c) => (c.voice ?? "studio") === v.id);
                  return (
                    <button key={v.id} className={on ? "chip on" : "chip"} role="radio" aria-checked={on} title={t(v.hint)} onClick={() => !on && props.onClean(true, v.id)} data-voice={v.id}>
                      {t(v.label)}
                    </button>
                  );
                })}
              </div>
            )}
            {props.audio && (
              <MoreOptions id="volume" hint="volumeMoreHint">
              {props.audio && (props.audio.tracks ?? 1) > 1 && (
                <div className="volume-pick">
                  <span className="volume-label">{t("soundTrack")}</span>
                  <div className="chips" role="radiogroup" aria-label={t("soundTrack")}>
                    {Array.from({ length: props.audio.tracks ?? 1 }, (_, i) => {
                      const on = (props.audio?.track ?? 0) === i;
                      return (
                        <button key={i} className={on ? "chip on" : "chip"} role="radio" aria-checked={on} onClick={() => !on && props.onAudio({ track: i })} data-track={i}>
                          {t("trackN", { n: i + 1 })}
                        </button>
                      );
                    })}
                  </div>
                  <p className="hint">{t("soundTrackHint")}</p>
                </div>
              )}
              {props.audio && (
                <div className="volume-pick">
                  <span className="volume-label">{t("ears")}</span>
                  <div className="chips" role="radiogroup" aria-label={t("ears")}>
                    {EARS.map((e) => {
                      const on = (props.audio?.ears ?? "both") === e.id;
                      return (
                        <button key={e.id} className={on ? "chip on" : "chip"} role="radio" aria-checked={on} title={t(e.hint)} onClick={() => !on && props.onAudio({ ears: e.id })} data-ears={e.id}>
                          {t(e.label)}
                        </button>
                      );
                    })}
                  </div>
                  {(props.audio.ears ?? "both") !== "both" && (
                    <p className="hint" data-testid="ears-note">
                      {t(props.audio.ears === "left" ? "earsLeftNote" : "earsRightNote")}
                    </p>
                  )}
                </div>
              )}
              </MoreOptions>
            )}
            {props.onSound && <SoundMix clips={props.clips} playhead={props.playhead ?? 0} onSet={props.onSound} />}
            {props.duck !== null && (
              <label className="switch" title={t("duckMusicHint")}>
                <input type="checkbox" checked={props.duck} onChange={(e) => props.onDuck(e.target.checked)} data-testid="duck-music" />
                <span>{t("duckMusic")}</span>
              </label>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
