import { useEffect, useRef, useState } from "react";
import { useDismiss } from "../hooks";
import { useT, type Key } from "../i18n";
import { api } from "../api";
import type { Snapshot, Time } from "../types";
import { formatClock } from "../types";
import { offered } from "../platform";

/** The "More" menu: tools used now and then, each with its key shown so the
 * shortcut is learned by using the menu. */
export function MoreMenu(p: { disabled: boolean; onPick: (what: MoreItem) => void }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useDismiss(open, box, () => setOpen(false));
  return (
    <div className="volume" ref={box}>
      <button className="soft icon-only more-button" onClick={() => setOpen((o) => !o)} aria-expanded={open} title={t("more")} aria-label={t("more")} data-testid="more">
        ⋯
      </button>
      {open && (
        <div className="volume-pop more-pop" role="menu" data-testid="more-pop">
          {MORE_TOOLS.filter((m) => MENU.includes(m.what) && offered(m.what)).map((m) => (
            <button
              key={m.what}
              role="menuitem"
              className="more-item"
              disabled={p.disabled && m.what !== "shortcuts"}
              onClick={() => {
                setOpen(false);
                p.onPick(m.what);
              }}
              data-more={m.what}
            >
              <span>{t(m.name)}</span>
              {m.key && <kbd>{m.key}</kbd>}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

// v1.7: "checkClips" runs the clip check on demand.
// v1.9: "changeVoice" turns the selected clip's speech into another consented voice.
// v1.10: "lipSync" moves the lips of the selected talking clip to new words.
export type MoreItem = "freeze" | "marker" | "voice" | "speak" | "changeVoice" | "lipSync" | "postKit" | "cover" | "fullscreen" | "shortcuts" | "checkClips";
/** Every one of these tools, its name and key; the jobs bar shows most of them
 * (docs/UX.md, "Where things live"), and the ⋯ menu keeps only the view tools. */
export const MORE_TOOLS: { what: MoreItem; name: Key; key: string }[] = [
  { what: "voice", name: "voiceOver", key: "R" },
  { what: "speak", name: "speakTitle", key: "T" },
  { what: "changeVoice", name: "changeVoiceTitle", key: "" },
  { what: "lipSync", name: "lipSyncTitle", key: "" },
  { what: "postKit", name: "postKit", key: "P" },
  { what: "cover", name: "coverTitle", key: "K" },
  { what: "freeze", name: "freezeFrame", key: "Shift F" },
  { what: "marker", name: "addMarker", key: "M" },
  { what: "checkClips", name: "clipCheckMenu", key: "" },
  { what: "fullscreen", name: "fullScreen", key: "F" },
  { what: "shortcuts", name: "shortcuts", key: "?" },
];
const MENU: MoreItem[] = ["fullscreen", "shortcuts"];


/** Every key, in plain words. */
export const SHORTCUTS: { keys: string; name: Key }[] = [
  { keys: "Space", name: "keyPlay" },
  { keys: "S", name: "keyCut" },
  { keys: "Delete", name: "keyDelete" },
  { keys: "Shift Delete", name: "keyLift" },
  { keys: "Ctrl Z", name: "keyUndo" },
  { keys: "Ctrl Shift Z", name: "keyRedo" },
  { keys: "← →", name: "keyFrame" },
  { keys: "Shift ← →", name: "keySecond" },
  { keys: "Home End", name: "keyEnds" },
  { keys: "M", name: "addMarker" },
  { keys: "[ ]", name: "keyMarkers" },
  { keys: "Shift F", name: "freezeFrame" },
  { keys: "R", name: "voiceOver" },
  { keys: "T", name: "speakTitle" },
  { keys: "P", name: "postKit" },
  { keys: "K", name: "coverTitle" },
  { keys: "F", name: "fullScreen" },
  { keys: "+ −", name: "keyZoom" },
  { keys: "Alt ← →", name: "keySlip" },
  { keys: "Alt Shift ← →", name: "keyRoll" },
  { keys: "?", name: "shortcuts" },
];

export function Shortcuts(p: { onClose: () => void }) {
  const t = useT();
  useEffect(() => {
    const esc = (e: KeyboardEvent) => (e.key === "Escape" || e.key === "?") && p.onClose();
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [p]);
  return (
    <div className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && p.onClose()}>
      <div className="modal shortcuts" role="dialog" aria-label={t("shortcuts")} data-testid="shortcuts">
        <h2>{t("shortcuts")}</h2>
        <dl>
          {SHORTCUTS.map((s) => (
            <div key={s.keys} className="shortcut">
              <dt dir="ltr">
                {s.keys.split(" ").map((k, i) => (
                  <kbd key={i}>{k}</kbd>
                ))}
              </dt>
              <dd>{t(s.name)}</dd>
            </div>
          ))}
        </dl>
        <div className="modal-row">
          <button className="primary" onClick={p.onClose}>
            {t("close")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Recording a voice-over at the playhead: 3-2-1, talk while the video plays,
 * stop. The recording lands on its own track where it started. */
export function VoiceOver(p: {
  at: Time;
  onPlay: (on: boolean) => void;
  onDone: (s: Snapshot) => void;
  onError: (e: unknown) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [stage, setStage] = useState<"ready" | "count" | "rec" | "saving">("ready");
  const [count, setCount] = useState(3);
  const [level, setLevel] = useState(0);
  const [seconds, setSeconds] = useState(0);
  const [playAlong, setPlayAlong] = useState(true);
  const live = useRef(true);
  useEffect(
    () => () => {
      live.current = false;
      api.voiceCancel().catch(() => {});
    },
    [],
  );
  useEffect(() => {
    if (stage !== "count") return;
    if (count === 0) {
      api
        .voiceStart()
        .then(() => {
          if (!live.current) return;
          setStage("rec");
          if (playAlong) p.onPlay(true);
        })
        .catch((e) => {
          p.onError(e);
          setStage("ready");
        });
      return;
    }
    const id = setTimeout(() => setCount((c) => c - 1), 800);
    return () => clearTimeout(id);
  }, [stage, count]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (stage !== "rec") return;
    const id = setInterval(async () => {
      const l = await api.voiceLevel();
      if (!live.current) return;
      if (l.error) {
        clearInterval(id);
        p.onPlay(false);
        p.onError(l.error);
        api.voiceCancel().catch(() => {});
        setStage("ready");
        return;
      }
      setLevel((old) => Math.max(l.peak, old * 0.6));
      setSeconds(l.seconds);
    }, 100);
    return () => clearInterval(id);
  }, [stage]); // eslint-disable-line react-hooks/exhaustive-deps
  async function stop() {
    p.onPlay(false);
    setStage("saving");
    try {
      p.onDone(await api.voiceStop(p.at));
      p.onClose();
    } catch (e) {
      p.onError(e);
      setStage("ready");
    }
  }
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") p.onClose();
      else if ((e.key === " " || e.key.toLowerCase() === "r") && stage === "rec") {
        e.preventDefault();
        e.stopPropagation();
        stop();
      }
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  });
  return (
    <div className="modal-backdrop">
      <div className="modal voice-modal" role="dialog" aria-label={t("voiceOver")} data-testid="voice-modal">
        <h2>{t("voiceOver")}</h2>
        <p className="panel-note">{t("voiceIntro", { at: formatClock(p.at) })}</p>
        <div className="voice-stage">
          {stage === "count" ? (
            <div className="voice-count" aria-live="assertive">{count || "●"}</div>
          ) : (
            <button
              className={stage === "rec" ? "voice-button rec" : "voice-button"}
              onClick={() => (stage === "ready" ? (setCount(3), setStage("count")) : stage === "rec" ? stop() : undefined)}
              disabled={stage === "saving"}
              aria-label={stage === "rec" ? t("voiceStop") : t("voiceStart")}
              data-testid="voice-button"
            >
              {stage === "rec" ? "■" : "●"}
            </button>
          )}
          <div className="voice-meter" aria-hidden>
            <div style={{ width: `${Math.min(100, Math.sqrt(level) * 100)}%` }} />
          </div>
          <span className="voice-time" dir="ltr">
            {stage === "rec" || stage === "saving" ? formatClock(Math.round(seconds * 705_600_000)) : t(stage === "ready" ? "voiceReady" : "voiceGetReady")}
          </span>
        </div>
        <label className="check-row">
          <input type="checkbox" checked={playAlong} onChange={(e) => setPlayAlong(e.target.checked)} disabled={stage !== "ready"} />
          {t("voicePlayAlong")}
        </label>
        <p className="panel-note">{t(playAlong ? "voiceHeadphones" : "voiceNoPlay")}</p>
        <div className="modal-row">
          <button className="ghost" onClick={p.onClose} disabled={stage === "saving"}>
            {t("cancel")}
          </button>
        </div>
      </div>
    </div>
  );
}

