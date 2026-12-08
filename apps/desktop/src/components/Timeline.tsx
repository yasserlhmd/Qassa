import { memo, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useStableCallback } from "../hooks";
import type { Asset, Clip, Command, Id, Marker, Timeline as TimelineDoc, Time, Title, Track, Transition, TransitionKind } from "../types";
import { useT, type Key } from "../i18n";
import { keySpots } from "../motionMath";
import { LENGTHS, joins, shownLength, speedLabel, type Join } from "../transitionMath";
import { TICKS_PER_SECOND, clipEnd, fileName, formatClock, groupOf, timelineEnd } from "../types";
import { FilmIcon, MusicIcon, PersonIcon } from "./Icons";
import { dragStart, peakBetween, rulerStep, thumbIndex, trimEndTo, trimStartTo, visibleSpan } from "../timelineMath";
import { WAVE_PER_SECOND, type Thumbs } from "../api";
import { useThumbs, useWaveform } from "../mediaCache";
import { stickerUrl } from "../stickerMath";
import { useDismiss } from "../hooks";
import { HOLD_MS, SLOP, anchoredScroll, clampZoom, fitZoom, isDoubleTap, midpoint, pinchMove, pinchStart, wheelZoomFactor, type Pinch, type Tap } from "../gestureMath";

export type ClipChange =
  | { kind: "move"; clip: Id; track: Id; start: Time }
  | { kind: "trim"; clip: Id; edge: "start" | "end"; to: Time };

interface Props {
  timeline: TimelineDoc;
  playhead: Time;
  selected: Id[];
  pxPerSecond: number;
  /** The zoom settled after a pinch, Ctrl + wheel or double tap. */
  onZoom?: (pxPerSecond: number) => void;
  onSeek: (t: Time) => void;
  onSelect: (ids: Id[]) => void;
  onChange: (change: ClipChange) => void;
  /** Parts a button would cut, shown while the pointer is on it. */
  marks?: [Time, Time][] | null;
  /** Set how a clip comes in from the one before it; everywhere: on every cut. */
  onTransition?: (into: Id, transition: Transition | null, everywhere: boolean) => void;
  /** A sticker mark was clicked: select it and go to where it starts. */
  onPickSticker?: (id: Id, at: Time) => void;
  /** A 3D scene's mark was pressed: open its panel. */
  onPickStage?: (at: Time) => void;
  /** Rename or remove markers. */
  onRun?: (c: Command) => void;
}

const HEADER_W = 44;

/** A clip being dragged: what it would look like if dropped now. */
interface Drag {
  clip: Id;
  mode: "move" | "start" | "end";
  track: Id;
  start: Time;
  duration: Time;
}

