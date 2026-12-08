import { BlendOptions } from "./Blend";
import { useEffect, useRef, useState } from "react";
import { pickFile } from "../pick";
import { useT, type Key } from "../i18n";
import type { Asset, Clip, Command, Corner, Id, Snapshot, Time, Track } from "../types";
import { api } from "../api";
import { LayoutIcon } from "./Icons";
import { useDismiss } from "../hooks";

const CORNERS: { corner: Corner; label: Key; mark: string }[] = [
  { corner: "topLeft", label: "cornerTopLeft", mark: "◤" },
  { corner: "topRight", label: "cornerTopRight", mark: "◥" },
  { corner: "bottomLeft", label: "cornerBottomLeft", mark: "◣" },
  { corner: "bottomRight", label: "cornerBottomRight", mark: "◢" },
];
const SIZES: { size: number; label: Key }[] = [
  { size: 0.25, label: "sizeSmall" },
  { size: 0.35, label: "sizeMedium" },
  { size: 0.5, label: "sizeLarge" },
];

/** Which corner a box is in, if it is a small box. */
export function cornerOf(c: Clip | undefined): Corner | null {
  const l = c?.layout;
  if (!l || (l.w > 0.75 && l.h > 0.75) || l.w === 0.5 || l.h === 0.5) return null;
  const left = l.x + l.w / 2 < 0.5;
  const top = l.y + l.h / 2 < 0.5;
  return top ? (left ? "topLeft" : "topRight") : left ? "bottomLeft" : "bottomRight";
}

/** The clip shown under `clip` when it starts, on a lower picture track. */
export function clipBelow(tracks: Track[], clip: Clip): Clip | null {
  const at = tracks.findIndex((tr) => tr.clips.some((c) => c.id === clip.id));
  for (const tr of tracks.slice(at + 1)) {
    if (tr.kind !== "video") continue;
    const under = tr.clips.find((c) => c.start <= clip.start && clip.start < c.start + c.duration);
    if (under) return under;
  }
  return null;
}

/** Picture tracks that hold a recording with sound: the cameras of a
 * podcast, as the engine picks them (at most four). */
export function cameraTracks(tracks: Track[], assets: Record<Id, Asset>): Track[] {
  return tracks
    .filter((tr) => tr.kind === "video" && !tr.locked && !tr.hidden)
    .filter((tr) => tr.clips.some((c) => assets[c.asset]?.kind === "video" && assets[c.asset]?.hasAudio))
    .slice(-4);
}

/** "Layout": put a video on top (picture in picture), move it to a corner,
 * size it, share the frame (split screen) or fill the frame again. */
