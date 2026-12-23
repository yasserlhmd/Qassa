import { useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api, type Cleanup, type ExportDone, type ExportPlan, type Span } from "../api";
import { ExportButton } from "./ExportChoices";
import { nextStep, type Step, type StepKind } from "../nextStep";
import { shortSeconds } from "../textMath";
import { exportNote, isAndroid, isIos, isPhone, offered } from "../platform";
import { LangContext, undoText, useT, type Key } from "../i18n";
import { splitTargets } from "../timelineMath";
import type { Command, Id, Snapshot, Time } from "../types";
import { TICKS_PER_SECOND, fileName, formatClock, frameTicks, groupOf, timelineEnd } from "../types";
import { BackIcon, CaptionsIcon, CheckIcon, FolderIcon, PauseIcon, PlayIcon, PlusIcon, RedoIcon, ScissorsIcon, SparkIcon, TextIcon, TrashIcon, UndoIcon, TitleIcon, MusicIcon, ChatIcon, LibraryIcon, StyleIcon, PersonIcon } from "./Icons";
import { MenuIcon, ToolsIcon, CubeIcon, FlagIcon, FreezeIcon, ImageIcon, LipsIcon, LookIcon, MediaIcon, MicIcon, NoteIcon, PublishIcon, ShieldIcon, SpeakIcon, WaveIcon } from "./Icons";
import { AI_TOOLS, JOBS, jobOfPanel, saveJob, savedJob, type Job, type ProjectTool } from "../toolsMath";
import { StylePanel } from "./StylePanel";
import { StagePanel } from "./StagePanel";
import { ChatPanel, type Ask } from "./Chat";
import { moveChat, type View } from "../chatStore";
import type { SayTurn } from "../chatTurns";
import { pickMedia } from "../pick";
import type { AddItem } from "./Composer";
import { Preview } from "./Preview";
import { Timeline, type ClipChange } from "./Timeline";
import { clampZoom } from "../gestureMath";
import { Tips } from "./Tips";
import { PlayClock } from "../playClock";
import { VolumeControl } from "./Volume";
import { SpeedControl } from "./Speed";
import { EffectsControl } from "./Advanced";
import { MotionControl } from "./Motion";
import { CropControl } from "./Crop";
import { LayoutControl } from "./Layout";
import { MORE_TOOLS, MoreMenu, Shortcuts, VoiceOver, type MoreItem } from "./More";
import { Speak } from "./Speak";
import { ChangeVoice } from "./YourVoice";
import { LipSync, type LipSyncClip } from "./Presenter";
import { PostKit } from "./PostKit";
import { Cover } from "./Cover";
import { allJoinClips } from "../transitionMath";
import { CaptionsPanel } from "./Captions";
import { TitlesPanel } from "./TitlesPanel";
import { StickerOverlay } from "./Stickers";
import { MusicPanel } from "./Music";
import { LibraryPanel } from "./Library";
import { TextPanel, type CleanKind } from "./TextPanel";
import { ShortsPanel, type ShortsFound } from "./Shorts";
import { VerticalButton } from "./Vertical";
import { BackgroundButton } from "./Background";
import { LookButton } from "./Look";
import { ClickTest } from "./ClickTest";
// v1.7: clip check after import, ready-to-post check before export.
import { ClipCheckCard, type ClipCheckAsk } from "./ClipCheck";
import { ReadyCheckPanel, SafeAreaOverlay, useSafeArea } from "./ReadyCheck";
import { readyCheckOff } from "../checkMath";
import type { PostReport } from "../types";
// Try two hooks
import { currentHook } from "../hookMath";
// Post pack folder
import { PostPack } from "./PostPack";
import "../moreOptions.css";
// No filming: scenes added to this video
import { NoFilming } from "./NoFilming";
import { brollStretch } from "../sceneMath";

interface Props {
  snap: Snapshot;
  /** Where the playhead starts (a place found by searching). */
  startAt?: Time;
  /** A panel to open right away (Home's "talking character" answer opens the 3D panel). */
  startPanel?: "stage3d";
  /** A request Qassa takes up right away, and what was said before the video existed. */
  startAsk?: string;
  startSaid?: SayTurn[];
  /** Plays as soon as it opens. */
  startPlaying?: boolean;
  /** The chat beside the video, or every tool by hand. */
  view: View;
  onView: (v: View) => void;
  sideOpen: boolean;
  onSide: () => void;
  /** Leaves for the opening screen, with a first message for it. */
  onNewVideo: (request?: string) => void;
  /** Qassa is changing the video: it must not be left now. */
  onBusy: (busy: boolean) => void;
  onSnap: (s: Snapshot) => void;
  onClose: () => void;
  onError: (e: unknown) => void;
}