export function Timeline(p: Props) {
  const { timeline, playhead, selected } = p;
  const scrollRef = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [openJoin, setOpenJoin] = useState<Id | null>(null);
  // Which part of the lanes is on screen, so clips draw only that part.
  const [view, setView] = useState({ left: 0, width: 2000 });
  useEffect(() => {
    const el = scrollRef.current!;
    const update = () => setView({ left: el.scrollLeft, width: el.clientWidth });
    update();
    el.addEventListener("scroll", update, { passive: true });
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => {
      el.removeEventListener("scroll", update);
      ro.disconnect();
    };
  }, []);

  // ---- Zoom ----
  // While fingers (or a trackpad) zoom, the timeline keeps its own zoom and
  // redraws at most once a frame; the editor hears the settled zoom when the
  // gesture ends, so the rest of the screen does not redraw on every step.
  const [livePx, setLivePx] = useState<number | null>(null);
  const pxPerSecond = livePx ?? p.pxPerSecond;
  const zoom = useRef<{ px: number; scroll: number } | null>(null);
  const frame = useRef(0);
  const settle = useRef(0);
  const shownPx = useRef(pxPerSecond);
  const zooming = useRef(false);
  const onZoom = useStableCallback((px: number) => p.onZoom?.(px));

  /** Show zoom `px` with the lanes scrolled to `scroll`, on the next frame. */
  const zoomTo = useStableCallback((px: number, scroll: number) => {
    zoom.current = { px, scroll };
    zooming.current = true;
    if (!frame.current)
      frame.current = requestAnimationFrame(() => {
        frame.current = 0;
        if (zoom.current) setLivePx(zoom.current.px);
      });
  });
  /** The gesture ended: hand the zoom to the editor. */
  const endZoom = useStableCallback(() => {
    clearTimeout(settle.current);
    const z = zoom.current;
    if (!z) return;
    cancelAnimationFrame(frame.current);
    frame.current = 0;
    zooming.current = false;
    if (p.onZoom) {
      onZoom(z.px);
      setLivePx(null);
    } else setLivePx(z.px); // nobody keeps the zoom: the timeline keeps it

  });
  useEffect(
    () => () => {
      cancelAnimationFrame(frame.current);
      clearTimeout(settle.current);
    },
    [],
  );

  // After the lanes grow or shrink, scroll so the spot that was under the
  // fingers (or the playhead, for + and - keys) stays where it was.
  useLayoutEffect(() => {
    const el = scrollRef.current!;
    const old = shownPx.current;
    shownPx.current = pxPerSecond;
    const z = zoom.current;
    if (z && Math.abs(z.px - pxPerSecond) < 1e-9) {
      el.scrollLeft = z.scroll;
      if (!zooming.current) zoom.current = null;
      return;
    }
    if (old === pxPerSecond) return;
    // Zoomed some other way (keys): keep the playhead put when it is on screen.
    const atPlayhead = HEADER_W + (playhead / TICKS_PER_SECOND) * old - el.scrollLeft;
    const anchor = atPlayhead >= HEADER_W && atPlayhead <= el.clientWidth ? atPlayhead : el.clientWidth / 2;
    el.scrollLeft = anchoredScroll(old, pxPerSecond, el.scrollLeft, anchor, HEADER_W);
  });

  // Every single-finger action in progress, so a second finger can stop
  // them all when a pinch begins.
  const aborts = useRef(new Set<AbortController>());
  /** Window listeners for one press, removed together on lift, cancel or pinch. */
  function press(onAbort?: () => void): AbortController {
    const ac = new AbortController();
    aborts.current.add(ac);
    ac.signal.addEventListener("abort", () => {
      aborts.current.delete(ac);
      onAbort?.();
    });
    return ac;
  }
  /** While true, the browser must not scroll: a clip is lifted or a pinch is on. */
  const lock = useRef(false);
  const lastTap = useRef<Tap | null>(null);

  useEffect(() => {
    const el = scrollRef.current!;
    const rel = (t: Touch) => ({ x: t.clientX - el.getBoundingClientRect().left, y: t.clientY });
    let pinch: Pinch | null = null;

    // Ctrl + wheel, and a trackpad's pinch (which browsers send as Ctrl +
    // wheel): zoom about the pointer. Not passive, so the page itself does
    // not zoom.
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      const live = zooming.current ? zoom.current : null;
      const cur = live?.px ?? shownPx.current;
      const scroll = live?.scroll ?? el.scrollLeft;
      const px = clampZoom(cur * wheelZoomFactor(e.deltaY, e.deltaMode));
      zoomTo(px, anchoredScroll(cur, px, scroll, e.clientX - el.getBoundingClientRect().left, HEADER_W));
      clearTimeout(settle.current);
      settle.current = window.setTimeout(endZoom, 200);
    };

    // Two fingers: pinch to zoom, slide to scroll.
    const onTouchStart = (e: TouchEvent) => {
      if (e.touches.length !== 2) return;
      for (const ac of [...aborts.current]) ac.abort();
      const [a, b] = [rel(e.touches[0]), rel(e.touches[1])];
      const live = zooming.current ? zoom.current : null;
      pinch = pinchStart(a, b, live?.px ?? shownPx.current, live?.scroll ?? el.scrollLeft, midpoint(a, b).x, HEADER_W);
      lock.current = true;
      if (e.cancelable) e.preventDefault();
    };
    const onTouchMove = (e: TouchEvent) => {
      if (pinch && e.touches.length >= 2) {
        const [a, b] = [rel(e.touches[0]), rel(e.touches[1])];
        const z = pinchMove(pinch, a, b, midpoint(a, b).x, HEADER_W);
        zoomTo(z.px, z.scrollLeft);
      }
      if (lock.current && e.cancelable) e.preventDefault();
    };
    const onTouchEnd = (e: TouchEvent) => {
      if (pinch && e.touches.length < 2) {
        pinch = null;
        endZoom();
      }
      if (e.touches.length === 0) lock.current = false;
    };
    // Holding a finger on the timeline lifts a clip; no text-selection menu.
    const onMenu = (e: Event) => {
      if ((e as PointerEvent).pointerType !== "mouse") e.preventDefault();
    };
    // Safari's own pinch events (iPhone, iPad).
    const noGesture = (e: Event) => e.preventDefault();

    el.addEventListener("wheel", onWheel, { passive: false });
    el.addEventListener("touchstart", onTouchStart, { passive: false });
    el.addEventListener("touchmove", onTouchMove, { passive: false });
    el.addEventListener("touchend", onTouchEnd);
    el.addEventListener("touchcancel", onTouchEnd);
    el.addEventListener("contextmenu", onMenu);
    el.addEventListener("gesturestart", noGesture);
    el.addEventListener("gesturechange", noGesture);
    return () => {
      el.removeEventListener("wheel", onWheel);
      el.removeEventListener("touchstart", onTouchStart);
      el.removeEventListener("touchmove", onTouchMove);
      el.removeEventListener("touchend", onTouchEnd);
      el.removeEventListener("touchcancel", onTouchEnd);
      el.removeEventListener("contextmenu", onMenu);
      el.removeEventListener("gesturestart", noGesture);
      el.removeEventListener("gesturechange", noGesture);
    };
  }, [zoomTo, endZoom]);

  const px = (t: Time) => (t / TICKS_PER_SECOND) * pxPerSecond;
  const toTime = (x: number) => Math.max(0, Math.round((x / pxPerSecond) * TICKS_PER_SECOND));
  const end = Math.max(timelineEnd(timeline), playhead) + 10 * TICKS_PER_SECOND;
  const width = px(end);

  /** x inside the scrolled lanes area, from a pointer event. */
  function laneX(clientX: number): number {
    const el = scrollRef.current!;
    return clientX - el.getBoundingClientRect().left + el.scrollLeft - HEADER_W;
  }

  /** The ruler: press and slide to scrub, with a mouse or a finger. */
  function scrub(e: React.PointerEvent) {
    const ac = press();
    const move = (ev: PointerEvent) => p.onSeek(toTime(laneX(ev.clientX)));
    move(e.nativeEvent);
    window.addEventListener("pointermove", move, { signal: ac.signal });
    window.addEventListener("pointerup", () => ac.abort(), { signal: ac.signal });
    window.addEventListener("pointercancel", () => ac.abort(), { signal: ac.signal });
  }

  /** An empty part of a lane. A mouse seeks and scrubs as on the ruler. A
   * finger seeks on a tap and leaves swipes to scroll the timeline; a double
   * tap fits the whole video on the screen. */
  function laneDown(e: React.PointerEvent) {
    if (e.pointerType === "mouse") {
      if (e.button !== 0) return;
      p.onSelect([]);
      scrub(e);
      return;
    }
    const x0 = e.clientX;
    const y0 = e.clientY;
    const ac = press();
    let moved = 0;
    window.addEventListener(
      "pointermove",
      (ev) => {
        if (ev.pointerId !== e.pointerId) return;
        moved = Math.max(moved, Math.hypot(ev.clientX - x0, ev.clientY - y0));
        if (moved >= SLOP) ac.abort();
      },
      { signal: ac.signal },
    );
    window.addEventListener(
      "pointerup",
      (ev) => {
        if (ev.pointerId !== e.pointerId) return;
        ac.abort();
        const tap = { at: ev.timeStamp, x: ev.clientX, y: ev.clientY };
        if (isDoubleTap(lastTap.current, tap)) {
          lastTap.current = null;
          fitAll();
          return;
        }
        lastTap.current = tap;
        p.onSelect([]);
        p.onSeek(toTime(laneX(ev.clientX)));
      },
      { signal: ac.signal },
    );
    window.addEventListener("pointercancel", () => ac.abort(), { signal: ac.signal });
  }

  /** Zoom so the whole video fits across the timeline. */
  function fitAll() {
    const el = scrollRef.current!;
    const seconds = Math.max(timelineEnd(timeline), TICKS_PER_SECOND) / TICKS_PER_SECOND;
    zoomTo(fitZoom(seconds, el.clientWidth - HEADER_W - 24), 0);
    endZoom();
  }

  // Stable, so clips (memoised) don't redraw every time the playhead moves.
  const onClipDown = useStableCallback((e: React.PointerEvent, mode: Drag["mode"], track: Track, clip: Clip) => startClipDrag(e, track, clip, mode));

  function startClipDrag(e: React.PointerEvent, track: Track, clip: Clip, mode: Drag["mode"]) {
    e.stopPropagation();
    if (e.button !== 0) return;
    const touch = e.pointerType !== "mouse";
    const additive = !touch && (e.shiftKey || e.ctrlKey || e.metaKey);
    const pick = () => {
      if (additive) {
        p.onSelect(selected.includes(clip.id) ? selected.filter((i) => i !== clip.id) : [...selected, clip.id]);
      } else if (!selected.includes(clip.id)) {
        p.onSelect([clip.id]);
      }
    };
    // A finger on a clip's middle may be the start of a swipe that scrolls
    // the timeline, so the clip is picked on lift and moves only after a
    // hold. A mouse, and a finger on a trim handle, pick and drag at once.
    const waitForHold = touch && mode === "move";
    if (!waitForHold) pick();
    if (track.locked && !waitForHold) return;

    const x0 = e.clientX;
    const y0 = e.clientY;
    let moved = false;
    let lifted = !waitForHold;
    let current: Drag = { clip: clip.id, mode, track: track.id, start: clip.start, duration: clip.duration };
    let hold = 0;
    const ac = press(() => {
      clearTimeout(hold);
      lock.current = false;
      setDrag(null);
    });
    if (touch && lifted) lock.current = true;
    if (waitForHold)
      hold = window.setTimeout(() => {
        pick();
        if (track.locked) return ac.abort();
        lifted = true;
        lock.current = true;
        navigator.vibrate?.(15);
        setDrag({ ...current });
      }, HOLD_MS);

    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      const dx = ev.clientX - x0;
      if (!lifted) {
        // Moved before the hold: a swipe. Leave it to the browser to scroll.
        if (Math.hypot(dx, ev.clientY - y0) >= SLOP) ac.abort();
        return;
      }
      if (!moved && Math.abs(dx) < 3) return;
      moved = true;
      const dt = Math.round((dx / pxPerSecond) * TICKS_PER_SECOND);
      if (mode === "move") {
        const start = dragStart(clip, dt, timeline, playhead, pxPerSecond);
        // Dragging onto another track of the same kind.
        const under = document.elementFromPoint(ev.clientX, ev.clientY)?.closest<HTMLElement>("[data-track]");
        const target = timeline.tracks.find((t) => t.id === under?.dataset.track);
        const trackId = target && target.kind === track.kind && !target.locked ? target.id : current.track;
        current = { ...current, track: trackId, start };
      } else if (mode === "start") {
        const start = trimStartTo(clip, dt, timeline, playhead, pxPerSecond);
        current = { ...current, start, duration: clipEnd(clip) - start };
      } else {
        const endT = trimEndTo(clip, dt, timeline, playhead, pxPerSecond);
        current = { ...current, duration: endT - clip.start };
      }
      setDrag(current);
    };
    const up = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      const wasLifted = lifted;
      ac.abort();
      if (!wasLifted) return pick(); // a tap
      if (!moved) return;
      if (mode === "move") {
        if (current.start !== clip.start || current.track !== track.id)
          p.onChange({ kind: "move", clip: clip.id, track: current.track, start: current.start });
      } else if (mode === "start") {
        if (current.start !== clip.start) p.onChange({ kind: "trim", clip: clip.id, edge: "start", to: current.start });
      } else if (current.duration !== clip.duration) {
        p.onChange({ kind: "trim", clip: clip.id, edge: "end", to: clip.start + current.duration });
      }
    };
    window.addEventListener("pointermove", move, { signal: ac.signal });
    window.addEventListener("pointerup", up, { signal: ac.signal });
    window.addEventListener("pointercancel", () => ac.abort(), { signal: ac.signal });
  }

  // Ruler ticks: pick a step that keeps labels about 80 px apart.
  const step = rulerStep(pxPerSecond);
  const ticksList: number[] = [];
  for (let s = 0; s * TICKS_PER_SECOND <= end; s += step) ticksList.push(s);

  return (
    <div className="timeline" ref={scrollRef}>
      <div className="timeline-inner" style={{ width: width + HEADER_W }}>
        <div className={(timeline.stickers?.length ?? 0) > 0 ? "ruler tall" : "ruler"} onPointerDown={scrub} data-testid="ruler">
          <div className="corner" />
          {ticksList.map((s) => (
            <div key={s} className="tick" style={{ left: HEADER_W + s * pxPerSecond }}>
              {formatClock(s * TICKS_PER_SECOND)}
            </div>
          ))}
        </div>
        {(timeline.stages?.length ?? 0) > 0 && (
          <div className="track track-stage">
            <div className="track-header" title="3D">
              <PersonIcon />
            </div>
            <div className="lane" onPointerDown={scrub}>
              {timeline.stages!.map((st) => (
                <button
                  key={st.id}
                  className="stage-mark"
                  style={{ left: px(st.start), width: Math.max(18, px(st.duration)) }}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={() => {
                    p.onSeek(st.start);
                    p.onPickStage?.(st.start);
                  }}
                  data-testid="stage-mark"
                >
                  3D
                </button>
              ))}
            </div>
          </div>
        )}
        {timeline.tracks.map((track) => (
          <div key={track.id} className={`track track-${track.kind}`}>
            <div className="track-header" title={track.name}>
              {track.kind === "video" ? <FilmIcon /> : <MusicIcon />}
            </div>
            <div
              className="lane"
              data-track={track.id}
              onPointerDown={laneDown}
            >
              {track.clips.map((clip) => {
                const d = drag?.clip === clip.id ? drag : null;
                // Moving to another track: a ghost shows there. The clip stays
                // in the page, hidden, so the finger that holds it keeps
                // sending its moves here.
                const away = !!d && d.track !== track.id;
                return (
                  <ClipView
                    key={clip.id}
                    clip={clip}
                    asset={timeline.assets[clip.asset]}
                    kind={track.kind}
                    name={clipName(timeline, clip.asset)}
                    pxPerSecond={pxPerSecond}
                    viewLeft={view.left}
                    viewWidth={view.width}
                    left={px(d ? d.start : clip.start)}
                    width={px(d ? d.duration : clip.duration)}
                    selected={selected.includes(clip.id)}
                    dragging={!!d}
                    away={away}
                    track={track}
                    onDown={onClipDown}
                  />
                );
              })}
              {track.kind === "video" &&
                !drag &&
                joins(track).map((j) => (
                  <JoinChip
                    key={j.into.id}
                    join={j}
                    px={px}
                    open={openJoin === j.into.id}
                    onOpen={(o) => setOpenJoin(o ? j.into.id : null)}
                    onSet={(x, everywhere) => {
                      setOpenJoin(null);
                      p.onTransition?.(j.into.id, x, everywhere);
                    }}
                  />
                ))}
              {drag && drag.track === track.id && !track.clips.some((c) => c.id === drag.clip) && (
                <div className="clip clip-ghost" style={{ left: px(drag.start), width: px(drag.duration) }} />
              )}
            </div>
          </div>
        ))}
        {titleRows(timeline.titles ?? []).map(({ title: x, row, rows }) => (
          <button
            key={x.id}
            className={`title-mark title-mark-${x.look}${rows > 1 ? " title-mark-half" : ""}`}
            style={{ left: HEADER_W + px(x.start), width: Math.max(14, px(x.duration)), top: rows > 1 ? 2 + row * 11 : undefined }}
            onPointerDown={(e) => e.stopPropagation()}
            onClick={() => p.onSeek(x.start)}
            title={x.text}
            data-testid="title-mark"
          >
            <span dir="auto">{x.text}</span>
          </button>
        ))}
        {(timeline.stickers ?? []).map((x) => (
          <button
            key={x.id}
            className="sticker-mark"
            style={{ left: HEADER_W + px(x.start), width: Math.max(18, px(x.duration)) }}
            onPointerDown={(e) => e.stopPropagation()}
            onClick={() => p.onPickSticker?.(x.id, x.start)}
            data-testid="sticker-mark"
          >
            <img src={stickerUrl(x.emoji)} alt="" draggable={false} />
          </button>
        ))}
        {(timeline.markers ?? []).map((m) => (
          <MarkerFlag key={m.id} marker={m} left={HEADER_W + px(m.at)} onSeek={p.onSeek} onRun={p.onRun} />
        ))}
        {p.marks?.map(([a, b], i) => (
          <div key={i} className="cut-mark" style={{ left: HEADER_W + px(a), width: Math.max(2, px(b - a)) }} />
        ))}
        <div className="playhead" style={{ left: HEADER_W + px(playhead) }} />
      </div>
    </div>
  );
}

