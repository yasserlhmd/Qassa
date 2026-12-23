//! # qassa-draft
//!
//! The no-filming way from an idea to a first version: each part of a
//! script becomes a scene (its words over a painted background or a photo,
//! with an icon that draws itself), read by a voice with captions, or timed
//! to be read. Only timeline edits are made here, so the desktop app and
//! the browser version make the same video.

mod paint;

pub use paint::{backdrop, ACCENTS, LOOKS};

use qassa_ads::{BeatKind, Lang};
use qassa_engine::Engine;
use qassa_timeline::{
    Animate, Asset, BarPlace, CaptionAnimation, CaptionPlace, CaptionStyle, Clip, Credit, Framing, Id, Marker, Motion, MotionKey, Op, ProgressBar, Sticker,
    Time, Title, TitleLook, TitleMotion, Track, TrackKind, Transcript, Transition, TransitionKind,
};
use serde::Deserialize;

pub const IDEA_LABEL: &str = "Idea draft";

/// A photo behind a card: the person's own, or one found online (with its credit).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardPicture {
    pub path: String,
    #[serde(default)]
    pub credit: Option<Credit>,
}

/// One card of a text-and-voice video.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub kind: BeatKind,
    /// What the voice reads.
    pub spoken: String,
    /// The words on the card.
    pub on_screen: String,
    /// A built-in icon over the words ("moon-stars").
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub picture: Option<CardPicture>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextVideo {
    pub cards: Vec<Card>,
    /// A read-aloud voice; none leaves room for the person's own voice-over.
    #[serde(default)]
    pub voice: Option<String>,
    #[serde(default = "one")]
    pub speed: f32,
    /// Which colours: a place in [`LOOKS`].
    #[serde(default)]
    pub background: usize,
    /// The script's language, for how fast it is read without a voice.
    #[serde(default)]
    pub lang: Lang,
}

fn one() -> f32 {
    1.0
}

/// The files of a draft, one entry per card (missing ones are left out).
/// [`Files::name`] gives them their ids.
#[derive(Default)]
pub struct Files {
    /// The painted background of each card.
    pub backdrops: Vec<Asset>,
    /// The photo over it, if any.
    pub pictures: Vec<Option<Asset>>,
    /// The read voice, with its words when they are timed.
    pub voices: Vec<Option<(Asset, Option<Transcript>)>>,
}

impl Files {
    /// Gives every file its id in `engine`; a photo used on several cards is one file.
    pub fn name(&mut self, engine: &mut Engine) {
        for a in self.backdrops.iter_mut().chain(self.voices.iter_mut().flatten().map(|v| &mut v.0)) {
            a.id = engine.new_id("asset");
        }
        let mut seen: Vec<(String, Id)> = Vec::new();
        for a in self.pictures.iter_mut().flatten() {
            let known = seen.iter().find(|s| s.0 == a.path).map(|s| s.1.clone());
            a.id = known.unwrap_or_else(|| engine.new_id("asset"));
            seen.push((a.path.clone(), a.id.clone()));
        }
    }
}

/// How long a card stays without a voice: its words read at an easy pace.
pub fn card_seconds(spoken: &str, lang: Lang) -> f64 {
    let words = spoken.split_whitespace().count() as f64;
    let rate = if lang == Lang::En { 2.5 } else { 2.2 };
    (words / rate + 0.6).max(2.0)
}

/// Pause after each read card.
const GAP_SECONDS: f64 = 0.3;
const FADE_SECONDS: f64 = 0.35;
/// How much of a photo shows over the painted background: enough to see it,
/// dark enough for white words.
const PHOTO_SHOWS: f32 = 0.5;
/// The most words a card shows.
const MOST_WORDS: usize = 16;

/// The words on a card. The script cuts long lines short for filmed videos
/// ("Go to bed at the same…"); a card has room for the whole line, so the
/// rest comes back from what is read.
pub fn card_words(card: &Card) -> String {
    let shown = card.on_screen.trim();
    if shown.is_empty() {
        return card.spoken.trim().chars().take(200).collect();
    }
    let Some(cut) = shown.strip_suffix('…') else { return shown.chars().take(200).collect() };
    let number = cut.find(|c: char| !(c.is_numeric() || c == '.' || c == ' ')).unwrap_or(0);
    let (number, start) = cut.split_at(number);
    let whole = card.spoken.find(start.trim()).map(|at| card.spoken[at..].trim().trim_end_matches(['.', '،', ',']));
    match whole.filter(|w| w.split_whitespace().count() <= MOST_WORDS) {
        Some(w) => format!("{number}{w}").chars().take(200).collect(),
        None => shown.to_owned(),
    }
}

