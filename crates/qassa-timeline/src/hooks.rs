//! Try two hooks: versions of one video that differ only in their first
//! couple of seconds (another hook title, another opening clip), so the
//! creator can post both and keep the one that holds people. Everything
//! after the opening is the same in every version.
//!
//! The versions are made for export only: the project itself never changes.

use crate::graphics::{Title, TitleLook, TitleMotion};
use crate::model::{Asset, AssetKind, Clip, Id, Timeline, Track, TrackKind};
use crate::time::Time;

/// How long the opening clip covers the start.
pub const OPENING_SECONDS: f64 = 2.0;
/// How long an added hook title stays, when the video had none.
pub const HOOK_TITLE_SECONDS: f64 = 3.0;
/// The most versions made in one export.
pub const MAX_TRIES: usize = 4;

/// "A", "B", "C"… for the `i`th version.
pub fn hook_letter(i: usize) -> char {
    (b'A' + (i.min(25)) as u8) as char
}

/// "Hook A": the mark in the version's file name.
pub fn hook_tag(i: usize) -> String {
    format!("Hook {}", hook_letter(i))
}

/// The video's hook: the first hook-look title that starts in the opening,
/// else the first title of any look that starts in the first second.
pub fn current_hook(tl: &Timeline) -> Option<&Title> {
    let opening = Time::from_seconds(OPENING_SECONDS);
    tl.titles
        .iter()
        .filter(|t| t.look == TitleLook::Hook && t.start < opening)
        .min_by_key(|t| t.start)
        .or_else(|| tl.titles.iter().filter(|t| t.start < Time::from_seconds(1.0)).min_by_key(|t| t.start))
}

fn free_id(taken: impl Fn(&Id) -> bool, base: &str) -> Id {
    let mut n = 1;
    loop {
        let id = Id(format!("{base}-{n}"));
        if !taken(&id) {
            return id;
        }
        n += 1;
    }
}