const ClipView = memo(function ClipView(props: {
  clip: Clip;
  track: Track;
  asset: Asset | undefined;
  kind: Track["kind"];
  name: string;
  left: number;
  width: number;
  pxPerSecond: number;
  viewLeft: number;
  viewWidth: number;
  selected: boolean;
  dragging: boolean;
  away?: boolean;
  onDown: (e: React.PointerEvent, mode: Drag["mode"], track: Track, clip: Clip) => void;
}) {
  const { asset, kind } = props;
  const isVideo = kind === "video" && asset?.kind !== "audio";
  const thumbs = useThumbs(isVideo ? asset?.path : undefined, asset?.duration ?? 0);
  const wave = useWaveform(asset?.hasAudio ? asset.path : undefined, asset?.audio);
  const cls = ["clip", props.selected && "selected", props.dragging && "dragging", (thumbs || wave) && "has-media"]
    .filter(Boolean)
    .join(" ");
  return (
    <div
      className={cls}
      style={{ left: props.left, width: Math.max(2, props.width), visibility: props.away ? "hidden" : undefined }}
      data-clip-id={props.clip.id}
      onPointerDown={(e) => props.onDown(e, "move", props.track, props.clip)}
      title={props.name}
    >
      <ClipPicture {...props} thumbs={thumbs} wave={wave} isVideo={isVideo} />
      <div className="handle handle-start" onPointerDown={(e) => props.onDown(e, "start", props.track, props.clip)} />
      <span className="clip-name">{props.name}</span>
      {props.clip.speed && props.clip.speed !== 1 ? <span className="clip-speed">{speedLabel(props.clip.speed)}</span> : null}
      {keySpots(props.clip).map((f, i) => (
        <span key={i} className="clip-key" style={{ left: `${f * 100}%` }} data-testid="clip-key" />
      ))}
      <div className="handle handle-end" onPointerDown={(e) => props.onDown(e, "end", props.track, props.clip)} />
    </div>
  );
});

