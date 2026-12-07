//! The edits that put a presenter result on the timeline, as one undo step:
//! the new picture on a "Lip sync" track just above the clip (so it covers
//! exactly that stretch, with the clip's own framing and look), the new
//! words under it on a voice-over track with the clip's own sound off, the
//! AI marks, and (when asked) a small "AI" label on screen.

use qassa_engine::Engine;
use qassa_timeline::{AiKind, AiMade, Asset, Clip, Id, Op, Time, Title, TitleLook, Track, TrackKind};

pub const LABEL: &str = "Match lips";
pub const PHOTO_LABEL: &str = "Talking photo";
pub const TRACK_NAME: &str = "Lip sync";

fn free(track: &Track, from: Time, to: Time) -> bool {
    !track.locked && track.clips.iter().all(|c| c.end() <= from || c.start >= to)
}

/// An audio track whose name starts with `name`, free from `from` to `to`,
/// or the op that adds one at the bottom (and its id). `added` counts tracks
/// that ops before this one add, so the new one still lands at the bottom.
pub fn free_audio_track(engine: &mut Engine, name: &str, from: Time, to: Time, added: usize) -> (Id, Option<Op>) {
    let tl = engine.timeline();
    if let Some(t) = tl.tracks.iter().find(|t| t.kind == TrackKind::Audio && t.name.starts_with(name) && free(t, from, to)) {
        return (t.id.clone(), None);
    }
    let count = tl.tracks.iter().filter(|t| t.name.starts_with(name)).count();
    let index = tl.tracks.len() + added;
    let id = engine.new_id("track");
    let mut t = Track::new(id.clone(), TrackKind::Audio);
    t.name = if count == 0 { name.to_owned() } else { format!("{name} {}", count + 1) };
    (id, Some(Op::AddTrack { index, track: t }))
}

/// The video track just above the clip's own when it is a free "Lip sync"
/// track, or the op that adds one there.
fn track_above(engine: &mut Engine, clip: &Clip) -> (Id, Option<Op>) {
    let tl = engine.timeline();
    let at = tl.tracks.iter().position(|t| t.clips.iter().any(|c| c.id == clip.id)).unwrap_or(0);
    if let Some(t) = at.checked_sub(1).and_then(|i| tl.tracks.get(i)) {
        if t.kind == TrackKind::Video && t.name.starts_with(TRACK_NAME) && free(t, clip.start, clip.end()) {
            return (t.id.clone(), None);
        }
    }
    let count = tl.tracks.iter().filter(|t| t.name.starts_with(TRACK_NAME)).count();
    let id = engine.new_id("track");
    let mut t = Track::new(id.clone(), TrackKind::Video);
    t.name = if count == 0 { TRACK_NAME.to_owned() } else { format!("{TRACK_NAME} {}", count + 1) };
    (id, Some(Op::AddTrack { index: at, track: t }))
}

/// New words that go under the picture.
pub struct NewWords {
    pub asset: Asset,
    /// Set when the words were made by AI (a copied voice).
    pub mark: Option<AiMade>,
}

/// The ops for a result `video` over `clip` (a talking clip, or a photo for
/// a talking photo): see the module's notes. `words` is None when the new
/// words are already on the timeline (the sound under the clip). `tag` is
/// the on-screen label's text, when wanted.
pub fn place_ops(engine: &mut Engine, clip: &Clip, video: Asset, kind: AiKind, person: &str, words: Option<NewWords>, tag: Option<&str>) -> Vec<Op> {
    let length = video.duration.min(clip.duration);
    let (track, add) = track_above(engine, clip);
    let added = usize::from(add.is_some());
    let mut ops = vec![Op::AddAsset { asset: video.clone() }];
    ops.extend(add);
    let mut over = clip.clone();
    over.id = engine.new_id("clip");
    over.asset = video.id.clone();
    over.source_in = Time::ZERO;
    over.duration = length;
    over.volume = 0.0;
    over.transition = None;
    ops.push(Op::InsertClip { track, clip: over });
    if let Some(w) = words {
        let len = w.asset.duration.min(clip.duration);
        let (vo, add) = free_audio_track(engine, "Voice-over", clip.start, clip.start + len, added);
        ops.push(Op::AddAsset { asset: w.asset.clone() });
        ops.extend(add);
        // The new words sound as the clip's own were set (volume, clean-up).
        ops.push(Op::InsertClip { track: vo, clip: Clip::new(engine.new_id("clip"), w.asset.id.clone(), clip.start, Time::ZERO, len).with_sound_of(clip) });
        ops.push(Op::SetClipVolume { clip: clip.id.clone(), volume: 0.0 });
        if let Some(m) = w.mark {
            ops.push(Op::SetAiMade { asset: w.asset.id, mark: Some(m) });
        }
    }
    ops.push(Op::SetAiMade { asset: video.id, mark: Some(AiMade { kind, voice: person.to_owned() }) });
    if let Some(text) = tag.map(str::trim).filter(|t| !t.is_empty()) {
        let mut titles = engine.timeline().titles.clone();
        titles.push(Title {
            id: engine.new_id("title"),
            text: text.to_owned(),
            start: clip.start,
            duration: length,
            look: TitleLook::Note,
            motion: Default::default(),
            pin: Default::default(),
        });
        ops.push(Op::SetTitles { titles });
    }
    ops
}