export function Editor({ snap, startAt, startPanel, startAsk, startSaid, startPlaying, view, onView, sideOpen, onSide, onSnap, onClose, onNewVideo, onBusy, onError }: Props) {
  const chatView = view === "chat";
  const t = useT();
  const { lang } = useContext(LangContext);
  const ios = isIos();
  const [playhead, setPlayhead] = useState<Time>(startAt ?? 0);
  const [playing, setPlaying] = useState(!!startPlaying);
  const [selected, setSelected] = useState<Id[]>([]);
  // A title waiting for a click on the thing it should follow.
  const [pinPick, setPinPick] = useState<Id | null>(null);
  const [sticker, setSticker] = useState<Id | null>(null);
  const [pxPerSecond, setPxPerSecond] = useState(80);
  const [busy, setBusy] = useState(false);
  const [dropping, setDropping] = useState(false);
  /** Export progress from 0 to 1, or null when no export is running. */
  const [exportProgress, setExportProgress] = useState<number | null>(null);
  const [panel, setPanel] = useState<"captions" | "text" | "shorts" | "titles" | "music" | "library" | "style" | "chat" | "ready" | "stage3d" | null>(startPanel ?? null);
  // v1.7: the ready-to-post check waits with the export it was opened for.
  const [pendingExport, setPendingExport] = useState<{ plan?: Omit<ExportPlan, "at"> } | null>(null);
  const [whereTo, setWhereTo] = useState("any");
  const [readyReport, setReadyReport] = useState<PostReport | null>(null);
  const [safeOn, setSafeOn] = useState(() => {
    try {
      return localStorage.getItem("qassa.safeArea") === "1";
    } catch {
      return false;
    }
  });
  const [clipAsk, setClipAsk] = useState<ClipCheckAsk | null>(null);
  const [shortsFound, setShortsFound] = useState<ShortsFound | null>(null);
  // Suggestions belong to the video they were found in.
  useEffect(() => setShortsFound(null), [snap.projectPath]);
  const captionsOpen = panel === "captions";
  const togglePanel = (which: "captions" | "text" | "shorts" | "titles" | "music" | "library" | "style" | "chat" | "stage3d") => setPanel((o) => (o === which ? null : which));
  const [exported, setExported] = useState<string | null>(null);
  const [exportedOnce, setExportedOnce] = useState(false);
  const [exportedFiles, setExportedFiles] = useState<string[]>([]);
  // Where a phone's gallery shows the export (Android's Movies › Qassa).
  const [exportedPlace, setExportedPlace] = useState<string | null>(null);
  // Post pack folder
  const [packing, setPacking] = useState<string[] | null>(null);
  const [clickTest, setClickTest] = useState(false);
  const [noFilming, setNoFilming] = useState(false);
  // The job being done (docs/UX.md, "Where things live"): the rail picks it,
  // the bar shows its tools. Opening a panel from anywhere shows its job.
  const [job, setJobState] = useState<Job>(savedJob);
  const setJob = (j: Job) => {
    setJobState(j);
    saveJob(j);
  };
  useEffect(() => {
    const j = jobOfPanel(panel);
    if (j) setJobState(j);
  }, [panel]);
  // "Do it for me": a request handed to Ask Qassa, shown as a plan first.
  const [ask, setAsk] = useState<Ask | null>(startAsk ? { text: startAsk, n: 1, run: true } : null);
  const [chatting, setChatting] = useState(false);
  // A beginner's first video: once the tips are done, one click offers a whole
  // first edit (as a plan), shown until it is used or turned down once.
  const [tipsDone, setTipsDone] = useState(() => stored("qassa.tips.done"));
  const [firstEditDone, setFirstEditDone] = useState(() => stored(FIRST_EDIT_KEY));
  const endFirstEdit = () => {
    setFirstEditDone(true);
    try {
      localStorage.setItem(FIRST_EDIT_KEY, "1");
    } catch {
      /* storage unavailable */
    }
  };
  const [voiceAt, setVoiceAt] = useState<Time | null>(null);
  const [speakAt, setSpeakAt] = useState<Time | null>(null);
  // "Change voice": the clip it works on (null: none with sound selected).
  const [changing, setChanging] = useState<{ clip: Id | null } | null>(null);
  // "Match lips to new voice": the clip it works on (null: no picture selected).
  const [lipSync, setLipSync] = useState<{ clip: LipSyncClip | null } | null>(null);
  const [postKitOpen, setPostKitOpen] = useState(false);
  const [coverOpen, setCoverOpen] = useState(false);
  const [slideOffer, setSlideOffer] = useState<Id[] | null>(null);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [dismissed, setDismissed] = useState<ReadonlySet<StepKind>>(new Set());
  useEffect(() => {
    setExportedOnce(false);
    setDismissed(new Set());
  }, [snap.projectPath]);
  /** Parts of the timeline a button would cut, while the pointer is on it. */
  const [marks, setMarks] = useState<Span[] | null>(null);
  useEffect(() => setMarks(null), [panel, snap.revision]);
  /** What the last big change did, in plain words, with Undo. */
  const [receipt, setReceipt] = useState<{ kind: CleanKind; n: number; saved: Time; title?: string } | null>(null);
  useEffect(() => {
    if (!receipt) return;
    const id = window.setTimeout(() => setReceipt(null), 8000);
    return () => window.clearTimeout(id);
  }, [receipt]);

  // Refs let the keyboard handler and the playback loop see fresh values.
  const state = useRef({ snap, playhead, selected, playing });
  state.current = { snap, playhead, selected, playing };

  const update = useCallback(
    (s: Snapshot) => {
      onSnap(s);
      const ids = new Set(s.timeline.tracks.flatMap((tr) => tr.clips.map((c) => c.id)));
      setSelected((sel) => sel.filter((id) => ids.has(id)));
    },
    [onSnap],
  );
  // After "Add a video on top", the new clip is picked so it can be moved straight away.
  const pickAdded = useCallback(
    (s: Snapshot) => {
      const before = new Set(state.current.snap.timeline.tracks.flatMap((tr) => tr.clips.map((c) => c.id)));
      update(s);
      const added = s.timeline.tracks.flatMap((tr) => tr.clips).find((c) => !before.has(c.id));
      if (added) setSelected([added.id]);
    },
    [update],
  );

  // Work is saved shortly after every change, without asking.
  useEffect(() => {
    if (!snap.dirty) return;
    const id = window.setTimeout(() => api.autosave().then(update).catch(onError), 800);
    return () => window.clearTimeout(id);
  }, [snap.revision, snap.dirty, update, onError]);

  const projectName = snap.projectPath ? fileName(snap.projectPath).replace(/\.qassa$/i, "") : t("untitled");
  useEffect(() => {
    getCurrentWindow().setTitle(`${projectName} - Qassa`).catch(() => {});
  }, [projectName]);

  const importPaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      setBusy(true);
      try {
        const before = new Set(state.current.snap.timeline.tracks.flatMap((tr) => tr.clips.map((c) => c.id)));
        const after = await api.importMedia(paths);
        update(after);
        // Several pictures at once: offer to make them a slideshow.
        const pics = after.timeline.tracks
          .flatMap((tr) => tr.clips)
          .filter((c) => !before.has(c.id) && after.timeline.assets[c.asset]?.kind === "image")
          .map((c) => c.id);
        setSlideOffer(pics.length >= 2 ? pics : null);
      } catch (e) {
        onError(e);
      } finally {
        setBusy(false);
      }
    },
    [update, onError],
  );

  const chooseFiles = (fromFiles = false) => pickMedia(fromFiles).then(importPaths, onError);

  // Leaving while clips come in, a request runs or a file is written could
  // put one video's changes in another.
  const holds = busy || chatting || exportProgress !== null;
  useEffect(() => onBusy(holds), [holds, onBusy]);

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

  // Listen once: re-subscribing while an export runs could miss its "done".
  const said = useRef({ onError, t });
  said.current = { onError, t };
  useEffect(() => {
    const unProgress = listen<number>("export-progress", (e) => setExportProgress(e.payload));
    const unDone = listen<ExportDone>("export-done", (e) => {
      const { onError, t } = said.current;
      setExportProgress(null);
      const d = e.payload;
      const tooSmall = d.error?.match(/^too-small:(\d+)$/);
      // Try two hooks: an opening clip that would not open.
      const opening = d.error?.match(/^hook-opening:([^|]*)/);
      if (opening) onError(t("hookOpeningFailed", { name: fileName(opening[1]) }));
      else if (tooSmall) onError(Number(tooSmall[1]) > 100 ? t("targetTooSmallAny") : t("targetTooSmall", { n: tooSmall[1] }));
      else if (d.error) onError(t("exportFailed", { error: d.error }));
      else if (!d.cancelled) {
        setExported(d.path);
        setExportedFiles(d.files ?? [d.path]);
        setExportedPlace(d.place ?? null);
        setExportedOnce(true);
      }
    });
    return () => {
      unProgress.then((f) => f());
      unDone.then((f) => f());
    };
  }, []);

  // v1.7: every export goes past the ready-to-post check first, unless the
  // person turned it off for this video.
  function exportVideo(plan?: Omit<ExportPlan, "at">, where = "any") {
    setPlaying(false);
    setWhereTo(where);
    if (readyCheckOff(state.current.snap.projectPath)) return doExport(plan);
    setPendingExport({ plan });
    setPanel("ready");
  }

  async function doExport(plan?: Omit<ExportPlan, "at">) {
    setPlaying(false);
    try {
      const path = await api.exportPath();
      setExported(null);
      setExportedFiles([]);
      setExportProgress(0);
      if (plan) await api.exportMany(path, { ...plan, at: state.current.playhead });
      else await api.exportVideo(path);
    } catch (e) {
      setExportProgress(null);
      onError(e);
    }
  }

  // Masks made in the background change the picture, not the project.
  const [masksMade, setMasksMade] = useState(0);
  const onMasks = useCallback(() => setMasksMade((n) => n + 1), []);

  // Smooth preview copies of heavy footage, made in the background.
  const [copying, setCopying] = useState<number | null>(null);
  useEffect(() => {
    const unP = listen<{ progress: number; left: number }>("proxy-progress", (e) => setCopying(e.payload.progress));
    const unD = listen<number>("proxy-done", (e) => {
      if (e.payload === 0) setCopying(null);
      setMasksMade((n) => n + 1);
    });
    return () => {
      unP.then((f) => f());
      unD.then((f) => f());
    };
  }, []);

  // Voices being cleaned in the background; playback switches over by itself.
  const [cleaning, setCleaning] = useState(false);
  useEffect(() => {
    const un = listen<{ error: string | null }>("voice-done", (e) => {
      setCleaning(false);
      if (e.payload.error) onError(e.payload.error);
    });
    return () => {
      un.then((f) => f());
    };
  }, [onError]);

  const run = useCallback(
    async (command: Command) => {
      try {
        update(await api.execute(command));
      } catch (e) {
        onError(e);
      }
    },
    [update, onError],
  );

  /** The tools in the More menu, also on their keys. */
  const more = useCallback(
    async (what: MoreItem) => {
      const { snap, playhead } = state.current;
      const empty = snap.timeline.tracks.every((tr) => tr.clips.length === 0);
      if (what === "shortcuts") return setShortcutsOpen(true);
      if (empty) return;
      try {
        if (what === "freeze") {
          setPlaying(false);
          update(await api.freezeFrame(playhead));
        } else if (what === "marker") {
          const id = await api.newId("marker");
          update(await api.execute({ command: "addMarker", marker: { id, at: playhead, label: "" } }));
        } else if (what === "voice") {
          setPlaying(false);
          setVoiceAt(playhead);
        } else if (what === "speak") {
          setPlaying(false);
          setSpeakAt(playhead);
        } else if (what === "changeVoice") {
          setPlaying(false);
          const tl = snap.timeline;
          const clip = tl.tracks.flatMap((tr) => tr.clips).find((c) => state.current.selected.includes(c.id) && tl.assets[c.asset]?.hasAudio);
          setChanging({ clip: clip?.id ?? null });
        } else if (what === "lipSync") {
          setPlaying(false);
          const tl = snap.timeline;
          const pictures = tl.tracks.filter((tr) => tr.kind === "video").flatMap((tr) => tr.clips);
          const clip = pictures.find((c) => state.current.selected.includes(c.id));
          const asset = clip ? tl.assets[clip.asset] : undefined;
          setLipSync({ clip: clip && asset ? { id: clip.id, kind: asset.kind, speed: clip.speed ?? 1, seconds: clip.duration / TICKS_PER_SECOND } : null });
        } else if (what === "postKit") {
          setPlaying(false);
          setPostKitOpen(true);
        } else if (what === "cover") {
          setPlaying(false);
          setCoverOpen(true);
        } else if (what === "checkClips") {
          // v1.7: the clip check on the selected clips' files, or on all of them.
          const picked = snap.timeline.tracks.flatMap((tr) => tr.clips).filter((c) => state.current.selected.includes(c.id)).map((c) => c.asset);
          setClipAsk((a) => ({ assets: picked, n: (a?.n ?? 0) + 1 }));
        } else if (what === "fullscreen") {
          const el = document.querySelector(".preview");
          if (document.fullscreenElement) await document.exitFullscreen();
          else await el?.requestFullscreen();
        }
      } catch (e) {
        onError(e);
      }
    },
    [update, onError],
  );

  function onClipChange(c: ClipChange) {
    if (c.kind === "move") run({ command: "move", clip: c.clip, track: c.track, start: c.start });
    else run({ command: "trim", clip: c.clip, edge: c.edge, to: c.to });
  }

  const end = timelineEnd(snap.timeline);

  // Playback: the engine plays the sound; the picture runs on the wall clock
  // and is steered to the sound's clock about ten times a second.
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    const p0 = state.current.playhead >= end ? 0 : state.current.playhead;
    const clock = new PlayClock(p0, performance.now());
    let asking = false;
    let lastAsk = 0;
    api.play(p0).catch(onError);
    const ask = (now: number) => {
      if (asking || now - lastAsk < 100) return;
      asking = true;
      lastAsk = now;
      api
        .playbackClock()
        .then((audio) => {
          // No sound device or not started yet: stay on the wall clock.
          if (audio !== null) clock.correct(audio, (now + performance.now()) / 2);
        })
        .catch(() => {})
        .finally(() => (asking = false));
    };
    const tick = (now: number) => {
      ask(now);
      const pos = clock.at(now);
      if (pos >= end) {
        setPlayhead(end);
        setPlaying(false);
        return;
      }
      setPlayhead(pos);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(raf);
      api.pause().catch(onError);
    };
  }, [playing, end, onError]);

  useEffect(() => {
    if (state.current.playing) api.syncAudio().catch(onError);
  }, [snap.revision, onError]);

  const seek = useCallback((pos: Time) => {
    setPlaying(false);
    setPlayhead(Math.max(0, pos));
  }, []);

  const cutHere = useCallback(async () => {
    const { snap, playhead, selected } = state.current;
    const targets = splitTargets(snap.timeline, playhead, selected);
    if (targets.length === 0) return onError(t("cutNeedsClip"));
    for (const c of targets) {
      const newClip = await api.newId("clip");
      await run({ command: "split", clip: c.id, at: playhead, newClip });
    }
  }, [run, onError, t]);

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
      const frame = frameTicks(snap.timeline.settings);
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      if (mod && e.shiftKey && key === "t") setClickTest(true);
      else if (mod && key === "z") {
        if (e.shiftKey) redo();
        else undo();
      }
      else if (mod && key === "y") redo();
      else if (mod) return;
      else if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
        // Slip (Alt) or roll (Alt+Shift) the one selected clip by a frame.
        const id = state.current.selected.length === 1 ? state.current.selected[0] : null;
        const c = id ? snap.timeline.tracks.flatMap((tr) => tr.clips).find((x) => x.id === id) : null;
        if (!c) return;
        e.preventDefault();
        const step = e.key === "ArrowLeft" ? -frame : frame;
        if (e.shiftKey) run({ command: "roll", clip: c.id, to: c.start + c.duration + step });
        else run({ command: "slip", clip: c.id, by: step });
      }
      else if (e.key === " ") setPlaying((p) => !p);
      else if (key === "s") cutHere();
      else if ((e.key === "Delete" || e.key === "Backspace") && target.closest(".sticker-box")) return;
      else if (e.key === "Delete" || e.key === "Backspace") remove(!e.shiftKey);
      else if (e.key === "ArrowLeft") seek(playhead - (e.shiftKey ? TICKS_PER_SECOND : frame));
      else if (e.key === "ArrowRight") seek(playhead + (e.shiftKey ? TICKS_PER_SECOND : frame));
      else if (e.key === "?") setShortcutsOpen((o) => !o);
      else if (key === "f" && e.shiftKey) more("freeze");
      else if (key === "f") more("fullscreen");
      else if (key === "m") more("marker");
      else if (key === "r") more("voice");
      else if (key === "t") more("speak");
      else if (key === "p") more("postKit");
      else if (key === "k") more("cover");
      else if (e.key === "[" || e.key === "]") {
        const at = (snap.timeline.markers ?? []).map((m) => m.at);
        const to = e.key === "[" ? [...at].reverse().find((x) => x < playhead - 1) : at.find((x) => x > playhead + 1);
        if (to !== undefined) seek(to);
      } else if (e.key === "Home") seek(0);
      else if (e.key === "End") seek(timelineEnd(snap.timeline));
      else if (e.key === "+" || e.key === "=") setPxPerSecond((z) => clampZoom(z * 1.5));
      else if (e.key === "-") setPxPerSecond((z) => clampZoom(z / 1.5));
      else return;
      e.preventDefault();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [undo, redo, cutHere, remove, seek, more, run]);

  const tl = snap.timeline;
  // v1.7: the safe area drawn over the preview (from the check's report while it is open).
  const safe = useSafeArea(safeOn || panel === "ready", whereTo, tl.settings.width, tl.settings.height, panel === "ready" && readyReport ? readyReport.safe : undefined);
  const hasWords = Object.keys(tl.transcripts ?? {}).length > 0;
  const [cleanup, setCleanup] = useState<Cleanup | null>(null);
  useEffect(() => {
    if (!hasWords) return setCleanup(null);
    let live = true;
    api.cleanupSummary().then((c) => live && setCleanup(c), () => {});
    return () => {
      live = false;
    };
  }, [hasWords, snap.revision]);

  const cleaned = useCallback(
    (kind: CleanKind, n: number, after: Snapshot, title?: string) => {
      const saved = timelineEnd(state.current.snap.timeline) - timelineEnd(after.timeline);
      update(after);
      setReceipt({ kind, n, saved, title });
    },
    [update],
  );

  const step = nextStep({ snap, cleanup, dismissed, exported: exportedOnce });
  async function doStep(s: Step) {
    setMarks(null);
    try {
      if (s.kind === "listen") setPanel("text");
      else if (s.kind === "takes") cleaned("takes", s.count ?? 0, await api.removeTakes());
      else if (s.kind === "pauses") cleaned("pauses", s.count ?? 0, await api.removePauses());
      else if (s.kind === "fillers") cleaned("fillers", s.count ?? 0, await api.removeFillers());
      else if (s.kind === "vertical") await api.makeVertical();
      else if (s.kind === "shorts") setPanel("shorts");
      else if (s.kind === "export") await exportVideo();
    } catch (e) {
      onError(e);
    }
  }
  const stepMarks = step?.kind === "takes" ? cleanup?.takesAt : step?.kind === "pauses" ? cleanup?.pausesAt : step?.kind === "fillers" ? cleanup?.fillersAt : undefined;

  // A project of only 3D scenes is not empty: it plays and exports.
  const empty = tl.tracks.every((tr) => tr.clips.length === 0) && !(tl.stages ?? []).length;
  const canCut = splitTargets(tl, playhead, selected).length > 0;
  // Clips the volume control acts on: selected ones that make sound.
  const selectedClips = tl.tracks
    .flatMap((tr) => tr.clips)
    .filter((c) => selected.includes(c.id) && tl.assets[c.asset]?.hasAudio);
  const firstSound = selectedClips[0] && tl.assets[selectedClips[0].asset];
  const selectedAudio = firstSound ? (firstSound.audio ?? {}) : null;
  // Speed works on any selected clip that plays (not still pictures).
  const speedClips = tl.tracks
    .flatMap((tr) => tr.clips)
    .filter((c) => selected.includes(c.id) && tl.assets[c.asset] && tl.assets[c.asset].kind !== "image");
  // Motion acts on one picture clip: the selected one, else the one showing.
  const pictureClips = tl.tracks.filter((tr) => tr.kind === "video").flatMap((tr) => tr.clips);
  const pickedPictures = pictureClips.filter((c) => selected.includes(c.id));
  const motionClip =
    pickedPictures.length === 1
      ? pickedPictures[0]
      : pickedPictures.length === 0
        ? (tl.tracks.find((tr) => tr.kind === "video" && !tr.hidden && tr.clips.some((c) => c.start <= playhead && playhead < c.start + c.duration))?.clips.find(
            (c) => c.start <= playhead && playhead < c.start + c.duration,
          ) ?? null)
        : null;
  // Group, plugins: any selected clips (a plugin goes on one, else the one showing).
  const pickedClips = tl.tracks.flatMap((tr) => tr.clips).filter((c) => selected.includes(c.id));
  const pluginClip = pickedClips.length === 1 ? pickedClips[0] : pickedClips.length === 0 ? motionClip : null;
  // Background removal acts on the selected video clips, or all of them.
  const videoClips = tl.tracks.filter((tr) => tr.kind === "video").flatMap((tr) => tr.clips);
  const pickedVideo = videoClips.filter((c) => selected.includes(c.id) && tl.assets[c.asset]?.kind === "video");
  const backdropClips = pickedVideo.length ? pickedVideo : videoClips.filter((c) => tl.assets[c.asset]?.kind === "video");
  // Music lives on audio tracks; those are the ones that can duck under speech.
  const musicTracks = tl.tracks.filter((tr) => tr.kind === "audio" && tr.clips.some((c) => selected.includes(c.id)));

  type ToolPanel = "captions" | "text" | "shorts" | "titles" | "music" | "library" | "style";
  /** A tool that opens its panel beside the picture. */
  const panelTool = (which: ToolPanel, icon: ReactNode, name: Key, hint: Key) => (
    <button
      className={panel === which ? "soft icon-text active" : "soft icon-text"}
      onClick={() => togglePanel(which)}
      disabled={empty}
      title={t(hint)}
      aria-pressed={panel === which}
      data-testid={which}
    >
      {icon}
      <span>{t(name)}</span>
      <AiMark tool={which} />
    </button>
  );
  /** A tool that opens its own window or acts at the playhead (also on its key). */
  const moreTool = (what: MoreItem, icon: ReactNode) => {
    if (!offered(what)) return null;
    const m = MORE_TOOLS.find((x) => x.what === what);
    if (!m) return null;
    return (
      <button
        className="soft icon-text"
        onClick={() => more(what)}
        disabled={empty}
        title={m.key && !isPhone() ? `${t(m.name)} (${m.key})` : t(m.name)}
        data-more={what}
        data-testid={`tool-${what}`}
      >
        {icon}
        <span>{t(SHORT[what] ?? m.name)}</span>
        <AiMark tool={what} />
      </button>
    );
  };

  /** What "+" adds to this video from the chat. */
  const addMenu: AddItem[] = [
    { id: "chat-add-clips", icon: <MediaIcon />, label: t("vibeAddClips"), go: () => void chooseFiles() },
    ...(ios ? [{ id: "chat-add-files", icon: <FolderIcon />, label: t("vibeAddFiles"), go: () => void chooseFiles(true) }] : []),
    ...(empty
      ? []
      : [
          { id: "chat-library", icon: <LibraryIcon />, label: t("library"), go: () => setPanel("library") },
          { id: "chat-scenes", icon: <SparkIcon />, label: t("toolScenes"), go: () => setNoFilming(true), ai: true },
        ]),
    ...(offered("stage3d") ? [{ id: "chat-stage3d", icon: <CubeIcon />, label: t("scene3d"), go: () => setPanel("stage3d"), ai: true }] : []),
  ];

  return (
    <div className={`app ${dropping ? "dropping" : ""}`} data-view={view} data-empty={empty || undefined} data-drop-text={t("dropOverlay")}>
      <header className="toolbar">
        {!chatView ? (
          <button className="ghost icon-text" onClick={onClose} disabled={holds} aria-label={t("back")} data-testid="back">
            <BackIcon />
            <span>{t("back")}</span>
          </button>
        ) : (
          !sideOpen && (
            <button className="ghost icon-only" onClick={onSide} aria-label={t("sideOpen")} title={t("sideOpen")} data-testid="side-open">
              <MenuIcon />
            </button>
          )
        )}
        <ProjectName
          name={projectName}
          onRename={async (n) => {
            const renamed = await api.renameProject(n);
            // One video, one chat: it keeps its conversation under the new name.
            moveChat(snap.projectPath, renamed.projectPath);
            update(renamed);
          }}
        />
        <span className="save-state" aria-live="polite">
          {snap.dirty ? t("saving") : (
            <>
              <CheckIcon /> {t("saved")}
            </>
          )}
        </span>
        {copying !== null && (
          <span className="proxy-note" title={t("proxyHint")} data-testid="proxy-note">
            {t("proxyWorking", { pct: Math.round(copying * 100) })}
          </span>
        )}
        {step && !chatView && (
          <span className="next-step" data-testid="next-step" data-step={step.kind}>
            <button
              className="next-step-go"
              onClick={() => doStep(step)}
              disabled={exportProgress !== null}
              onPointerEnter={() => stepMarks && setMarks(stepMarks)}
              onPointerLeave={() => setMarks(null)}
              onFocus={() => stepMarks && setMarks(stepMarks)}
              onBlur={() => setMarks(null)}
              title={stepMarks ? t("previewCuts") : undefined}
              data-testid="next-step-go"
            >
              <span className="next-step-label">{t("nextLabel")}</span>
              <span>{stepText(t, step)}</span>
            </button>
            <button
              className="next-step-close"
              onClick={() => setDismissed((d) => new Set(d).add(step.kind))}
              title={t("notNow")}
              aria-label={t("notNow")}
              data-testid="next-step-close"
            >
              ✕
            </button>
          </span>
        )}
        <span className="grow" />
        {chatView ? (
          <button className="soft icon-text to-studio" onClick={() => onView("studio")} title={t("viewStudioHint")} data-testid="to-studio">
            <ToolsIcon />
            <span>{t("viewStudio")}</span>
          </button>
        ) : (
          <button
            className={panel === "chat" ? "soft icon-text ask-qassa active" : "soft icon-text ask-qassa"}
            onClick={() => togglePanel("chat")}
            title={t("chatHint")}
            aria-pressed={panel === "chat"}
            data-testid="ask-qassa"
          >
            <ChatIcon />
            <span>{t("chat")}</span>
          </button>
        )}
        <button
          className="ghost icon-text"
          onClick={undo}
          disabled={!snap.canUndo}
          title={`${snap.canUndo ? undoText(lang, "undo", snap.undoLabel) : t("nothingToUndo")} (Ctrl+Z)`}
          data-testid="undo"
        >
          <UndoIcon />
          <span>{snap.canUndo ? undoText(lang, "undo", snap.undoLabel) : t("undo")}</span>
        </button>
        <button
          className="ghost icon-only"
          onClick={redo}
          disabled={!snap.canRedo}
          title={`${snap.canRedo ? undoText(lang, "redo", snap.redoLabel) : t("nothingToRedo")} (Ctrl+Shift+Z)`}
        >
          <RedoIcon />
        </button>
        <ExportButton
          disabled={empty}
          busy={exportProgress !== null}
          width={tl.settings.width}
          height={tl.settings.height}
          hasWords={Object.keys(tl.transcripts ?? {}).length > 0}
          onExport={(plan, where) => exportVideo(plan, where)}
          onError={onError}
          // Try two hooks
          hookText={currentHook(tl.titles)}
          projectPath={snap.projectPath}
        />
      </header>

      {(snap.readOnly || snap.missingMedia.length > 0) && (
        <div className="banners">
          {snap.readOnly && (
            <div className="banner banner-warn" data-testid="newer-project">
              {t("newerProject")}
            </div>
          )}
          {snap.missingMedia.length > 0 && (
            <div className="banner banner-warn" title={snap.missingMedia.join("\n")}>
              {snap.missingMedia.length === 1
                ? t("missingOne", { name: fileName(snap.missingMedia[0]) })
                : t("missingMany", { n: snap.missingMedia.length })}
            </div>
          )}
        </div>
      )}

      <div className="workspace">
      <nav className="rail" aria-label={t("jobs")} data-testid="rail" data-tip="rail">
        <button
          className="rail-item to-chat"
          onClick={() => {
            setPanel(null);
            onView("chat");
          }}
          title={t("viewChatHint")}
          data-testid="to-chat"
        >
          <ChatIcon />
          <span>{t("viewChat")}</span>
        </button>
        {JOBS.map((j) => (
          <button
            key={j.id}
            className={job === j.id && !empty ? "rail-item active" : "rail-item"}
            onClick={() => setJob(j.id)}
            disabled={empty}
            aria-pressed={job === j.id}
            title={t(j.hint)}
            data-testid={`job-${j.id}`}
            data-tools={j.tools.join(" ")}
          >
            <JobIcon job={j.id} />
            <span>{t(j.name)}</span>
          </button>
        ))}
        <button
          className="rail-item do-for-me"
          data-tip="for-me"
          onClick={() => {
            const def = JOBS.find((j) => j.id === job);
            if (!def) return;
            setAsk((a) => ({ text: t(def.ask), n: (a?.n ?? 0) + 1 }));
            setPanel("chat");
          }}
          disabled={empty}
          title={t("doForMeHint", { ask: t(JOBS.find((j) => j.id === job)?.ask ?? "askEdit") })}
          data-testid="do-for-me"
        >
          <SparkIcon />
          <span>{t("doForMe")}</span>
        </button>
      </nav>
      <div className="work-main">
      {!chatView && !panel && !empty && tipsDone && !firstEditDone && !hasWords && !(tl.titles?.length) && !tl.tracks.some((tr) => tr.kind === "audio" && tr.clips.length) && (
        <div className="first-edit" role="region" aria-label={t("firstEditTitle")} data-testid="first-edit">
          <SparkIcon />
          <div className="first-edit-text">
            <strong>{t("firstEditTitle")}</strong>
            <span>{t("firstEditText")}</span>
          </div>
          <button
            className="primary"
            onClick={() => {
              endFirstEdit();
              setAsk((a) => ({ text: t("askFirstEdit"), n: (a?.n ?? 0) + 1 }));
              setPanel("chat");
            }}
            data-testid="first-edit-go"
          >
            {t("firstEditGo")}
          </button>
          <button className="ghost" onClick={endFirstEdit} data-testid="first-edit-skip">
            {t("firstEditSkip")}
          </button>
        </div>
      )}
      <main className="stage">
        <div className="canvas-area" aria-label={t("canvasLabel")}>
        {empty ? (
          <div className="empty-wrap">
            <button className="empty" onClick={() => chooseFiles()} disabled={busy}>
              <span className="empty-plus">
                <PlusIcon size={40} />
              </span>
              <span className="empty-title">{busy ? t("importing") : t("dropTitle")}</span>
              <span className="empty-sub">{t("dropSub")}</span>
            </button>
            {offered("stage3d") && (
              <button className="empty-3d soft" onClick={() => setPanel("stage3d")} disabled={busy} data-testid="empty-3d">
                <PersonIcon />
                <span className="empty-3d-text">
                  <span className="empty-title">{t("scene3dEmpty")}</span>
                  <span className="empty-sub">{t("scene3dEmptySub")}</span>
                </span>
              </button>
            )}
          </div>
        ) : (
          <Preview
            time={playhead}
            revision={snap.revision * 1000 + masksMade}
            settings={tl.settings}
            empty={empty}
            playing={playing}
            overlay={(rect) => (
              <>
                {pinPick && (
                  <div
                    className="pin-pick-layer"
                    style={{ top: rect.top, left: rect.left, width: rect.width, height: rect.height }}
                    onClick={async (e) => {
                      const r = e.currentTarget.getBoundingClientRect();
                      const id = pinPick;
                      setPinPick(null);
                      try {
                        update(await api.pinTo(id, [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height]));
                      } catch (err) {
                        onError(err);
                      }
                    }}
                    data-testid="pin-pick-layer"
                  >
                    <span className="pin-pick-note">{t("pinPickNote")}</span>
                  </div>
                )}
                {(tl.stickers?.length ?? 0) > 0 && (
                  <StickerOverlay stickers={tl.stickers ?? []} playhead={playhead} rect={rect} selected={sticker} onSelect={setSticker} onRun={run} />
                )}
                {/* v1.7: safe area over the preview, and its switch */}
                {(safeOn || panel === "ready") && safe && <SafeAreaOverlay rect={rect} safe={safe} />}
                {!chatView && tl.settings.height > tl.settings.width && (
                  <button
                    className={safeOn ? "chip on safe-toggle" : "chip safe-toggle"}
                    style={{ top: rect.top + 8, left: rect.left + rect.width - 8 }}
                    onClick={() => {
                      setSafeOn((o) => {
                        try {
                          localStorage.setItem("qassa.safeArea", o ? "0" : "1");
                        } catch {
                          /* storage unavailable */
                        }
                        return !o;
                      });
                    }}
                    aria-pressed={safeOn}
                    title={t("readySafeHint")}
                    data-testid="safe-toggle"
                  >
                    {t("readySafeToggle")}
                  </button>
                )}
              </>
            )}
          />
        )}
        {captionsOpen && !empty && (
          <CaptionsPanel
            snap={snap}
            playhead={playhead}
            onSnap={update}
            onRun={run}
            onSeek={seek}
            onError={onError}
            onClose={() => setPanel(null)}
          />
        )}
        {panel === "text" && !empty && (
          <TextPanel
            snap={snap}
            playhead={playhead}
            onSnap={update}
            onCleaned={cleaned}
            onMarks={setMarks}
            onSeek={seek}
            onError={onError}
            onClose={() => setPanel(null)}
          />
        )}
        {panel === "titles" && !empty && (
          <TitlesPanel
            snap={snap}
            playhead={playhead}
            onSnap={update}
            onRun={run}
            onSeek={seek}
            onError={onError}
            onClose={() => setPanel(null)}
            onPickSticker={setSticker}
            onPinPick={setPinPick}
          />
        )}
        {panel === "music" && !empty && <MusicPanel snap={snap} playhead={playhead} onSnap={update} onError={onError} onClose={() => setPanel(null)} />}
        {panel === "library" && !empty && (
          <LibraryPanel snap={snap} playhead={playhead} onRun={run} onSnap={update} onError={onError} onClose={() => setPanel(null)} />
        )}
        {panel === "stage3d" && (
          <StagePanel snap={snap} playhead={playhead} onRun={run} onSeek={seek} onError={onError} onClose={() => setPanel(null)} />
        )}
        {panel === "style" && !empty && <StylePanel onSnap={update} onError={onError} onClose={() => setPanel(null)} />}
        {/* v1.7: ready-to-post check before export */}
        {panel === "ready" && !empty && (
          <ReadyCheckPanel
            snap={snap}
            whereTo={whereTo}
            onSnap={update}
            onSeek={seek}
            onReport={setReadyReport}
            onError={onError}
            onClose={() => {
              setPanel(null);
              setPendingExport(null);
            }}
            onExport={() => {
              const plan = pendingExport?.plan;
              setPanel(null);
              setPendingExport(null);
              doExport(plan);
            }}
          />
        )}
        {!empty && <ClipCheckCard snap={snap} ask={clipAsk} onSnap={update} onError={onError} />}
        {panel === "shorts" && !empty && (
          <ShortsPanel
            snap={snap}
            found={shortsFound}
            onFound={setShortsFound}
            onSnap={update}
            onSeek={seek}
            onError={onError}
            onClose={() => setPanel(null)}
          />
        )}
        </div>
        <ChatPanel
          hidden={!chatView && panel !== "chat"}
          docked={chatView}
          snap={snap}
          onSnap={update}
          ctx={{
            playhead: () => state.current.playhead,
            openPanel: (which) => setPanel(which),
            openPostKit: () => setPostKitOpen(true),
            openCover: () => setCoverOpen(true),
            exportVideo: async () => exportVideo(),
            freeze: () => more("freeze"),
            marker: () => more("marker"),
            onMasks,
          }}
          onClose={() => setPanel(null)}
          ask={ask}
          said={startSaid}
          add={addMenu}
          onAddClips={() => chooseFiles()}
          adding={busy}
          onPlay={setPlaying}
          onTune={setPanel}
          onNewVideo={onNewVideo}
          onBusy={setChatting}
        />
      </main>

      <div className="controls">
        <div className="controls-side job-tools" data-job={job}>
          <button className="primary icon-text add-clips" onClick={() => chooseFiles()} disabled={busy} title={t("addClips")} data-testid="add-clips">
            <PlusIcon />
            <span>{busy ? t("importing") : t("addClips")}</span>
          </button>
          {ios && (
            <button className="soft icon-text" onClick={() => chooseFiles(true)} disabled={busy} title={t("addFromFilesHint")} data-testid="add-from-files">
              <FolderIcon />
              <span>{t("addFromFiles")}</span>
            </button>
          )}
          <span className="tool-sep" aria-hidden />
          {/* Every job's tools stay mounted (work running in one keeps going), only the chosen job's show. */}
          <span className="tool-group" hidden={job !== "media"} data-job="media">
            {panelTool("library", <LibraryIcon />, "library", "libraryHint")}
            <button className="soft icon-text" onClick={() => setNoFilming(true)} disabled={empty} title={t("nfToolHint")} data-testid="add-scenes">
              <SparkIcon />
              <span>{t("toolScenes")}</span>
              <AiMark tool="add-scenes" />
            </button>
            {offered("stage3d") && (
              <button
                className={panel === "stage3d" ? "soft icon-text active" : "soft icon-text"}
                onClick={() => togglePanel("stage3d")}
                aria-pressed={panel === "stage3d"}
                title={t("scene3dHint")}
                data-testid="tool-stage3d"
              >
                <CubeIcon />
                <span>{t("scene3d")}</span>
                <AiMark tool="stage3d" />
              </button>
            )}
          </span>
          <span className="tool-group" hidden={job !== "edit"} data-job="edit">
            {panelTool("text", <TextIcon />, "text", "textHint")}
            {panelTool("shorts", <SparkIcon />, "shorts", "shortsHint")}
            <VerticalButton disabled={empty} onSnap={update} onError={onError} />
            {moreTool("freeze", <FreezeIcon />)}
            {moreTool("marker", <FlagIcon />)}
          </span>
          <span className="tool-group" hidden={job !== "words"} data-job="words">
            {panelTool("captions", <CaptionsIcon />, "captions", "captionsHint")}
            {panelTool("titles", <TitleIcon />, "titles", "titlesHint")}
          </span>
          <span className="tool-group" hidden={job !== "audio"} data-job="audio">
            {panelTool("music", <MusicIcon />, "music", "musicHint")}
            {moreTool("voice", <MicIcon />)}
            {moreTool("speak", <SpeakIcon />)}
            {moreTool("changeVoice", <WaveIcon />)}
            {moreTool("lipSync", <LipsIcon />)}
          </span>
          <span className="tool-group" hidden={job !== "look"} data-job="look">
            <LookButton
              clips={backdropClips}
              size={[tl.settings.width, tl.settings.height]}
              scope={pickedVideo.length ? "selected" : "all"}
              time={playhead}
              disabled={empty || backdropClips.length === 0}
              onRun={run}
              onError={onError}
            />
            <BackgroundButton
              clips={backdropClips}
              scope={pickedVideo.length ? "selected" : "all"}
              disabled={empty || backdropClips.length === 0}
              onRun={run}
              onFound={onMasks}
              onError={onError}
            />
            {panelTool("style", <StyleIcon />, "style", "styleHint")}
            <EffectsControl
              particles={{ particles: tl.particles ?? [], playhead, end: timelineEnd(tl), onRun: run }}
              plugins={{ clip: pluginClip, asset: pluginClip ? tl.assets[pluginClip.asset] : undefined, onRun: run, onError }}
              group={{ selected: pickedClips, snap, update, onError, onPicked: setSelected }}
            />
          </span>
          <span className="tool-group" hidden={job !== "publish"} data-job="publish">
            <button
              className={panel === "ready" ? "soft icon-text active" : "soft icon-text"}
              onClick={() => {
                setPendingExport(null);
                setPanel((o) => (o === "ready" ? null : "ready"));
              }}
              disabled={empty}
              aria-pressed={panel === "ready"}
              title={t("finishCheckHint")}
              data-testid="finish-check"
            >
              <ShieldIcon />
              <span>{t("finishCheck")}</span>
            </button>
            {moreTool("cover", <ImageIcon />)}
            {moreTool("postKit", <NoteIcon />)}
            {moreTool("checkClips", <CheckIcon />)}
          </span>
        </div>
        <div className="controls-center">
          <button
            className="play"
            onClick={() => setPlaying((p) => !p)}
            disabled={empty}
            title={playing ? t("pause") : t("play")}
            data-tip="play"
            data-testid="play"
          >
            {playing ? <PauseIcon size={22} /> : <PlayIcon size={22} />}
          </button>
          <span className="timecode" dir="ltr" data-testid="clock">
            {formatClock(playhead)} / {formatClock(end)}
          </span>
        </div>
        <div className="controls-side controls-end" role="group" aria-label={t("clipTools")} title={t("clipToolsHint")} data-tip="clip-tools">
          {!empty && selected.length === 0 && (
            <span className="clip-hint" aria-hidden data-testid="pick-clip-hint">
              {t("pickClipHint")}
            </span>
          )}
          <LayoutControl clips={pickedPictures} tracks={tl.tracks} assets={tl.assets} playhead={playhead} onRun={run} onSnap={pickAdded} onCut={update} addOnTop={api.addOnTop} onError={onError} />
          <CropControl
            clips={pickedPictures.length ? pickedPictures : motionClip ? [motionClip] : []}
            assets={tl.assets}
            onRun={run}
            onSteadied={onMasks}
            onError={onError}
          />
          <MotionControl clip={motionClip} hasWords={Object.keys(tl.transcripts ?? {}).length > 0} playhead={playhead} onRun={run} onSeek={seek} />
          <SpeedControl
            clips={speedClips}
            onSet={(speed) => run({ command: "setSpeed", clips: speedClips.map((c) => c.id), speed })}
            canReverse={speedClips.length === 1 && tl.assets[speedClips[0].asset]?.kind === "video"}
            canRamp={speedClips.length === 1 && !groupOf(tl.assets[speedClips[0].asset])}
            onRamp={(ramp) => speedClips.length === 1 && run({ command: "setRamp", clip: speedClips[0].id, ramp })}
            onReverse={async () => {
              try {
                setPlaying(false);
                update(await api.reverseClip(speedClips[0].id));
              } catch (e) {
                onError(e);
              }
            }}
          />
          <VolumeControl
            clips={selectedClips}
            onSet={(volume) => run({ command: "setVolume", clips: selectedClips.map((c) => c.id), volume })}
            onClean={async (clean, voice) => {
              await run({ command: "cleanVoice", clips: selectedClips.map((c) => c.id), clean, voice });
              if (clean) {
                setCleaning(true);
                api.prepareVoice().catch(onError);
              }
            }}
            cleaning={cleaning}
            duck={musicTracks.length ? musicTracks.every((tr) => tr.duck) : null}
            onDuck={(duck) => run({ command: "duckTracks", tracks: musicTracks.map((tr) => tr.id), duck })}
            audio={selectedAudio}
            playhead={playhead}
            onSound={(sound) => run({ command: "setSound", clips: selectedClips.map((c) => c.id), sound })}
            onAudio={async (pick) => {
              await run({ command: "setAudio", clips: selectedClips.map((c) => c.id), ...pick });
              // A cleaned voice is made again from the new sound.
              if (selectedClips.some((c) => c.cleanVoice)) {
                setCleaning(true);
                api.prepareVoice().catch(onError);
              }
            }}
          />
          <button className="soft icon-text" onClick={cutHere} disabled={!canCut} title={t("cutHint")} data-tip="cut" data-testid="cut">
            <ScissorsIcon />
            <span>{t("cut")}</span>
          </button>
          <button
            className="soft icon-text"
            onClick={() => remove(true)}
            disabled={selected.length === 0}
            title={t("deleteHint")}
            data-tip="delete"
            data-testid="delete"
          >
            <TrashIcon />
            <span>{t("delete")}</span>
          </button>
          <MoreMenu disabled={empty} onPick={more} />
        </div>
      </div>

      </div>
      </div>

      <div className="timeline-wrap" dir="ltr">
        <Timeline
          timeline={tl}
          playhead={playhead}
          selected={selected}
          pxPerSecond={pxPerSecond}
          onZoom={setPxPerSecond}
          onSeek={seek}
          onSelect={setSelected}
          onChange={onClipChange}
          marks={marks}
          onRun={run}
          onPickStage={offered("stage3d") ? () => setPanel("stage3d") : undefined}
          onPickSticker={(id, at) => {
            setSticker(id);
            seek(at);
          }}
          onTransition={(into, transition, everywhere) =>
            run({ command: "setTransition", clips: everywhere ? allJoinClips(tl.tracks) : [into], transition })
          }
        />
      </div>

      {!empty && !chatView && <Tips onDone={() => setTipsDone(true)} />}
      {shortcutsOpen && <Shortcuts onClose={() => setShortcutsOpen(false)} />}
      {coverOpen && <Cover start={snap.timeline.titles?.find((x) => x.look === "hook" || x.look === "card")?.text ?? ""} onError={onError} onClose={() => setCoverOpen(false)} />}
      {postKitOpen && <PostKit onError={onError} onClose={() => setPostKitOpen(false)} />}
      {speakAt !== null && (
        <Speak
          at={speakAt}
          start={snap.timeline.titles?.find((x) => x.look === "hook" || x.look === "card")?.text ?? ""}
          onDone={update}
          onError={onError}
          onClose={() => setSpeakAt(null)}
        />
      )}
      {lipSync && <LipSync clip={lipSync.clip} onDone={update} onError={onError} onClose={() => setLipSync(null)} />}
      {changing && <ChangeVoice clip={changing.clip} onDone={update} onError={onError} onClose={() => setChanging(null)} />}
      {voiceAt !== null && (
        <VoiceOver
          at={voiceAt}
          onPlay={(on) => {
            if (on) seek(voiceAt);
            setPlaying(on);
          }}
          onDone={update}
          onError={onError}
          onClose={() => setVoiceAt(null)}
        />
      )}

      {exportProgress !== null && (
        <div className="modal-backdrop">
          <div className="modal">
            <div className="modal-title">{t("exporting")}</div>
            <div className="progress">
              <div className="progress-bar" style={{ width: `${Math.round(exportProgress * 100)}%` }} />
            </div>
            <div className="modal-row">
              <span dir="ltr">{Math.round(exportProgress * 100)}%</span>
              <button onClick={() => api.cancelExport()}>{t("cancel")}</button>
            </div>
          </div>
        </div>
      )}
      {clickTest && <ClickTest onClose={() => setClickTest(false)} />}
      {noFilming && (
        <NoFilming
          broll={{ playhead, stretch: brollStretch(tl, selected), frame: { w: tl.settings.width, h: tl.settings.height } }}
          onClose={() => setNoFilming(false)}
          onOpen={(s) => {
            setNoFilming(false);
            update(s);
          }}
          onError={onError}
          onStage3d={() => {
            setNoFilming(false);
            setPanel("stage3d");
          }}
        />
      )}
      {slideOffer && !receipt && (
        <div className="toast receipt" role="status" data-testid="slideshow-offer">
          <span>{t("slideshowOffer", { n: slideOffer.length })}</span>
          <button
            className="soft"
            onClick={async () => {
              const ids = slideOffer;
              setSlideOffer(null);
              try {
                update(await api.makeSlideshow(ids, 3));
              } catch (e) {
                onError(e);
              }
            }}
            data-testid="make-slideshow"
          >
            {t("slideshowMake")}
          </button>
          <button className="ghost" onClick={() => setSlideOffer(null)} aria-label={t("close")}>
            ✕
          </button>
        </div>
      )}
      {receipt && (
        <div className="toast receipt" role="status" data-testid="receipt">
          <span>
            {t(receiptKey(receipt.kind, receipt.n), {
              n: receipt.n,
              s: shortSeconds(receipt.saved),
              title: receipt.title ?? "",
            })}
          </span>
          <button
            className="soft"
            onClick={async () => {
              setReceipt(null);
              await undo();
            }}
            data-testid="receipt-undo"
          >
            {t("undo")}
          </button>
          <button className="ghost" onClick={() => setReceipt(null)} aria-label={t("close")}>
            ✕
          </button>
        </div>
      )}
      {packing && <PostPack files={packing} whereTo={whereTo} onClose={() => setPacking(null)} onError={onError} />}
      {exported && !receipt && (
        <div className="toast toast-ok" data-testid="exported">
          <div>
            <strong>{t("exportDone")}</strong>
            <div className="toast-sub">
              {exportedFiles.length > 1 ? t("showFiles", { n: exportedFiles.length, path: fileName(exported) }) : t("showFile", { path: fileName(exported) })}
            </div>
            {(() => {
              const note = exportNote(ios ? "ios" : isAndroid() ? "android" : "computer", exportedPlace);
              return note && <div className="toast-sub" data-testid="exported-where">{t(note.key, { place: note.place })}</div>;
            })()}
          </div>
          <button className="soft icon-text desktop-only" onClick={() => revealItemInDir(exported).catch(onError)}>
            <FolderIcon />
          </button>
          {/* Post pack folder */}
          <button className="soft" onClick={() => setPacking(exportedFiles.length ? exportedFiles : [exported])} data-testid="make-post-pack">
            {t("packOffer")}
          </button>
          <button className="ghost" onClick={() => setExported(null)}>
            ✕
          </button>
        </div>
      )}
    </div>
  );
}