/** Thumbnails along a video clip and the shape of its sound, drawn for the visible part only. */
function ClipPicture(props: {
  clip: Clip;
  left: number;
  width: number;
  pxPerSecond: number;
  viewLeft: number;
  viewWidth: number;
  thumbs: Thumbs | null;
  wave: Uint8Array | null;
  isVideo: boolean;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  const { clip, thumbs, wave, isVideo, pxPerSecond } = props;
  // A margin either side so short scrolls don't show blank edges.
  const span = visibleSpan(props.left, props.width, props.viewLeft - 300, props.viewWidth + 600);
  const from = span ? Math.floor(span[0]) : 0;
  const to = span ? Math.ceil(span[1]) : 0;

  useLayoutEffect(() => {
    const canvas = ref.current;
    if (!canvas || to <= from) return;
    const dpr = window.devicePixelRatio || 1;
    const cssH = canvas.parentElement!.clientHeight;
    canvas.width = Math.round((to - from) * dpr);
    canvas.height = Math.round(cssH * dpr);
    const g = canvas.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, -from * dpr, 0);
    g.clearRect(from, 0, to - from, cssH);
    const sourceAt = (x: number) => clip.sourceIn + (x / pxPerSecond) * TICKS_PER_SECOND * (clip.speed ?? 1);

    if (isVideo && thumbs && thumbs.frames.length) {
      const f0 = thumbs.frames[0];
      const tileW = Math.max(8, (f0.width / f0.height) * cssH);
      // Tiles sit on a fixed grid so they don't slide while scrolling.
      const scratch = new OffscreenCanvas(f0.width, f0.height);
      const sg = scratch.getContext("2d")!;
      for (let x = Math.floor(from / tileW) * tileW; x < to; x += tileW) {
        const frame = thumbs.frames[thumbIndex(sourceAt(x + tileW / 2), thumbs.interval, thumbs.frames.length)];
        sg.putImageData(frame, 0, 0);
        g.drawImage(scratch, x, 0, tileW, cssH);
      }
    }
    if (wave && wave.length) {
      // Audio clips get a full-height wave; video clips a strip along the bottom.
      const h = isVideo ? Math.min(18, cssH / 3) : cssH - 8;
      const mid = isVideo ? cssH - h : cssH / 2;
      g.fillStyle = isVideo ? "rgb(0 0 0 / 0.45)" : "rgb(255 255 255 / 0.18)";
      if (isVideo) g.fillRect(from, cssH - h, to - from, h);
      g.fillStyle = isVideo ? "rgb(255 255 255 / 0.85)" : "rgb(255 255 255 / 0.75)";
      for (let x = from; x < to; x += 3) {
        const p = Math.min(1, peakBetween(wave, WAVE_PER_SECOND, sourceAt(x), sourceAt(x + 3)) * clip.volume);
        // Square root so quiet speech is still visible.
        const bar = Math.max(1, Math.sqrt(p) * h);
        if (isVideo) g.fillRect(x, cssH - bar, 2, bar);
        else g.fillRect(x, mid - bar / 2, 2, bar);
      }
    }
  }, [from, to, thumbs, wave, isVideo, clip.sourceIn, clip.speed, clip.volume, pxPerSecond]);

  if (!span || (!thumbs && !wave)) return null;
  return <canvas ref={ref} className="clip-picture" style={{ left: from, width: to - from }} />;
}