/// The stretch of the clip's file the helper works on (its own time).
pub fn stretch(clip: &Clip) -> (Time, Time) {
    (clip.source_in, clip.source_out())
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::AssetKind;

    fn s(x: f64) -> Time {
        Time::from_seconds(x)
    }

    fn asset(id: &str, kind: AssetKind, seconds: f64) -> Asset {
        Asset {
            id: Id::new(id),
            kind,
            path: format!("/t/{id}"),
            duration: s(seconds),
            width: if kind == AssetKind::Audio { 0 } else { 640 },
            height: if kind == AssetKind::Audio { 0 } else { 360 },
            has_audio: kind != AssetKind::Video,
            audio: Default::default(),
        }
    }

    /// A 6 s talk from 2 s on the timeline (its file from 1 s), after a 2 s intro.
    fn engine() -> Engine {
        let mut e = Engine::default();
        let mut track = Track::new("v1", TrackKind::Video);
        track.clips.push(Clip::new("c0", "intro", Time::ZERO, Time::ZERO, s(2.0)));
        let mut talk = Clip::new("c1", "talk", s(2.0), s(1.0), s(6.0));
        talk.volume = 0.8;
        talk.clean_voice = true;
        track.clips.push(talk);
        e.apply_ops(
            "setup",
            vec![
                Op::AddAsset { asset: asset("intro", AssetKind::Video, 2.0) },
                Op::AddAsset { asset: asset("talk", AssetKind::Video, 10.0) },
                Op::AddTrack { index: 0, track },
            ],
        )
        .unwrap();
        e
    }

    fn clip(e: &Engine) -> Clip {
        e.timeline().tracks[0].clips[1].clone()
    }

    #[test]
    fn the_result_covers_the_clip_on_a_track_above_in_one_undo_step() {
        let mut e = engine();
        let c = clip(&e);
        assert_eq!(stretch(&c), (s(1.0), s(7.0)));
        let words = NewWords { asset: asset("vo", AssetKind::Audio, 7.0), mark: Some(AiMade { kind: AiKind::ClonedVoice, voice: "Sara".into() }) };
        let ops = place_ops(&mut e, &c, asset("lips", AssetKind::Video, 6.03), AiKind::LipSync, "Sara", Some(words), Some("AI"));
        e.apply_ops(LABEL, ops).unwrap();
        let tl = e.timeline();
        assert_eq!(tl.tracks[0].name, TRACK_NAME, "drawn on top of the clip's own track");
        let over = &tl.tracks[0].clips[0];
        assert_eq!((over.start, over.duration, over.source_in, over.volume), (s(2.0), s(6.0), Time::ZERO, 0.0));
        assert_eq!(over.asset, Id::new("lips"));
        assert_eq!(tl.tracks[1].clips[1].volume, 0.0, "the clip's own words are off");
        let vo = tl.tracks.iter().find(|t| t.name == "Voice-over").unwrap();
        assert_eq!((vo.clips[0].start, vo.clips[0].duration), (s(2.0), s(6.0)), "the new words no longer than the clip");
        assert_eq!((vo.clips[0].volume, vo.clips[0].clean_voice), (0.8, true), "the new words keep the clip's sound settings");
        assert_eq!(tl.ai_made[&Id::new("lips")], AiMade { kind: AiKind::LipSync, voice: "Sara".into() });
        assert_eq!(tl.ai_made[&Id::new("vo")].kind, AiKind::ClonedVoice);
        assert_eq!(tl.titles.len(), 1);
        assert_eq!((tl.titles[0].text.as_str(), tl.titles[0].look, tl.titles[0].start), ("AI", TitleLook::Note, s(2.0)));
        assert_eq!(e.editor().undo_label(), Some(LABEL));
        assert!(e.undo());
        let tl = e.timeline();
        assert_eq!(tl.tracks.len(), 1);
        assert_eq!(tl.tracks[0].clips[1].volume, 0.8);
        assert!(tl.ai_made.is_empty() && tl.titles.is_empty());
    }

    #[test]
    fn words_already_under_the_clip_stay_and_a_free_track_is_reused() {
        let mut e = engine();
        let c = clip(&e);
        let ops = place_ops(&mut e, &c, asset("lips", AssetKind::Video, 6.0), AiKind::LipSync, "Sara", None, None);
        e.apply_ops(LABEL, ops).unwrap();
        assert_eq!(e.timeline().tracks[1].clips[1].volume, 0.8, "the sound is left as it was");
        assert!(e.timeline().titles.is_empty(), "no label unless asked");
        assert!(e.timeline().tracks.iter().all(|t| t.name != "Voice-over"));
        // The intro gets its own result on the same "Lip sync" track.
        let intro = e.timeline().tracks[1].clips[0].clone();
        let ops = place_ops(&mut e, &intro, asset("lips2", AssetKind::Video, 2.0), AiKind::LipSync, "Sara", None, Some("  "));
        e.apply_ops(LABEL, ops).unwrap();
        let tl = e.timeline();
        assert_eq!(tl.tracks.len(), 2);
        assert_eq!(tl.tracks[0].clips.len(), 2);
        assert!(tl.titles.is_empty(), "a blank label is no label");
    }

    #[test]
    fn a_talking_photo_is_marked_as_one() {
        let mut e = engine();
        let c = clip(&e);
        let words = NewWords { asset: asset("rec", AssetKind::Audio, 3.0), mark: None };
        let ops = place_ops(&mut e, &c, asset("photo", AssetKind::Video, 3.0), AiKind::TalkingPhoto, "Sara", Some(words), None);
        e.apply_ops(PHOTO_LABEL, ops).unwrap();
        let tl = e.timeline();
        assert_eq!(tl.ai_made[&Id::new("photo")].kind, AiKind::TalkingPhoto);
        assert!(!tl.ai_made.contains_key(&Id::new("rec")), "the person's own recording is not AI");
        assert_eq!(tl.tracks[0].clips[0].duration, s(3.0));
    }
}