export function LayoutControl(p: {
  clips: Clip[];
  tracks: Track[];
  assets: Record<Id, Asset>;
  playhead: Time;
  onRun: (c: Command) => Promise<void> | void;
  onSnap: (s: Snapshot) => void;
  addOnTop: (path: string, at: Time) => Promise<Snapshot>;
  /** After cutting between cameras. */
  onCut: (s: Snapshot) => void;
  onError: (e: unknown) => void;
}) {
  const t = useT();
  const [isOpen, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useDismiss(isOpen, box, () => setOpen(false));
  const first = p.clips[0];
  const corner = cornerOf(first);
  const placed = p.clips.some((c) => c.layout);
  const [size, setSize] = useState(0.35);
  useEffect(() => {
    if (first?.layout && corner) {
      // The size chip that is closest to the box as it is.
      const s = Math.sqrt(first.layout.w * first.layout.h);
      setSize(SIZES.reduce((a, b) => (Math.abs(b.size - s * 1.2) < Math.abs(a.size - s * 1.2) ? b : a)).size);
    }
  }, [first, corner]);
  const two: Clip[] = p.clips.length === 2 ? p.clips : first && p.clips.length === 1 ? [first, clipBelow(p.tracks, first)].filter((c): c is Clip => c !== null) : [];
  const pair = canSplit(p.tracks, two) ? two : [];

  async function addFile() {
    const hook = (window as { __qassaPickFile?: () => string }).__qassaPickFile;
    const picked = hook
      ? hook()
      : await pickFile({ filters: [{ name: t("onTopFiles"), extensions: ["mp4", "mov", "mkv", "webm", "m4v", "avi", "png", "jpg", "jpeg", "webp"] }] });
    if (typeof picked !== "string") return;
    try {
      p.onSnap(await p.addOnTop(picked, p.playhead));
    } catch (e) {
      p.onError(e);
    }
  }
  const ids = p.clips.map((c) => c.id);
  const cams = cameraTracks(p.tracks, p.assets);
  const pickedCam = p.clips.length === 1 ? cams.find((tr) => tr.clips.some((c) => c.id === first?.id)) : undefined;
  const [wide, setWide] = useState(false);
  const [cutting, setCutting] = useState(false);
  const [camNote, setCamNote] = useState<string | null>(null);
  async function switchCameras() {
    setCutting(true);
    setCamNote(null);
    try {
      const r = await api.switchCameras(wide && pickedCam ? pickedCam.id : null);
      p.onCut(r.snap);
      setCamNote(t(r.unsure ? "camerasUnsure" : r.shots === 1 ? "camerasOneShot" : "camerasDone", { n: r.cameras, shots: r.shots }));
    } catch (e) {
      p.onError(e);
    } finally {
      setCutting(false);
    }
  }
  return (
    <div className="volume" ref={box}>
      <button
        className={isOpen || placed ? "soft icon-text active" : "soft icon-text"}
        onClick={() => setOpen((o) => !o)}
        title={t("layoutHint")}
        aria-expanded={isOpen}
        data-testid="layout"
      >
        <LayoutIcon />
        <span>{t("layout")}</span>
      </button>
      {isOpen && (
        <div className="volume-pop layout-pop" role="dialog" aria-label={t("layout")} data-testid="layout-pop">
          <button className="primary" onClick={addFile} data-testid="add-on-top">
            {t("addOnTop")}
          </button>
          <p className="panel-note">{t("addOnTopNote")}</p>
          <span className="motion-label">{t("camerasTitle")}</span>
          <button className="chip" disabled={cams.length < 2 || cutting} onClick={switchCameras} data-testid="switch-cameras">
            {cutting ? t("camerasWorking") : t("camerasSwitch")}
          </button>
          {pickedCam && cams.length >= 3 && (
            <label className="switch">
              <input type="checkbox" checked={wide} onChange={(e) => setWide(e.target.checked)} data-testid="cameras-wide" />
              {t("camerasWide")}
            </label>
          )}
          <p className="panel-note" data-testid="cameras-note">
            {camNote ?? (cams.length < 2 ? t("camerasNeedTwo") : t("camerasNote", { n: cams.length }))}
          </p>
          {p.clips.length > 0 && (
            <>
              <span className="motion-label">{t("layoutCorner")}</span>
              <div className="chips">
                {CORNERS.map((c) => (
                  <button
                    key={c.corner}
                    className={corner === c.corner ? "chip on" : "chip"}
                    onClick={() => p.onRun({ command: "place", clips: ids, place: { kind: "corner", corner: c.corner, size } })}
                    title={t(c.label)}
                    aria-label={t(c.label)}
                    data-corner={c.corner}
                  >
                    {c.mark}
                  </button>
                ))}
              </div>
              <span className="motion-label">{t("layoutSize")}</span>
              <div className="chips">
                {SIZES.map((s) => (
                  <button
                    key={s.size}
                    className={corner && size === s.size ? "chip on" : "chip"}
                    onClick={() => {
                      setSize(s.size);
                      p.onRun({ command: "place", clips: ids, place: { kind: "corner", corner: corner ?? "bottomRight", size: s.size } });
                    }}
                    data-pip-size={s.size}
                  >
                    {t(s.label)}
                  </button>
                ))}
              </div>
              <div className="chips">
                <button
                  className="chip"
                  disabled={pair.length !== 2}
                  title={pair.length === 2 ? undefined : t("splitNeedsTwo")}
                  onClick={() => p.onRun({ command: "place", clips: pair.map((c) => c.id), place: { kind: "split" } })}
                  data-testid="split-screen"
                >
                  {t("splitScreen")}
                </button>
                <button className="chip" disabled={!placed} onClick={() => p.onRun({ command: "place", clips: ids, place: { kind: "full" } })} data-testid="full-frame">
                  {t("fullFrame")}
                </button>
              </div>
              {pair.length !== 2 && <p className="panel-note">{t("splitNeedsTwo")}</p>}
            </>
          )}
          {p.clips.length > 0 && (
            <BlendOptions
              clips={p.clips}
              onTop={p.clips.some((c) => {
                const vt = p.tracks.filter((tr) => tr.kind === "video");
                const i = vt.findIndex((tr) => tr.clips.some((x) => x.id === c.id));
                return i >= 0 && i < vt.length - 1;
              })}
              onRun={p.onRun}
            />
          )}
        </div>
      )}
    </div>
  );
}

/** Split screen needs two clips that play together, one on top of the other. */
export function canSplit(tracks: Track[], pair: Clip[]): boolean {
  if (pair.length !== 2) return false;
  const trackOf = (c: Clip) => tracks.findIndex((tr) => tr.clips.some((x) => x.id === c.id));
  const [a, b] = pair;
  return trackOf(a) !== trackOf(b) && a.start < b.start + b.duration && b.start < a.start + a.duration;
}