/** Title flags share the ruler: overlapping ones go on a second, thinner row. */
function titleRows(titles: Title[]): { title: Title; row: number; rows: number }[] {
  const ends = [0, 0];
  const placed = titles.map((title) => {
    const row = title.start >= ends[0] ? 0 : 1;
    ends[row] = Math.max(ends[row], title.start + title.duration);
    return { title, row };
  });
  const rows = placed.some((p) => p.row > 0) ? 2 : 1;
  return placed.map((p) => ({ ...p, rows }));
}

const TR_NAMES = {
  fade: "trFade",
  dip: "trDip",
  flash: "trFlash",
  zoomPunch: "trZoomPunch",
  shake: "trShake",
  spin: "trSpin",
  whipPan: "trWhipPan",
  glitch: "trGlitch",
} as const satisfies Record<TransitionKind, Key>;
/** Meme transitions: a cut with an effect over it. */
const FUN: TransitionKind[] = ["flash", "zoomPunch", "shake", "whipPan", "spin", "glitch"];

/** The little diamond where one clip meets the next: shows the transition
 * (if any) and opens a choice of Cut, Fade or Dip to black. */
function JoinChip(props: {
  join: Join;
  px: (t: Time) => number;
  open: boolean;
  onOpen: (open: boolean) => void;
  onSet: (x: Transition | null, everywhere: boolean) => void;
}) {
  const t = useT();
  const { join, px } = props;
  const x = join.into.transition ?? null;
  const [length, setLength] = useState<number>(x ? x.duration / TICKS_PER_SECOND : 0.6);
  const box = useRef<HTMLDivElement>(null);
  useDismiss(props.open, box, () => props.onOpen(false));
  const make = (kind: Transition["kind"] | null, seconds = length): Transition | null =>
    kind ? { kind, duration: Math.round(seconds * TICKS_PER_SECOND) } : null;
  const at = px(join.at);
  const span = x ? px(shownLength(join, x)) : 0;
  return (
    <div className="join" ref={box} style={{ left: at }} onPointerDown={(e) => e.stopPropagation()}>
      {x && <div className={`join-span join-${x.kind}`} style={{ left: -span / 2, width: span }} />}
      <button
        className={x ? "join-chip has" : "join-chip"}
        onClick={() => props.onOpen(!props.open)}
        title={x ? t(TR_NAMES[x.kind]) : t("trHint")}
        aria-expanded={props.open}
        data-testid="join"
        data-join={join.into.id}
      >
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M6 1 11 6 6 11 1 6Z" fill={x ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.5" />
        </svg>
      </button>
      {props.open && (
        <div className="join-pop" style={{ left: Math.max(-150, 8 - at) }} role="dialog" aria-label={t("trTitle")} data-testid="join-pop">
          <div className="field-label">{t("trTitle")}</div>
          <div className="chips">
            {([null, "fade", "dip"] as const).map((k) => (
              <button
                key={k ?? "cut"}
                className={(x?.kind ?? null) === k ? "chip on" : "chip"}
                onClick={() => props.onSet(make(k), false)}
                data-transition={k ?? "cut"}
              >
                {t(k ? TR_NAMES[k] : "trCut")}
              </button>
            ))}
          </div>
          <div className="field-label">{t("trFun")}</div>
          <div className="chips">
            {FUN.map((k) => (
              <button
                key={k}
                className={x?.kind === k ? "chip on" : "chip"}
                onClick={() => props.onSet(make(k, Math.min(length, 0.5)), false)}
                data-transition={k}
              >
                {t(TR_NAMES[k])}
              </button>
            ))}
          </div>
          <div className="field-label">{t("trLength")}</div>
          <div className="chips">
            {LENGTHS.map((l) => (
              <button
                key={l.id}
                className={Math.abs(length - l.seconds) < 0.01 ? "chip on" : "chip"}
                onClick={() => {
                  setLength(l.seconds);
                  if (x) props.onSet(make(x.kind, l.seconds), false);
                }}
                data-length={l.id}
              >
                {t(`tr_${l.id}` as Parameters<typeof t>[0])}
              </button>
            ))}
          </div>
          <button className="ghost" onClick={() => props.onSet(make(x?.kind ?? "fade"), true)} data-testid="join-all">
            {t(x ? "trAllSame" : "trAllFade")}
          </button>
        </div>
      )}
    </div>
  );
}