function receiptKey(kind: CleanKind, n: number) {
  if (kind === "moved") return "receiptMoved" as const;
  const base = kind === "takes" ? "receiptTakes" : kind === "pauses" ? "receiptPauses" : kind === "fillers" ? "receiptFillers" : "receiptWords";
  return n === 1 ? (`${base}One` as const) : base;
}

function stepText(t: ReturnType<typeof useT>, s: Step): string {
  const vars = { n: s.count ?? 0, s: shortSeconds(s.saved ?? 0) };
  switch (s.kind) {
    case "listen":
      return t("stepListen");
    case "takes":
      return t(vars.n === 1 ? "stepTakesOne" : "stepTakes", vars);
    case "pauses":
      return t(vars.n === 1 ? "stepPausesOne" : "stepPauses", vars);
    case "fillers":
      return t(vars.n === 1 ? "stepFillersOne" : "stepFillers", vars);
    case "vertical":
      return t("stepVertical");
    case "shorts":
      return t("stepShorts");
    case "export":
      return t("stepExport");
  }
}

/** The project name; click it to rename. */
function ProjectName({ name, onRename }: { name: string; onRename: (n: string) => void }) {
  const t = useT();
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState(name);
  useEffect(() => setValue(name), [name]);
  if (!editing)
    return (
      <button className="project-title" dir="auto" onClick={() => setEditing(true)} title={t("rename")}>
        {name}
      </button>
    );
  const done = () => {
    setEditing(false);
    if (value.trim() && value.trim() !== name) onRename(value.trim());
    else setValue(name);
  };
  return (
    <input
      className="project-title-input"
      autoFocus
      value={value}
      onChange={(e) => setValue(e.target.value)}
      onBlur={done}
      onKeyDown={(e) => {
        if (e.key === "Enter") done();
        if (e.key === "Escape") {
          setValue(name);
          setEditing(false);
        }
      }}
    />
  );
}

