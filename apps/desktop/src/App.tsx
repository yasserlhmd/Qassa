import { useCallback, useEffect, useRef, useState } from "react";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api, type ExportDone } from "./api";
import { Preview } from "./components/Preview";
import { Timeline, type ClipChange } from "./components/Timeline";
import type { Command, Id, Snapshot, Time } from "./types";
import { TICKS_PER_SECOND, clipEnd, fileName, formatTime, frameTicks, timelineEnd } from "./types";

const PROJECT_FILTER = [{ name: "Sard project", extensions: ["sard"] }];

const MEDIA_EXTENSIONS = [
  "mp4", "mov", "mkv", "webm", "avi", "m4v",
  "mp3", "wav", "m4a", "aac", "ogg", "opus", "flac",
  "png", "jpg", "jpeg", "webp", "gif",
];

export default function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [playhead, setPlayhead] = useState<Time>(0);
  const [playing, setPlaying] = useState(false);
  const [selected, setSelected] = useState<Id[]>([]);
  const [pxPerSecond, setPxPerSecond] = useState(80);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [dropping, setDropping] = useState(false);
  /** Export progress from 0 to 1, or null when no export is running. */
  const [exportProgress, setExportProgress] = useState<number | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [recovery, setRecovery] = useState(false);

  // Refs let the keyboard handler and the playback loop see fresh values.
  const state = useRef({ snap, playhead, selected, playing });
  state.current = { snap, playhead, selected, playing };

  const fail = useCallback((e: unknown) => {
    setMessage(String(e));
    window.setTimeout(() => setMessage(null), 4000);
  }, []);

  const update = useCallback((s: Snapshot) => {
    setSnap(s);
    // Forget selected clips that no longer exist.
    const ids = new Set(s.timeline.tracks.flatMap((t) => t.clips.map((c) => c.id)));
    setSelected((sel) => sel.filter((id) => ids.has(id)));
  }, []);

  useEffect(() => {
    api.getProject().then(update).catch(fail);
    api.hasRecovery().then(setRecovery).catch(() => {});
  }, [update, fail]);

  // Work is saved shortly after every change, without asking.
  useEffect(() => {
    if (!snap?.dirty) return;
    const id = window.setTimeout(() => api.autosave().then(update).catch(fail), 1500);
    return () => window.clearTimeout(id);
  }, [snap?.revision, snap?.dirty, update, fail]);

  // Window title: project name, with a dot while changes are not yet on disk.
  const projectName = snap?.projectPath ? fileName(snap.projectPath).replace(/\.sard$/i, "") : "Untitled";
  useEffect(() => {
    getCurrentWindow()
      .setTitle(`${projectName}${snap?.dirty ? " •" : ""} - Sard`)
      .catch(() => {});
  }, [projectName, snap?.dirty]);

  /** Before replacing the project: true when it is fine to go ahead. */
  async function okToLeave(): Promise<boolean> {
    const s = state.current.snap;
    if (!s) return true;
    const hasWork = s.timeline.tracks.some((t) => t.clips.length > 0);
    if (s.projectPath || !hasWork) {
      if (s.dirty) update(await api.autosave());
      return true;
    }
    return ask("This video has not been saved yet. Continue without saving it?", {
      title: "Sard",
      kind: "warning",
      okLabel: "Don't save",
      cancelLabel: "Go back",
    });
  }

  async function newProject() {
    if (!(await okToLeave())) return;
    setPlaying(false);
    setPlayhead(0);
    update(await api.newProject());
  }

  async function openProject() {
    const picked = await open({ multiple: false, filters: PROJECT_FILTER });
    if (!picked || Array.isArray(picked) || !(await okToLeave())) return;
    try {
      setPlaying(false);
      setPlayhead(0);
      update(await api.openProject(picked));
      setRecovery(false);
    } catch (e) {
      fail(e);
    }
  }

  async function saveProject() {
    const s = state.current.snap;
    if (s?.projectPath) {
      update(await api.autosave());
      setNotice("Saved");
      return;
    }
    const path = await save({ defaultPath: "My video.sard", filters: PROJECT_FILTER });
    if (!path) return;
    try {
      update(await api.saveProject(path.toLowerCase().endsWith(".sard") ? path : `${path}.sard`));
      setRecovery(false);
      setNotice("Saved. From now on, changes are saved automatically.");
    } catch (e) {
      fail(e);
    }
  }

  async function restore() {
    try {
      update(await api.restoreRecovery());
    } catch (e) {
      fail(e);
    }
    setRecovery(false);
  }

  async function discard() {
    await api.discardRecovery();
    setRecovery(false);
  }

  const importPaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      setBusy(true);
      try {
        update(await api.importMedia(paths));
      } catch (e) {
        fail(e);
      } finally {
        setBusy(false);
      }
    },
    [update, fail],
  );

  async function chooseFiles() {
    const picked = await open({
      multiple: true,
      filters: [{ name: "Video, audio and images", extensions: MEDIA_EXTENSIONS }],
    });
    if (picked) importPaths(Array.isArray(picked) ? picked : [picked]);
  }

  // Dropping files anywhere on the window imports them.
  useEffect(() => {
    const un = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "enter" || e.payload.type === "over") setDropping(true);
      else if (e.payload.type === "leave") setDropping(false);
      else if (e.payload.type === "drop") {
        setDropping(false);
        importPaths(e.payload.paths);
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, [importPaths]);

  useEffect(() => {
    const unProgress = listen<number>("export-progress", (e) => setExportProgress(e.payload));
    const unDone = listen<ExportDone>("export-done", (e) => {
      setExportProgress(null);
      const d = e.payload;
      if (d.error) fail(`Export failed: ${d.error}`);
      else if (!d.cancelled) setNotice(`Saved ${d.path}`);
    });
    return () => {
      unProgress.then((f) => f());
      unDone.then((f) => f());
    };
  }, [fail]);

  async function exportVideo() {
    setPlaying(false);
    const path = await save({
      defaultPath: "My video.mp4",
      filters: [{ name: "MP4 video", extensions: ["mp4"] }],
    });
    if (!path) return;
    try {
      setExportProgress(0);
      await api.exportVideo(path.toLowerCase().endsWith(".mp4") ? path : `${path}.mp4`);
    } catch (e) {
      setExportProgress(null);
      fail(e);
    }
  }

  const run = useCallback(
    async (command: Command) => {
      try {
        update(await api.execute(command));
      } catch (e) {
        fail(e);
      }
    },
    [update, fail],
  );

  function onClipChange(c: ClipChange) {
    if (c.kind === "move") run({ command: "move", clip: c.clip, track: c.track, start: c.start });
    else run({ command: "trim", clip: c.clip, edge: c.edge, to: c.to });
  }

  const end = snap ? timelineEnd(snap.timeline) : 0;

  // Playback: advance the playhead with wall-clock time.
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    const t0 = performance.now();
    const p0 = state.current.playhead >= end ? 0 : state.current.playhead;
    api.play(p0).catch(fail);
    const tick = (now: number) => {
      const t = p0 + Math.round(((now - t0) / 1000) * TICKS_PER_SECOND);
      if (t >= end) {
        setPlayhead(end);
        setPlaying(false);
        return;
      }
      setPlayhead(t);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(raf);
      api.pause().catch(fail);
    };
  }, [playing, end, fail]);

  // Edits made while playing are heard right away.
  useEffect(() => {
    if (state.current.playing) api.syncAudio().catch(fail);
  }, [snap?.revision, fail]);

  const seek = useCallback((t: Time) => {
    setPlaying(false);
    setPlayhead(Math.max(0, t));
  }, []);

  const split = useCallback(async () => {
    const { snap, playhead, selected } = state.current;
    if (!snap) return;
    // Split the selected clips under the playhead, or else every clip there.
    const under = snap.timeline.tracks
      .filter((t) => !t.locked)
      .flatMap((t) => t.clips)
      .filter((c) => c.start < playhead && playhead < clipEnd(c));
    const targets = under.some((c) => selected.includes(c.id)) ? under.filter((c) => selected.includes(c.id)) : under;
    if (targets.length === 0) return fail("Move the playhead over a clip to split it.");
    for (const c of targets) {
      const newClip = await api.newId("clip");
      await run({ command: "split", clip: c.id, at: playhead, newClip });
    }
  }, [run, fail]);

  const remove = useCallback(
    (ripple: boolean) => {
      const { selected } = state.current;
      if (selected.length) run({ command: "delete", clips: selected, ripple });
    },
    [run],
  );

  const undo = useCallback(async () => update(await api.undo()), [update]);
  const redo = useCallback(async () => update(await api.redo()), [update]);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      const target = e.target as HTMLElement;
      if (target.closest("input, textarea, [contenteditable]")) return;
      const { snap, playhead } = state.current;
      const frame = snap ? frameTicks(snap.timeline.settings) : TICKS_PER_SECOND / 30;
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      if (mod && key === "z") e.shiftKey ? redo() : undo();
      else if (mod && key === "s") saveProject();
      else if (mod && key === "o") openProject();
      else if (mod && key === "n") newProject();
      else if (mod && key === "y") redo();
      else if (mod) return;
      else if (e.key === " ") setPlaying((p) => !p);
      else if (key === "s") split();
      else if (e.key === "Delete" || e.key === "Backspace") remove(!e.shiftKey);
      else if (e.key === "ArrowLeft") seek(playhead - (e.shiftKey ? TICKS_PER_SECOND : frame));
      else if (e.key === "ArrowRight") seek(playhead + (e.shiftKey ? TICKS_PER_SECOND : frame));
      else if (e.key === "Home") seek(0);
      else if (e.key === "End") seek(timelineEnd(snap!.timeline));
      else if (e.key === "+" || e.key === "=") setPxPerSecond((z) => Math.min(z * 1.5, 800));
      else if (e.key === "-") setPxPerSecond((z) => Math.max(z / 1.5, 5));
      else return;
      e.preventDefault();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [undo, redo, split, remove, seek]);

  if (!snap) return <div className="loading">Loading…</div>;
  const tl = snap.timeline;
  const empty = tl.tracks.every((t) => t.clips.length === 0);

  return (
    <div className={`app ${dropping ? "dropping" : ""}`}>
      <header className="toolbar">
        <div className="brand">Sard</div>
        <button onClick={newProject} title="New video (Ctrl+N)">New</button>
        <button onClick={openProject} title="Open a saved video project (Ctrl+O)">Open</button>
        <button onClick={saveProject} title="Save (Ctrl+S)">
          {snap.projectPath ? (snap.dirty ? "Saving…" : "Saved") : "Save"}
        </button>
        <span className="sep" />
        <button onClick={chooseFiles} disabled={busy}>
          {busy ? "Importing…" : "Import"}
        </button>
        <span className="sep" />
        <button onClick={undo} disabled={!snap.canUndo} title={snap.undoLabel ? `Undo ${snap.undoLabel} (Ctrl+Z)` : "Undo"}>
          Undo
        </button>
        <button onClick={redo} disabled={!snap.canRedo} title={snap.redoLabel ? `Redo ${snap.redoLabel} (Ctrl+Shift+Z)` : "Redo"}>
          Redo
        </button>
        <span className="sep" />
        <button onClick={split} disabled={empty} title="Split at playhead (S)">
          Split
        </button>
        <button onClick={() => remove(true)} disabled={selected.length === 0} title="Delete and close the gap (Delete)">
          Delete
        </button>
        <span className="grow" />
        <button className="primary" onClick={exportVideo} disabled={empty || exportProgress !== null}>
          Export video
        </button>
      </header>

      {recovery && (
        <div className="banner">
          <span>Your last video wasn't saved. Bring it back?</span>
          <button className="primary" onClick={restore}>Restore</button>
          <button onClick={discard}>No, start fresh</button>
        </div>
      )}
      {snap.missingMedia.length > 0 && (
        <div className="banner banner-warn" title={snap.missingMedia.join("\n")}>
          {snap.missingMedia.length === 1
            ? `Can't find ${fileName(snap.missingMedia[0])}. Was it moved or deleted?`
            : `Can't find ${snap.missingMedia.length} media files. Were they moved or deleted?`}
        </div>
      )}

      <main className="stage">
        {empty ? (
          <div className="empty" onClick={chooseFiles}>
            <div className="empty-title">Drop videos, music or photos here</div>
            <div className="empty-sub">or click to choose files</div>
          </div>
        ) : (
          <Preview time={playhead} revision={snap.revision} settings={tl.settings} empty={empty} />
        )}
      </main>

      <div className="transport">
        <button onClick={() => seek(0)} title="Go to start (Home)">⏮</button>
        <button className="play" onClick={() => setPlaying((p) => !p)} disabled={empty} title="Play / pause (Space)">
          {playing ? "⏸" : "▶"}
        </button>
        <span className="timecode">
          {formatTime(playhead, tl.settings)} / {formatTime(end, tl.settings)}
        </span>
        <span className="grow" />
        <label className="zoom">
          Zoom
          <input
            type="range"
            min={Math.log(5)}
            max={Math.log(800)}
            step={0.01}
            value={Math.log(pxPerSecond)}
            onChange={(e) => setPxPerSecond(Math.exp(Number(e.target.value)))}
          />
        </label>
      </div>

      <Timeline
        timeline={tl}
        playhead={playhead}
        selected={selected}
        pxPerSecond={pxPerSecond}
        onSeek={seek}
        onSelect={setSelected}
        onChange={onClipChange}
      />

      {exportProgress !== null && (
        <div className="modal-backdrop">
          <div className="modal">
            <div className="modal-title">Exporting your video…</div>
            <div className="progress">
              <div className="progress-bar" style={{ width: `${Math.round(exportProgress * 100)}%` }} />
            </div>
            <div className="modal-row">
              <span>{Math.round(exportProgress * 100)}%</span>
              <button onClick={() => api.cancelExport()}>Cancel</button>
            </div>
          </div>
        </div>
      )}
      {notice && (
        <div className="toast toast-ok" onClick={() => setNotice(null)}>
          {notice}
        </div>
      )}
      {message && <div className="toast">{message}</div>}
    </div>
  );
}
