//! Moving a whole part of the video, as in a story outline: the span
//! `from..to` is lifted out of the chosen tracks and put back at `at`, with
//! everything between sliding over to make room. Nothing is lost or
//! overlapped, so the video keeps its length.

use crate::model::{Clip, Id, Timeline};
use crate::ops::{EditError, EditResult, Op};
use crate::time::Time;

/// Ops that move `from..to` to `at` on `tracks` (all unlocked tracks when empty).
pub(crate) fn move_span_ops(tl: &Timeline, from: Time, to: Time, at: Time, tracks: &[Id]) -> EditResult<Vec<Op>> {
    if to <= from {
        return Err(EditError::Invalid("the part to move is empty".into()));
    }
    if at >= from && at <= to {
        return Ok(Vec::new());
    }
    for t in tracks {
        if tl.track(t).is_none() {
            return Err(EditError::UnknownTrack(t.clone()));
        }
    }
    let chosen = |id: &Id| tracks.is_empty() || tracks.contains(id);
    let len = to - from;
    // Where a point in time ends up after the move.
    let shift = |t: Time| -> Time {
        if at < from {
            if t >= at && t < from {
                t + len
            } else if t >= from && t < to {
                t - (from - at)
            } else {
                t
            }
        } else if t >= to && t < at {
            t - len
        } else if t >= from && t < to {
            t + (at - to)
        } else {
            t
        }
    };
    let cuts = [from, to, at];
    let mut ops = Vec::new();
    let mut inserts = Vec::new();
    let mut n = 0usize;
    for track in tl.tracks.iter().filter(|t| !t.locked && chosen(&t.id)) {
        for clip in &track.clips {
            // Cut the clip where the moved part begins and ends and where it lands.
            let mut points: Vec<Time> = cuts.iter().copied().filter(|&p| p > clip.start && p < clip.end()).collect();
            points.sort();
            points.dedup();
            let mut pieces: Vec<Clip> = Vec::new();
            let mut start = clip.start;
            for p in points.iter().copied().chain(std::iter::once(clip.end())) {
                let offset = start - clip.start;
                let id = if pieces.is_empty() {
                    clip.id.clone()
                } else {
                    loop {
                        n += 1;
                        let candidate = Id(format!("{}.m{n}", clip.id));
                        if tl.find_clip(&candidate).is_none() {
                            break candidate;
                        }
                    }
                };
                pieces.push(Clip {
                    id,
                    start,
                    source_in: clip.source_in + clip.scaled(offset),
                    duration: p - start,
                    transition: if start == clip.start { clip.transition.clone() } else { None },
                    ..clip.clone()
                });
                start = p;
            }
            let moved: Vec<Clip> = pieces.into_iter().map(|c| Clip { start: shift(c.start), ..c }).collect();
            if moved.len() == 1 && moved[0].start == clip.start {
                continue;
            }
            // Take everything out first, then put it back, so no step overlaps.
            ops.push(Op::RemoveClip { clip: clip.id.clone() });
            inserts.extend(moved.into_iter().map(|c| Op::InsertClip { track: track.id.clone(), clip: c }));
        }
    }
    ops.extend(inserts);
    Ok(ops)
}