/// The video with `text` as its hook (empty keeps the hook it has) and,
/// when given, `opening` over the picture for the first two seconds. The
/// opening clip is silent, so the voice carries on underneath.
pub fn with_hook(tl: &Timeline, text: &str, opening: Option<&Asset>) -> Timeline {
    let mut out = tl.clone();
    let text: String = text.trim().chars().take(200).collect();
    let length = tl.duration();
    if !text.is_empty() {
        let hook_id = current_hook(tl).map(|t| t.id.clone());
        match hook_id.and_then(|id| out.titles.iter_mut().find(|t| t.id == id)) {
            Some(title) => title.text = text,
            None => {
                let id = free_id(|id| tl.titles.iter().any(|t| &t.id == id), "hook-try");
                let seconds = if length > Time::ZERO { length.min(Time::from_seconds(HOOK_TITLE_SECONDS)) } else { Time::from_seconds(HOOK_TITLE_SECONDS) };
                let title = Title { id, text, start: Time::ZERO, duration: seconds, look: TitleLook::Hook, motion: TitleMotion::Pop, pin: None };
                let at = out.titles.iter().position(|t| t.start > Time::ZERO).unwrap_or(out.titles.len());
                out.titles.insert(at, title);
            }
        }
    }
    if let Some(asset) = opening.filter(|a| a.kind != AssetKind::Audio) {
        let asset_id = free_id(|id| out.assets.contains_key(id), "hook-opening");
        let track_id = free_id(|id| out.tracks.iter().any(|t| &t.id == id), "hook-opening-track");
        let mut seconds = Time::from_seconds(OPENING_SECONDS);
        if asset.is_bounded() && asset.duration > Time::ZERO {
            seconds = seconds.min(asset.duration);
        }
        if length > Time::ZERO {
            seconds = seconds.min(length);
        }
        let mut clip = Clip::new(Id(format!("{}-clip", track_id.0)), asset_id.clone(), Time::ZERO, Time::ZERO, seconds);
        clip.volume = 0.0;
        let mut track = Track::new(track_id, TrackKind::Video);
        track.name = "Opening".into();
        track.clips.push(clip);
        let mut asset = asset.clone();
        asset.id = asset_id.clone();
        out.assets.insert(asset_id, asset);
        out.tracks.insert(0, track);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Timeline {
        let mut tl = Timeline::default();
        tl.assets.insert(
            Id::new("a1"),
            Asset {
                id: Id::new("a1"),
                kind: AssetKind::Video,
                path: "/v/talk.mp4".into(),
                duration: Time::from_seconds(10.0),
                width: 1080,
                height: 1920,
                has_audio: true,
                audio: Default::default(),
            },
        );
        let mut track = Track::new("t1", TrackKind::Video);
        track.clips.push(Clip::new("c1", "a1", Time::ZERO, Time::ZERO, Time::from_seconds(10.0)));
        tl.tracks.push(track);
        tl
    }

    fn title(id: &str, text: &str, start: f64, look: TitleLook) -> Title {
        Title {
            id: Id::new(id),
            text: text.into(),
            start: Time::from_seconds(start),
            duration: Time::from_seconds(3.0),
            look,
            motion: TitleMotion::Fade,
            pin: Default::default(),
        }
    }

    #[test]
    fn versions_are_lettered() {
        assert_eq!(hook_tag(0), "Hook A");
        assert_eq!(hook_tag(1), "Hook B");
        assert_eq!(hook_letter(3), 'D');
    }

    #[test]
    fn the_hook_title_gets_the_new_words_and_the_rest_stays() {
        let mut tl = base();
        tl.titles = vec![title("h", "Stop scrolling", 0.0, TitleLook::Hook), title("n", "Step two", 5.0, TitleLook::Note)];
        let b = with_hook(&tl, "  Nobody tells you this ", None);
        assert_eq!(b.titles[0].text, "Nobody tells you this");
        assert_eq!(b.titles[1], tl.titles[1]);
        assert_eq!(b.tracks, tl.tracks);
        // Empty keeps the video as it is.
        assert_eq!(with_hook(&tl, "", None), tl);
    }

    #[test]
    fn a_video_without_a_hook_gets_one_at_the_start() {
        let mut tl = base();
        tl.titles = vec![title("n", "Later note", 4.0, TitleLook::Note)];
        let b = with_hook(&tl, "هل تعرف هذا؟", None);
        assert_eq!(b.titles.len(), 2);
        assert_eq!(b.titles[0].text, "هل تعرف هذا؟");
        assert_eq!(b.titles[0].start, Time::ZERO);
        assert_eq!(b.titles[0].look, TitleLook::Hook);
        assert_eq!(b.titles[0].duration, Time::from_seconds(HOOK_TITLE_SECONDS));
        assert_eq!(b.titles[1].id, Id::new("n"));
    }

    #[test]
    fn a_late_hook_title_is_not_the_opening_hook() {
        let mut tl = base();
        tl.titles = vec![title("late", "Too late", 4.0, TitleLook::Hook)];
        assert!(current_hook(&tl).is_none());
        tl.titles.push(title("early", "Early banner", 0.5, TitleLook::Banner));
        tl.titles.sort_by_key(|t| t.start);
        assert_eq!(current_hook(&tl).unwrap().id, Id::new("early"));
    }

    #[test]
    fn an_opening_clip_covers_the_first_two_seconds_silently_on_top() {
        let tl = base();
        let opening = Asset {
            id: Id::new("x"),
            kind: AssetKind::Video,
            path: "/v/b-roll.mp4".into(),
            duration: Time::from_seconds(5.0),
            width: 1080,
            height: 1920,
            has_audio: true,
            audio: Default::default(),
        };
        let b = with_hook(&tl, "", Some(&opening));
        assert_eq!(b.tracks.len(), 2);
        let top = &b.tracks[0];
        assert_eq!(top.clips[0].duration, Time::from_seconds(OPENING_SECONDS));
        assert_eq!(top.clips[0].volume, 0.0);
        assert_eq!(b.assets[&top.clips[0].asset].path, "/v/b-roll.mp4");
        assert_eq!(b.tracks[1], tl.tracks[0]);
        assert_eq!(b.duration(), tl.duration());
        // A short opening clip covers only as long as it lasts; a sound file is not an opening.
        let short = Asset { duration: Time::from_seconds(1.0), ..opening.clone() };
        assert_eq!(with_hook(&tl, "", Some(&short)).tracks[0].clips[0].duration, Time::from_seconds(1.0));
        let sound = Asset { kind: AssetKind::Audio, ..opening };
        assert_eq!(with_hook(&tl, "", Some(&sound)), tl);
    }
}