/// A slow zoom, in on even cards and out on odd ones, so nothing sits still.
fn drift(i: usize, length: Time, opacity: f32) -> Motion {
    let (a, b) = if i.is_multiple_of(2) { (1.0, 1.12) } else { (1.12, 1.0) };
    let key = |at, scale| MotionKey { scale, opacity, ..MotionKey::at(at) };
    Motion { keys: vec![key(Time::ZERO, a), key(length, b)] }
}

/// An icon above a card's words: higher and smaller when there are many.
fn icon(id: Id, name: &str, words: usize, colour: &str, start: Time, duration: Time, tall: bool) -> Sticker {
    let (y, size) = if words > 6 { (0.21, 0.25) } else { (0.25, 0.3) };
    Sticker {
        id,
        emoji: format!("icon-{name}"),
        x: 0.5,
        y: if tall { y } else { y - 0.04 },
        size: if tall { size } else { size * 0.6 },
        start,
        duration,
        animate: Some(Animate::Draw),
        colour: Some(colour.to_owned()),
        pin: Default::default(),
    }
}

/// The edits for the draft: a scene per part (painted background, photo or
/// icon, its words as a title), a voice clip with captions under each (when
/// read), a bar that fills as the video goes, and a marker per part with
/// what to say.
pub fn text_video_ops(engine: &mut Engine, video: &TextVideo, files: &Files) -> Vec<Op> {
    let tl = engine.timeline().clone();
    let mut ops = Vec::new();
    let mut added: Vec<Id> = Vec::new();
    let mut add = |ops: &mut Vec<Op>, asset: &Asset| {
        if !added.contains(&asset.id) {
            added.push(asset.id.clone());
            ops.push(Op::AddAsset { asset: asset.clone() });
        }
    };
    let track = |ops: &mut Vec<Op>, engine: &mut Engine, kind: TrackKind, name: &str, index: usize| {
        let id = engine.new_id("track");
        let mut t = Track::new(id.clone(), kind);
        t.name = name.into();
        ops.push(Op::AddTrack { index, track: t });
        id
    };
    // The main track is the bottom video track; photos go on one above it.
    let main = tl.tracks.iter().rev().find(|t| t.kind == TrackKind::Video);
    let video_track = match main {
        Some(t) => t.id.clone(),
        None => track(&mut ops, engine, TrackKind::Video, "Video 1", 0),
    };
    let photo_track = files.pictures.iter().any(Option::is_some).then(|| track(&mut ops, engine, TrackKind::Video, "Photos", 0));
    let voice_track = files.voices.iter().any(Option::is_some).then(|| {
        // Below every track, counting the ones added above.
        let below = tl.tracks.len() + ops.len();
        track(&mut ops, engine, TrackKind::Audio, "Voice-over", below)
    });
    let mut at = main.map(Track::end).unwrap_or(Time::ZERO);
    let accent = ACCENTS[video.background % ACCENTS.len()];
    let tall = tl.settings.height > tl.settings.width;
    let mut titles = tl.titles.clone();
    let mut markers = tl.markers.clone();
    let mut stickers = tl.stickers.clone();
    let mut clips = Vec::new();
    let mut captions = false;
    for (i, card) in video.cards.iter().enumerate() {
        let Some(backdrop) = files.backdrops.get(i).or(files.backdrops.last()) else { break };
        let voice = files.voices.get(i).and_then(Option::as_ref);
        let length = match voice {
            Some((v, _)) => v.duration + Time::from_seconds(GAP_SECONDS),
            None => Time::from_seconds(card_seconds(&card.spoken, video.lang)),
        };
        let fade = (i > 0).then(|| Transition { kind: TransitionKind::Fade, duration: Time::from_seconds(FADE_SECONDS.min(length.as_seconds() / 3.0)) });
        let mut scene = |engine: &mut Engine, ops: &mut Vec<Op>, asset: &Asset, track: &Id, opacity: f32, fade: Option<Transition>| {
            add(ops, asset);
            let mut clip = Clip::new(engine.new_id("clip"), asset.id.clone(), at, Time::ZERO, length);
            clip.framing = Some(Framing::centre());
            clip.motion = Some(drift(i, length, opacity));
            clip.transition = fade;
            clips.push(Op::InsertClip { track: track.clone(), clip });
        };
        scene(engine, &mut ops, backdrop, &video_track, 1.0, fade.clone());
        let photo = files.pictures.get(i).and_then(Option::as_ref).zip(photo_track.as_ref());
        if let Some((p, on)) = photo {
            // A photo fades in from the one before it, where there is one.
            let after = i > 0 && files.pictures.get(i - 1).is_some_and(Option::is_some);
            scene(engine, &mut ops, p, on, PHOTO_SHOWS, fade.filter(|_| after));
            if let Some(credit) = card.picture.as_ref().and_then(|p| p.credit.clone()) {
                clips.push(Op::SetCredit { asset: p.id.clone(), credit: Some(credit) });
            }
        }
        let text = card_words(card);
        if !text.is_empty() {
            let name = card.icon.as_deref().filter(|n| photo.is_none() && qassa_engine::stickers::icon_names().any(|x| x == *n));
            if let Some(name) = name {
                stickers.push(icon(engine.new_id("sticker"), name, text.split_whitespace().count(), accent, at, length, tall));
            }
            titles.push(Title {
                id: engine.new_id("title"),
                text,
                start: at,
                duration: length,
                look: TitleLook::Card,
                motion: if i == 0 { TitleMotion::Pop } else { TitleMotion::Slide },
                pin: Default::default(),
            });
        }
        let note: String = card.spoken.trim().chars().take(200).collect();
        if !note.is_empty() {
            markers.push(Marker { id: engine.new_id("marker"), at, label: note });
        }
        if let (Some((v, words)), Some(track)) = (voice, &voice_track) {
            ops.push(Op::AddAsset { asset: v.clone() });
            clips.push(Op::InsertClip { track: track.clone(), clip: Clip::new(engine.new_id("clip"), v.id.clone(), at, Time::ZERO, v.duration) });
            if let Some(t) = words.as_ref().filter(|t| !t.words.is_empty()) {
                clips.push(Op::SetTranscript { asset: v.id.clone(), transcript: Some(t.clone()) });
                captions = true;
            }
        }
        at = at + length;
    }
    ops.extend(clips);
    titles.sort_by_key(|t| t.start);
    markers.sort_by_key(|m| m.at);
    ops.push(Op::SetTitles { titles });
    ops.push(Op::SetMarkers { markers });
    ops.push(Op::SetStickers { stickers });
    if video.cards.len() > 2 {
        ops.push(Op::SetProgressBar { bar: Some(ProgressBar { place: BarPlace::Bottom }) });
    }
    if captions {
        let style =
            CaptionStyle { place: CaptionPlace::Bottom, size: 0.95, animation: CaptionAnimation::Words, keywords: false, enabled: true, ..tl.captions.clone() };
        ops.push(Op::SetCaptionStyle { style });
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::{AssetKind, Id};

    fn card(kind: BeatKind, spoken: &str, on_screen: &str) -> Card {
        Card { kind, spoken: spoken.into(), on_screen: on_screen.into(), icon: None, picture: None }
    }

    fn image(id: &str) -> Asset {
        Asset {
            id: Id::new(id),
            kind: AssetKind::Image,
            path: "/s/card.png".into(),
            duration: Time::ZERO,
            width: 1080,
            height: 1920,
            has_audio: false,
            audio: Default::default(),
        }
    }

    fn voice(id: &str, seconds: f64) -> Asset {
        Asset {
            id: Id::new(id),
            kind: AssetKind::Audio,
            path: format!("/v/{id}.wav"),
            duration: Time::from_seconds(seconds),
            width: 0,
            height: 0,
            has_audio: true,
            audio: Default::default(),
        }
    }

    fn files(voices: Vec<Option<Asset>>) -> Files {
        Files { backdrops: vec![image("bg")], pictures: Vec::new(), voices: voices.into_iter().map(|v| v.map(|a| (a, None))).collect() }
    }

    #[test]
    fn read_cards_follow_their_voice_with_titles_and_markers_in_one_step() {
        let mut engine = Engine::default();
        let video = TextVideo {
            cards: vec![
                card(BeatKind::Hook, "Three tips for filming.", "3 filming tips"),
                card(BeatKind::Fix, "First: face the window.", "1. Face the window"),
            ],
            voice: Some("x".into()),
            speed: 1.0,
            background: 0,
            lang: Lang::En,
        };
        let ops = text_video_ops(&mut engine, &video, &files(vec![Some(voice("v1", 2.0)), Some(voice("v2", 1.5))]));
        engine.apply_ops(IDEA_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks.len(), 2);
        let starts: Vec<f64> = tl.tracks[0].clips.iter().map(|c| c.start.as_seconds()).collect();
        assert_eq!(starts, vec![0.0, 2.3]);
        let voices: Vec<f64> = tl.tracks[1].clips.iter().map(|c| c.start.as_seconds()).collect();
        assert_eq!(voices, vec![0.0, 2.3]);
        assert_eq!(tl.tracks[1].name, "Voice-over");
        assert_eq!(tl.titles.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), vec!["3 filming tips", "1. Face the window"]);
        assert_eq!(tl.titles[0].look, TitleLook::Card);
        assert_eq!(tl.titles[1].look, TitleLook::Card);
        assert_eq!(tl.markers.len(), 2);
        assert!((tl.duration().as_seconds() - 4.1).abs() < 1e-6);
        assert!(engine.undo());
        assert!(engine.timeline().tracks.is_empty() && engine.timeline().titles.is_empty());
    }

    #[test]
    fn a_project_that_has_a_video_track_gets_the_voice_track_below_it() {
        let mut engine = Engine::default();
        engine.apply_ops("Add track", vec![Op::AddTrack { index: 0, track: Track::new("t1", TrackKind::Video) }]).unwrap();
        let video = TextVideo { cards: vec![card(BeatKind::Hook, "Hello there.", "")], voice: Some("x".into()), speed: 1.0, background: 0, lang: Lang::En };
        let ops = text_video_ops(&mut engine, &video, &files(vec![Some(voice("v1", 1.0))]));
        engine.apply_ops(IDEA_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks.len(), 2);
        assert_eq!(tl.tracks[0].id, Id::new("t1"));
        assert_eq!(tl.tracks[0].clips.len(), 1);
        assert_eq!(tl.tracks[1].name, "Voice-over");
    }

    #[test]
    fn without_a_voice_cards_last_as_long_as_reading_them() {
        let mut engine = Engine::default();
        let video = TextVideo {
            cards: vec![card(BeatKind::Hook, "one two three four five six seven eight nine ten", "")],
            voice: None,
            speed: 1.0,
            background: 2,
            lang: Lang::En,
        };
        let ops = text_video_ops(&mut engine, &video, &files(vec![None]));
        engine.apply_ops(IDEA_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks.len(), 1, "no voice track without a voice");
        assert!((tl.tracks[0].clips[0].duration.as_seconds() - 4.6).abs() < 1e-6);
        // No words for the screen: the spoken words show.
        assert_eq!(tl.titles[0].text, "one two three four five six seven eight nine ten");
        assert_eq!(card_seconds("قصير", Lang::Ar), 2.0);
    }

    #[test]
    fn every_card_is_its_own_scene_with_an_icon_or_a_photo() {
        let mut engine = Engine::default();
        let mut cards = vec![card(BeatKind::Hook, "Sleep better.", ""), card(BeatKind::Fix, "Keep it dark.", ""), card(BeatKind::Cta, "Follow for more.", "")];
        cards[0].icon = Some("moon".into());
        cards[1].icon = Some("bulb".into());
        cards[2].icon = Some("not-an-icon".into());
        let video = TextVideo { cards, voice: None, speed: 1.0, background: 1, lang: Lang::En };
        let files = Files { backdrops: vec![image("a"), image("b"), image("c")], pictures: vec![None, Some(image("p")), None], voices: Vec::new() };
        let ops = text_video_ops(&mut engine, &video, &files);
        engine.apply_ops(IDEA_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Photos", "Video 1"]);
        let main = &tl.tracks[1].clips;
        assert_eq!(main.iter().map(|c| c.asset.0.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert!(main.iter().all(|c| c.motion.is_some()) && main[0].transition.is_none() && main[1].transition.is_some());
        assert_eq!((tl.tracks[0].clips.len(), tl.tracks[0].clips[0].start), (1, main[1].start));
        // The photo stands in for its card's icon, and an unknown icon is left out.
        assert_eq!(tl.stickers.iter().map(|s| s.emoji.as_str()).collect::<Vec<_>>(), ["icon-moon"]);
        assert!(tl.progress.is_some());
        assert!(engine.undo());
        assert!(engine.timeline().stickers.is_empty() && engine.timeline().progress.is_none());
    }

    #[test]
    fn a_line_cut_short_for_filmed_videos_is_whole_on_a_card() {
        let whole = card(BeatKind::Fix, "First: go to bed at the same time every night.", "1. go to bed at the same…");
        assert_eq!(card_words(&whole), "1. go to bed at the same time every night");
        assert_eq!(card_words(&card(BeatKind::Fix, "Other words.", "1. go to bed…")), "1. go to bed…");
        assert_eq!(
            card_words(&card(BeatKind::Fix, "أولًا: ثبّت وقت نومك واستيقاظك كل يوم حتى في الإجازة.", "1. ثبّت وقت نومك واستيقاظك كل يوم…")),
            "1. ثبّت وقت نومك واستيقاظك كل يوم حتى في الإجازة"
        );
    }
}