const FIRST_EDIT_KEY = "qassa.firstEdit.done";
function stored(key: string): boolean {
  try {
    return localStorage.getItem(key) === "1";
  } catch {
    return false;
  }
}

/** Short names in the jobs bar (the full name is the tooltip). */
const SHORT: Partial<Record<MoreItem, Key>> = {
  voice: "toolVoice",
  speak: "toolSpeak",
  changeVoice: "toolChangeVoice",
  lipSync: "toolLipSync",
  freeze: "toolFreeze",
  marker: "toolMarker",
  cover: "toolCover",
  postKit: "toolPostKit",
  checkClips: "toolCheckClips",
};

/** The rail's picture for each job. */
function JobIcon({ job }: { job: Job }) {
  switch (job) {
    case "media":
      return <MediaIcon />;
    case "edit":
      return <ScissorsIcon />;
    case "words":
      return <TitleIcon />;
    case "audio":
      return <MusicIcon />;
    case "look":
      return <LookIcon />;
    case "publish":
      return <PublishIcon />;
  }
}

/** A small spark on tools Qassa's AI does for you. */
function AiMark({ tool }: { tool: string }) {
  const t = useT();
  if (!AI_TOOLS.has(tool as ProjectTool)) return null;
  return <i className="ai-mark" title={t("aiMarkHint")} aria-label={t("aiMark")} />;
}
