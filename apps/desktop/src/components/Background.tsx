import { useEffect, useRef, useState } from "react";
import { MoreOptions } from "./MoreOptions";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { useT } from "../i18n";
import type { Backdrop, Clip, Command, GreenScreen } from "../types";
import { PersonIcon } from "./Icons";
import { useDismiss } from "../hooks";

/** Colours that suit a person in front of them: calm, not skin-like. */
const COLOURS = ["#1fa2ff", "#12b886", "#7c5cff", "#f1f3f5", "#212529"];

/** The usual screen colours (chroma key green and blue). */
const SCREENS = [
  { name: "gsGreen", color: "#00b140" },
  { name: "gsBlue", color: "#0047bb" },
] as const;

const same = (a: Backdrop | null | undefined, b: Backdrop | null) => JSON.stringify(a ?? null) === JSON.stringify(b);

/** "Background": keep the person, change what is behind them. Works on the
 * selected clips, or the whole video when none is selected. Finding the
 * person runs in the background after a choice; the preview updates when done. */
export function BackgroundButton(p: {
  clips: Clip[];
  scope: "selected" | "all";
  disabled: boolean;
  onRun: (c: Command) => Promise<void> | void;
  onFound: () => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const [isOpen, setOpen] = useState(false);
  const [work, setWork] = useState<{ stage: "download" | "find"; progress: number } | null>(null);
  const [model, setModel] = useState<{ ready: boolean; bytes: number } | null>(null);
  const [done, setDone] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const { onFound, onError } = p;

  useEffect(() => {
    const unP = listen<{ stage: "download" | "find"; progress: number }>("matte-progress", (e) => setWork(e.payload));
    const unD = listen<{ error: string | null; cancelled: boolean }>("matte-done", (e) => {
      setWork(null);
      if (e.payload.error) onError(e.payload.error);
      else if (!e.payload.cancelled) {
        setDone(true);
        setModel((m) => (m ? { ...m, ready: true } : m));
        onFound();
      }
    });
    // A video opened with backdrops still to make carries on by itself.
    api
      .matteState()
      .then((s) => {
        setModel(s);
        if (s.pending) {
          setWork({ stage: s.ready ? "find" : "download", progress: 0 });
          api.prepareBackground().catch(onError);
        }
      })
      .catch(() => {});
    return () => {
      unP.then((f) => f());
      unD.then((f) => f());
    };
  }, [onFound, onError]);

  useDismiss(isOpen, box, () => setOpen(false));

  const current = p.clips[0]?.backdrop ?? null;
  async function choose(backdrop: Backdrop | null) {
    if (p.clips.length === 0) return;
    setDone(false);
    await p.onRun({ command: "setBackdrop", clips: p.clips.map((c) => c.id), backdrop });
    // A green screen shows where the person is by itself: nothing to find.
    if (backdrop && !p.clips.every((c) => c.greenScreen)) {
      setWork({ stage: model?.ready ? "find" : "download", progress: 0 });
      try {
        await api.prepareBackground();
      } catch (e) {
        setWork(null);
        onError(e);
      }
    }
  }

  const screen = p.clips[0]?.greenScreen ?? null;
  function key(k: GreenScreen | null) {
    if (p.clips.length > 0) p.onRun({ command: "setGreenScreen", clips: p.clips.map((c) => c.id), key: k });
  }

  async function picture() {
    const hook = (window as { __qassaPickFile?: () => string }).__qassaPickFile;
    const picked = hook ? hook() : await open({ multiple: false, filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg", "webp"] }] });
    if (typeof picked === "string") choose({ kind: "image", path: picked });
  }

  const pct = work ? Math.round(work.progress * 100) : 0;
  const scope = p.scope === "all" ? t("bgForAll") : p.clips.length === 1 ? t("bgForOne") : t("bgFor", { n: p.clips.length });
  return (
    <div className="volume" ref={box}>
      <button
        className={isOpen || work || current ? "soft icon-text wide-label active" : "soft icon-text wide-label"}
        onClick={() => setOpen((o) => !o)}
        disabled={p.disabled}
        title={t("backgroundHint")}
        aria-expanded={isOpen}
        data-testid="background"
      >
        <PersonIcon />
        <span>{work ? `${pct}%` : t("background")}</span>
      </button>
      {isOpen && (
        <div className="volume-pop bg-pop" role="dialog" aria-label={t("background")} data-testid="background-pop">
          <div className="field-label">{scope}</div>
          <div className="chips">
            <button className={current === null ? "chip on" : "chip"} onClick={() => choose(null)} data-backdrop="none">
              {t("bgOriginal")}
            </button>
            <button className={same(current, { kind: "blur" }) ? "chip on" : "chip"} onClick={() => choose({ kind: "blur" })} data-backdrop="blur">
              {t("bgBlur")}
            </button>
            <button className={current?.kind === "image" ? "chip on" : "chip"} onClick={picture} data-backdrop="image">
              {t("bgPicture")}
            </button>
          </div>
          <div className="field-label">{t("bgColours")}</div>
          <div className="swatches" dir="ltr">
            {COLOURS.map((c) => (
              <button
                key={c}
                className={same(current, { kind: "color", color: c }) ? "swatch on" : "swatch"}
                style={{ background: c }}
                onClick={() => choose({ kind: "color", color: c })}
                aria-label={c}
                data-backdrop-color={c}
              />
            ))}
          </div>
          <MoreOptions id="background" label="gs" hint="gsMoreHint">
            <div className="chips">
              <button className={screen === null ? "chip on" : "chip"} onClick={() => key(null)} data-screen="none">
                {t("gsOff")}
              </button>
              {SCREENS.map((s) => (
                <button
                  key={s.color}
                  className={screen?.color === s.color ? "chip on" : "chip"}
                  onClick={() => key({ color: s.color, strength: screen?.strength ?? 0.5 })}
                  data-screen={s.color}
                >
                  {t(s.name)}
                </button>
              ))}
            </div>
            {screen && (
              <label className="look-slider">
                <span>{t("gsStrength")}</span>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.05}
                  defaultValue={screen.strength}
                  key={screen.color}
                  onPointerUp={(e) => key({ ...screen, strength: Number((e.target as HTMLInputElement).value) })}
                  onKeyUp={(e) => key({ ...screen, strength: Number((e.target as HTMLInputElement).value) })}
                  data-testid="gs-strength"
                />
              </label>
            )}
            <p className="panel-note">{t(screen ? "gsNoteOn" : "gsNote")}</p>
          </MoreOptions>
          {work ? (
            <div className="bg-work" role="status" data-testid="background-work">
              <span>{t(work.stage === "download" ? "bgDownloading" : "bgFinding", { pct })}</span>
              <div className="progress">
                <div className="progress-bar" style={{ width: `${pct}%` }} />
              </div>
              <button className="ghost" onClick={() => api.cancelBackground()}>
                {t("bgStop")}
              </button>
            </div>
          ) : done ? (
            <p className="panel-note" data-testid="background-ready">
              {t("bgReady")}
            </p>
          ) : (
            model && !model.ready && <p className="panel-note">{t("bgFirstUse", { mb: Math.round(model.bytes / 1e6) })}</p>
          )}
        </div>
      )}
    </div>
  );
}
