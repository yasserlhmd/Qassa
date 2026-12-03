import { useRef, useState } from "react";
import type { Clip, Id, Timeline as TimelineDoc, Time, Track } from "../types";
import { TICKS_PER_SECOND, clipEnd, fileName, formatTime, timelineEnd } from "../types";
import { dragStart, rulerStep, trimEndTo, trimStartTo } from "../timelineMath";

export type ClipChange =
  | { kind: "move"; clip: Id; track: Id; start: Time }
  | { kind: "trim"; clip: Id; edge: "start" | "end"; to: Time };

interface Props {
  timeline: TimelineDoc;
  playhead: Time;
  selected: Id[];
  pxPerSecond: number;
  onSeek: (t: Time) => void;
  onSelect: (ids: Id[]) => void;
  onChange: (change: ClipChange) => void;
}

const HEADER_W = 112;

/** A clip being dragged: what it would look like if dropped now. */
interface Drag {
  clip: Id;
  mode: "move" | "start" | "end";
  track: Id;
  start: Time;
  duration: Time;
}

export function Timeline(p: Props) {
  const { timeline, playhead, selected, pxPerSecond } = p;
  const scrollRef = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<Drag | null>(null);

  const px = (t: Time) => (t / TICKS_PER_SECOND) * pxPerSecond;
  const toTime = (x: number) => Math.max(0, Math.round((x / pxPerSecond) * TICKS_PER_SECOND));
  const end = Math.max(timelineEnd(timeline), playhead) + 10 * TICKS_PER_SECOND;
  const width = px(end);

  /** x inside the scrolled lanes area, from a pointer event. */
  function laneX(clientX: number): number {
    const el = scrollRef.current!;
    return clientX - el.getBoundingClientRect().left + el.scrollLeft - HEADER_W;
  }

  function seekFromPointer(e: React.PointerEvent) {
    const move = (ev: PointerEvent) => p.onSeek(toTime(laneX(ev.clientX)));
    move(e.nativeEvent);
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function startClipDrag(e: React.PointerEvent, track: Track, clip: Clip, mode: Drag["mode"]) {
    e.stopPropagation();
    if (e.button !== 0) return;
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    if (additive) {
      p.onSelect(selected.includes(clip.id) ? selected.filter((i) => i !== clip.id) : [...selected, clip.id]);
    } else if (!selected.includes(clip.id)) {
      p.onSelect([clip.id]);
    }
    if (track.locked) return;

    const x0 = e.clientX;
    let moved = false;
    let current: Drag = { clip: clip.id, mode, track: track.id, start: clip.start, duration: clip.duration };

    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - x0;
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
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      setDrag(null);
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
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  // Ruler ticks: pick a step that keeps labels about 80 px apart.
  const step = rulerStep(pxPerSecond);
  const ticksList: number[] = [];
  for (let s = 0; s * TICKS_PER_SECOND <= end; s += step) ticksList.push(s);

  return (
    <div className="timeline" ref={scrollRef}>
      <div className="timeline-inner" style={{ width: width + HEADER_W }}>
        <div className="ruler" onPointerDown={seekFromPointer}>
          <div className="corner">{formatTime(playhead, timeline.settings)}</div>
          {ticksList.map((s) => (
            <div key={s} className="tick" style={{ left: HEADER_W + s * pxPerSecond }}>
              {formatTime(s * TICKS_PER_SECOND).slice(0, 5)}
            </div>
          ))}
        </div>
        {timeline.tracks.map((track) => (
          <div key={track.id} className={`track track-${track.kind}`}>
            <div className="track-header">
              <span>{track.name}</span>
              {track.locked && <span title="Locked">🔒</span>}
            </div>
            <div
              className="lane"
              data-track={track.id}
              onPointerDown={(e) => {
                p.onSelect([]);
                seekFromPointer(e);
              }}
            >
              {track.clips.map((clip) => {
                const d = drag?.clip === clip.id ? drag : null;
                if (d && d.track !== track.id) return null;
                return (
                  <ClipView
                    key={clip.id}
                    clip={clip}
                    name={fileName(timeline.assets[clip.asset]?.path ?? clip.asset)}
                    left={px(d ? d.start : clip.start)}
                    width={px(d ? d.duration : clip.duration)}
                    selected={selected.includes(clip.id)}
                    dragging={!!d}
                    onDown={(e, mode) => startClipDrag(e, track, clip, mode)}
                  />
                );
              })}
              {drag && drag.track === track.id && !track.clips.some((c) => c.id === drag.clip) && (
                <div className="clip clip-ghost" style={{ left: px(drag.start), width: px(drag.duration) }} />
              )}
            </div>
          </div>
        ))}
        <div className="playhead" style={{ left: HEADER_W + px(playhead) }} />
      </div>
    </div>
  );
}

function ClipView(props: {
  clip: Clip;
  name: string;
  left: number;
  width: number;
  selected: boolean;
  dragging: boolean;
  onDown: (e: React.PointerEvent, mode: Drag["mode"]) => void;
}) {
  const cls = ["clip", props.selected && "selected", props.dragging && "dragging"].filter(Boolean).join(" ");
  return (
    <div
      className={cls}
      style={{ left: props.left, width: Math.max(2, props.width) }}
      onPointerDown={(e) => props.onDown(e, "move")}
      title={props.name}
    >
      <div className="handle handle-start" onPointerDown={(e) => props.onDown(e, "start")} />
      <span className="clip-name">{props.name}</span>
      <div className="handle handle-end" onPointerDown={(e) => props.onDown(e, "end")} />
    </div>
  );
}
