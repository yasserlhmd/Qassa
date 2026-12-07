//! Grouping clips into one nested clip, and opening a group back out.
use crate::{Engine, EngineError, EngineResult};
use qassa_timeline::{group_path, Asset, AssetKind, Clip, Group, Id, Op, Time, Track, TrackKind};

impl Engine {
    /// Folds `clips` (on any tracks) into one nested clip where the first
    /// of them started, on the top track among them. Returns the new clip.
    pub fn group_clips(&mut self, clips: &[Id], name: &str) -> EngineResult<Id> {
        let tl = self.timeline().clone();
        let mut picked: Vec<(usize, &Clip)> = Vec::new();
        for id in clips {
            let (ti, ci) = tl.find_clip(id).ok_or_else(|| EngineError::Invalid(format!("unknown clip {id}")))?;
            if tl.tracks[ti].locked {
                return Err(EngineError::Invalid("a clip to group is on a locked track".into()));
            }
            picked.push((ti, &tl.tracks[ti].clips[ci]));
        }
        if picked.is_empty() {
            return Err(EngineError::Invalid("pick the clips to group".into()));
        }
        let start = picked.iter().map(|(_, c)| c.start).min().expect("not empty");
        let end = picked.iter().map(|(_, c)| c.end()).max().expect("not empty");
        let mut rows: Vec<usize> = picked.iter().map(|(ti, _)| *ti).collect();
        rows.sort_unstable();
        rows.dedup();
        let mut tracks = Vec::new();
        for &ti in &rows {
            let src = &tl.tracks[ti];
            let mut t = Track { id: self.new_id("track"), clips: Vec::new(), ..src.clone() };
            t.locked = false;
            let mut inner: Vec<Clip> = picked.iter().filter(|(i, _)| *i == ti).map(|(_, c)| Clip { start: c.start - start, ..(*c).clone() }).collect();
            inner.sort_by_key(|c| c.start);
            if let Some(first) = inner.first_mut() {
                // Nothing to cross from at the group's start.
                first.transition = None;
            }
            t.clips = inner;
            tracks.push(t);
        }
        let video = rows.iter().find(|&&ti| tl.tracks[ti].kind == TrackKind::Video).copied();
        let target = video.unwrap_or(rows[0]);
        let gid = self.new_id("group");
        let aid = self.new_id("asset");
        let cid = self.new_id("clip");
        let asset = Asset {
            id: aid.clone(),
            kind: if video.is_some() { AssetKind::Video } else { AssetKind::Audio },
            path: group_path(&gid),
            duration: end - start,
            width: tl.settings.width,
            height: tl.settings.height,
            has_audio: false,
            audio: Default::default(),
        };
        let name = if name.trim().is_empty() { format!("Group {}", tl.groups.len() + 1) } else { name.trim().to_owned() };
        let mut ops: Vec<Op> = picked.iter().map(|(_, c)| Op::RemoveClip { clip: c.id.clone() }).collect();
        ops.push(Op::AddAsset { asset });
        ops.push(Op::SetGroup { id: gid, group: Some(Group { name, tracks }) });
        ops.push(Op::InsertClip { track: tl.tracks[target].id.clone(), clip: Clip::new(cid.clone(), aid, start, Time::ZERO, end - start) });
        self.apply_ops("Group clips", ops)?;
        Ok(cid)
    }

    /// Opens a nested clip back out: its clips go back on the timeline where
    /// they play, cut to the part the clip showed, on free tracks (new ones
    /// when needed). Returns the clips put back.
    pub fn ungroup(&mut self, clip: &Id) -> EngineResult<Vec<Id>> {
        let tl = self.timeline().clone();
        let (ti, ci) = tl.find_clip(clip).ok_or_else(|| EngineError::Invalid(format!("unknown clip {clip}")))?;
        let c = tl.tracks[ti].clips[ci].clone();
        let gid = tl.assets.get(&c.asset).and_then(|a| a.group_id()).ok_or_else(|| EngineError::Invalid("this clip is not a group".into()))?;
        let group = tl.groups.get(&gid).cloned().ok_or_else(|| EngineError::Invalid("the group's clips are missing".into()))?;
        let mut scratch = tl.clone();
        let mut ops = vec![Op::RemoveClip { clip: c.id.clone() }];
        ops[0].clone().apply(&mut scratch)?;
        let (lo, hi) = (c.source_in, c.source_in + c.duration);
        let mut made = Vec::new();
        for gt in &group.tracks {
            let mut clips: Vec<Clip> = Vec::new();
            for inner in &gt.clips {
                let a = inner.start.max(lo);
                let b = inner.end().min(hi);
                if a >= b {
                    continue;
                }
                clips.push(Clip {
                    id: self.new_id("clip"),
                    start: c.start + (a - lo),
                    source_in: inner.source_in + inner.scaled(a - inner.start),
                    duration: b - a,
                    volume: inner.volume * c.volume,
                    ..inner.clone()
                });
            }
            if clips.is_empty() {
                continue;
            }
            // The first track of the right kind with room for all of them,
            // the group's own track first.
            let free = |t: &Track| t.kind == gt.kind && !t.locked && clips.iter().all(|n| t.clips.iter().all(|o| o.end() <= n.start || n.end() <= o.start));
            let home = scratch.tracks.get(ti).filter(|t| free(t)).map(|t| t.id.clone());
            let track = match home.or_else(|| scratch.tracks.iter().find(|t| free(t)).map(|t| t.id.clone())) {
                Some(id) => id,
                None => {
                    let t = Track { id: self.new_id("track"), clips: Vec::new(), locked: false, ..gt.clone() };
                    let index = if gt.kind == TrackKind::Video { ti.min(scratch.tracks.len()) } else { scratch.tracks.len() };
                    let op = Op::AddTrack { index, track: t.clone() };
                    op.clone().apply(&mut scratch)?;
                    ops.push(op);
                    t.id
                }
            };
            for n in clips {
                made.push(n.id.clone());
                let op = Op::InsertClip { track: track.clone(), clip: n };
                op.clone().apply(&mut scratch)?;
                ops.push(op);
            }
        }
        self.apply_ops("Ungroup", ops)?;
        Ok(made)
    }
}
