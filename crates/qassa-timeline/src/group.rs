//! Nested clips ("groups", compound clips): several clips folded into one
//! clip that moves, trims, fades, colours and turns as one. The clips live
//! on inside the group with their own tracks; the group shows on the
//! timeline as a clip of a stand-in file whose path is `group:<id>`.
use crate::{Asset, Clip, Id, Time, Timeline, Track, TrackKind};
use serde::{Deserialize, Serialize};

/// How deep groups may sit inside groups.
pub const MAX_DEPTH: usize = 4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub name: String,
    /// Its own tracks, top first like the timeline's; times start at 0.
    pub tracks: Vec<Track>,
}

impl Group {
    pub fn length(&self) -> Time {
        self.tracks.iter().map(Track::end).max().unwrap_or(Time::ZERO)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.tracks.is_empty() || self.tracks.iter().all(|t| t.clips.is_empty()) {
            return Err("a group needs at least one clip".into());
        }
        if self.name.chars().count() > 80 {
            return Err("a group's name can have at most 80 letters".into());
        }
        Ok(())
    }
}

/// The stand-in file path for group `id`.
pub fn group_path(id: &Id) -> String {
    format!("group:{}", id.0)
}

impl Asset {
    /// The group this stand-in file stands for, if it is one.
    pub fn group_id(&self) -> Option<Id> {
        self.path.strip_prefix("group:").map(|s| Id(s.to_owned()))
    }
}

/// The clips of `c` (a clip of a group) as they sound on the timeline:
/// each one cut to the part of the group the clip shows and moved to where
/// it plays. Groups play at their own speed only.
fn unfold(tl: &Timeline, c: &Clip, group: &Group, muted: bool) -> Vec<(Track, Vec<Clip>)> {
    let (lo, hi) = (c.source_in, c.source_in + c.duration);
    group
        .tracks
        .iter()
        .map(|gt| {
            let clips = gt
                .clips
                .iter()
                .filter_map(|inner| {
                    let a = inner.start.max(lo);
                    let b = inner.end().min(hi);
                    (a < b).then(|| Clip {
                        id: Id(format!("{}~{}", c.id.0, inner.id.0)),
                        start: c.start + (a - lo),
                        source_in: inner.source_in + inner.scaled(a - inner.start),
                        duration: b - a,
                        volume: inner.volume * c.volume,
                        ..inner.clone()
                    })
                })
                .filter(|x| tl.assets.contains_key(&x.asset))
                .collect();
            let mut t = Track { clips: Vec::new(), ..gt.clone() };
            t.muted = t.muted || muted;
            (t, clips)
        })
        .collect()
}

/// The timeline with every group clip opened out into its clips on extra
/// tracks at the bottom, for playing sound (pictures are drawn from the
/// group itself, so its look and motion apply to the whole).
pub fn unfold_groups(tl: &Timeline) -> Timeline {
    let mut out = tl.clone();
    for _ in 0..MAX_DEPTH {
        let mut extra: Vec<Track> = Vec::new();
        let mut found = false;
        for track in out.tracks.iter_mut() {
            let mut kept = Vec::with_capacity(track.clips.len());
            for c in std::mem::take(&mut track.clips) {
                let group = tl.assets.get(&c.asset).and_then(|a| a.group_id()).and_then(|g| tl.groups.get(&g));
                match group {
                    Some(g) => {
                        found = true;
                        for (mut t, clips) in unfold(tl, &c, g, track.muted) {
                            t.id = Id(format!("{}~{}", c.id.0, t.id.0));
                            // On a sound track every file with sound plays.
                            t.kind = TrackKind::Audio;
                            t.clips = clips;
                            extra.push(t);
                        }
                    }
                    None => kept.push(c),
                }
            }
            track.clips = kept;
        }
        out.tracks.extend(extra.into_iter().filter(|t| !t.clips.is_empty()));
        if !found {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AssetKind;

    fn asset(id: &str, path: &str, secs: f64) -> Asset {
        Asset {
            id: id.into(),
            kind: AssetKind::Video,
            path: path.into(),
            duration: Time::from_seconds(secs),
            width: 1920,
            height: 1080,
            has_audio: true,
            audio: Default::default(),
        }
    }

    #[test]
    fn group_clips_open_out_for_sound_cut_to_what_shows() {
        let s = Time::from_seconds;
        let mut tl = Timeline::default();
        tl.assets.insert("v".into(), asset("v", "/v.mp4", 20.0));
        let mut gt = Track::new("gt", TrackKind::Video);
        gt.clips.push(Clip::new("in1", "v", s(0.0), s(5.0), s(4.0)));
        gt.clips.push(Clip::new("in2", "v", s(4.0), s(0.0), s(4.0)));
        tl.groups.insert("g".into(), Group { name: "Intro".into(), tracks: vec![gt] });
        tl.assets.insert("ga".into(), asset("ga", &group_path(&"g".into()), 8.0));
        let mut main = Track::new("main", TrackKind::Video);
        // Shows group time 2 s to 6 s at timeline 10 s.
        main.clips.push(Clip { volume: 0.5, ..Clip::new("gc", "ga", s(10.0), s(2.0), s(4.0)) });
        tl.tracks.push(main);
        let open = unfold_groups(&tl);
        assert!(open.tracks[0].clips.is_empty(), "the group clip itself makes no sound");
        let clips: Vec<&Clip> = open.tracks[1..].iter().flat_map(|t| &t.clips).collect();
        assert_eq!(clips.len(), 2);
        let a = clips.iter().find(|c| c.id.0.ends_with("in1")).unwrap();
        assert_eq!((a.start, a.source_in, a.duration), (s(10.0), s(7.0), s(2.0)));
        assert!((a.volume - 0.5).abs() < 1e-6);
        let b = clips.iter().find(|c| c.id.0.ends_with("in2")).unwrap();
        assert_eq!((b.start, b.source_in, b.duration), (s(12.0), s(0.0), s(2.0)));
        assert_eq!(open.tracks[1].kind, TrackKind::Audio);
    }
}