/** A marker on the ruler: click to go there; the note and Remove are in a small box. */
function MarkerFlag(p: { marker: Marker; left: number; onSeek: (t: Time) => void; onRun?: (c: Command) => void }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const [note, setNote] = useState(p.marker.label);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => setNote(p.marker.label), [p.marker.label]);
  useDismiss(open, box, () => setOpen(false));
  const save = () => {
    if (note !== p.marker.label) p.onRun?.({ command: "editMarker", marker: { ...p.marker, label: note.trim() } });
  };
  return (
    <div className="marker" style={{ left: p.left }} ref={box} onPointerDown={(e) => e.stopPropagation()}>
      <button
        className="marker-flag"
        onClick={() => {
          p.onSeek(p.marker.at);
          setOpen((o) => !o);
        }}
        title={p.marker.label || t("marker")}
        aria-label={p.marker.label || t("marker")}
        data-testid="marker"
      />
      {open && (
        <div className="marker-pop" role="dialog">
          <input
            value={note}
            dir="auto"
            placeholder={t("markerNote")}
            onChange={(e) => setNote(e.target.value)}
            onBlur={save}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                save();
                setOpen(false);
              }
              if (e.key === "Escape") setOpen(false);
            }}
            autoFocus
            data-testid="marker-note"
          />
          <button className="ghost" onClick={() => p.onRun?.({ command: "removeMarker", id: p.marker.id })} data-testid="marker-remove">
            {t("markerRemove")}
          </button>
        </div>
      )}
    </div>
  );
}

/** A clip's name on the timeline: its file's, or a group's own name. */
function clipName(tl: TimelineDoc, asset: string): string {
  const g = groupOf(tl.assets[asset]);
  if (g) return tl.groups?.[g]?.name ?? g;
  return fileName(tl.assets[asset]?.path ?? asset);
}
