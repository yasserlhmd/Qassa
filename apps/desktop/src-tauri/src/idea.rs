//! Make a video from an idea: the questions and plan (rules, in qassa-ads),
//! and the no-filming way: a text-and-voice draft, each part of the script
//! a card (its words on a calm background) read by a voice on this computer,
//! or left for the person's own voice-over. Filmed takes use the ad maker's
//! draft (`ads_draft`).

use crate::{snapshot, Shared, Snapshot};
use qassa_ads::{idea_answer, idea_check, idea_plan, idea_questions, BeatKind, IdeaBrief, IdeaPlan, Issue, Lang, Question, Script};
use qassa_engine::Engine;
use qassa_timeline::{Asset, AssetKind, Clip, Marker, Op, Time, Title, TitleLook, TitleMotion, Track, TrackKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use tauri::{AppHandle, Emitter, State};

pub const IDEA_LABEL: &str = "Idea draft";
/// Read cards are a computer voice: the ready-to-post check knows them by this.
const IDEA_VOICE_PREFIX: &str = qassa_checks::post::COMPUTER_VOICE_PREFIXES[1];

#[tauri::command]
pub fn idea_questions_for(brief: IdeaBrief, lang: Lang) -> Vec<Question> {
    idea_questions(&brief, lang)
}

#[tauri::command]
pub fn idea_answer_for(mut brief: IdeaBrief, id: String, value: String) -> IdeaBrief {
    idea_answer(&mut brief, &id, &value);
    brief
}

#[tauri::command(async)]
pub fn idea_plan_for(brief: IdeaBrief, lang: Lang) -> IdeaPlan {
    idea_plan(&brief, lang)
}

#[tauri::command(async)]
pub fn idea_check_for(brief: IdeaBrief, script: Script) -> Vec<Issue> {
    idea_check(&brief, &script)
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
    /// Which background: 0 to 3.
    #[serde(default)]
    pub background: usize,
    /// The script's language, for how fast it is read without a voice.
    #[serde(default)]
    pub lang: Lang,
}

fn one() -> f32 {
    1.0
}

/// Calm two-colour backgrounds (top, bottom), dark enough for white words.
pub const BACKGROUNDS: [([u8; 3], [u8; 3]); 4] =
    [([24, 32, 64], [92, 44, 120]), ([10, 61, 58], [18, 120, 96]), ([58, 26, 30], [168, 74, 52]), ([22, 22, 26], [64, 64, 74])];

/// A top-to-bottom gradient picture, `w` by `h`.
pub fn gradient(w: u32, h: u32, which: usize) -> qassa_media::RgbaFrame {
    let (top, bottom) = BACKGROUNDS[which % BACKGROUNDS.len()];
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let k = y as f32 / h.max(2).saturating_sub(1) as f32;
        let px = [0, 1, 2].map(|i| (top[i] as f32 + (bottom[i] as f32 - top[i] as f32) * k).round() as u8);
        for _ in 0..w {
            data.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    qassa_media::RgbaFrame { width: w, height: h, data, time: Time::ZERO }
}

/// How long a card stays without a voice: its words read at an easy pace.
pub fn card_seconds(spoken: &str, lang: Lang) -> f64 {
    let words = spoken.split_whitespace().count() as f64;
    let rate = if lang == Lang::En { 2.5 } else { 2.2 };
    (words / rate + 0.6).max(2.0)
}

/// Pause after each read card.
const GAP_SECONDS: f64 = 0.3;

/// The edits for the draft: a card picture per part with its words as a
/// title, a voice clip under each (when read), and a marker per part with
/// what to say. `voices` holds each card's read voice (asset with its id
/// set) or None.
pub fn text_video_ops(engine: &mut Engine, video: &TextVideo, background: &Asset, voices: &[Option<Asset>]) -> Vec<Op> {
    let tl = engine.timeline().clone();
    let mut ops = vec![Op::AddAsset { asset: background.clone() }];
    let video_track = match tl.tracks.iter().find(|t| t.kind == TrackKind::Video) {
        Some(t) => t.id.clone(),
        None => {
            let id = engine.new_id("track");
            let mut t = Track::new(id.clone(), TrackKind::Video);
            t.name = "Video 1".into();
            ops.push(Op::AddTrack { index: 0, track: t });
            id
        }
    };
    let voice_track = if voices.iter().any(Option::is_some) {
        let id = engine.new_id("track");
        let mut t = Track::new(id.clone(), TrackKind::Audio);
        t.name = "Voice-over".into();
        // Below every track, counting the video track added above.
        let below = tl.tracks.len() + ops.iter().filter(|o| matches!(o, Op::AddTrack { .. })).count();
        ops.push(Op::AddTrack { index: below, track: t });
        Some(id)
    } else {
        None
    };
    let mut at = tl.tracks.iter().find(|t| t.id == video_track).map(Track::end).unwrap_or(Time::ZERO);
    let mut titles = tl.titles.clone();
    let mut markers = tl.markers.clone();
    let mut clips = Vec::new();
    for (i, card) in video.cards.iter().enumerate() {
        let voice = voices.get(i).cloned().flatten();
        let length = match &voice {
            Some(v) => v.duration + Time::from_seconds(GAP_SECONDS),
            None => Time::from_seconds(card_seconds(&card.spoken, video.lang)),
        };
        clips.push(Op::InsertClip { track: video_track.clone(), clip: Clip::new(engine.new_id("clip"), background.id.clone(), at, Time::ZERO, length) });
        let words = if card.on_screen.trim().is_empty() { card.spoken.trim() } else { card.on_screen.trim() };
        let text: String = words.chars().take(200).collect();
        if !text.is_empty() {
            let look = if card.kind == BeatKind::Hook { TitleLook::Hook } else { TitleLook::Banner };
            titles.push(Title {
                id: engine.new_id("title"),
                text,
                start: at,
                duration: length,
                look,
                motion: if i == 0 { TitleMotion::Pop } else { TitleMotion::Slide },
                pin: Default::default(),
            });
        }
        let note: String = card.spoken.trim().chars().take(200).collect();
        if !note.is_empty() {
            markers.push(Marker { id: engine.new_id("marker"), at, label: note });
        }
        if let (Some(v), Some(track)) = (voice, &voice_track) {
            ops.push(Op::AddAsset { asset: v.clone() });
            clips.push(Op::InsertClip { track: track.clone(), clip: Clip::new(engine.new_id("clip"), v.id.clone(), at, Time::ZERO, v.duration) });
        }
        at = at + length;
    }
    ops.extend(clips);
    titles.sort_by_key(|t| t.start);
    markers.sort_by_key(|m| m.at);
    ops.push(Op::SetTitles { titles });
    ops.push(Op::SetMarkers { markers });
    ops
}

/// Reads one card aloud into a WAV (a tone in tests): a Piper voice, or a
/// copied voice ("profile:<id>"). Gives the AI mark for a copied voice.
fn read_aloud(app: &AppHandle, running: &AtomicBool, voice: &str, text: &str, speed: f32, out: &Path) -> Result<Option<qassa_timeline::AiMade>, String> {
    let emit = |stage: &'static str, p: f32| {
        if stage == "download" {
            let _ = app.emit("idea-voice-progress", p);
        }
    };
    crate::tts::read_aloud(app, running, voice, text, speed, out, &emit).map(|r| r.mark)
}

/// Where card `i`'s read voice goes. Named so the ready-to-post check asks
/// for the AI label.
fn card_voice_path(dir: &Path, stamp: &str, i: usize) -> PathBuf {
    dir.join(format!("{IDEA_VOICE_PREFIX}{stamp}-{}.wav", i + 1))
}

/// A card read aloud: its file and, for a copied voice, its AI mark.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadCard {
    pub path: String,
    #[serde(default)]
    pub mark: Option<qassa_timeline::AiMade>,
}

/// Reads each card that has words with `read` (which gives the AI mark of
/// a copied voice), into the voice-overs folder. Stops when `running` goes
/// false (Stop): then, or on any failure, the files read so far are removed
/// and nothing is left behind.
fn read_cards(
    video: &TextVideo,
    dir: &Path,
    stamp: &str,
    running: &AtomicBool,
    read: &mut dyn FnMut(&str, &Path) -> Result<Option<qassa_timeline::AiMade>, String>,
    progress: &mut dyn FnMut(f32),
) -> Result<Vec<Option<ReadCard>>, String> {
    let mut out: Vec<Option<ReadCard>> = Vec::new();
    let mut made: Vec<PathBuf> = Vec::new();
    let result = (|| {
        for (i, card) in video.cards.iter().enumerate() {
            let text = if card.spoken.trim().is_empty() { card.on_screen.trim() } else { card.spoken.trim() };
            if qassa_voice::clean_text(text).is_empty() {
                out.push(None);
                continue;
            }
            let path = card_voice_path(dir, stamp, i);
            let done = read(text, &path);
            made.push(path.clone());
            if !running.load(Ordering::SeqCst) {
                return Err("idea:cancelled".to_owned());
            }
            out.push(Some(ReadCard { path: path.display().to_string(), mark: done? }));
            progress((i + 1) as f32 / video.cards.len().max(1) as f32);
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(out),
        Err(e) => {
            for p in &made {
                let _ = std::fs::remove_file(p);
            }
            Err(e)
        }
    }
}

/// Reads the cards of a text-and-voice video aloud (no voice: nothing to
/// read), before any project is made, to pass to [`idea_text_video`]: a
/// voice on this computer, or a copied voice ("profile:<id>"). It shares
/// "Read aloud"'s switch, so Stop (tts_cancel) stops it and
/// "idea:cancelled" comes back.
#[tauri::command(async)]
pub fn idea_read_cards(app: AppHandle, speaking: State<crate::tts::Speaking>, video: TextVideo) -> Result<Vec<Option<ReadCard>>, String> {
    let Some(id) = &video.voice else { return Ok(vec![None; video.cards.len()]) };
    if qassa_voice::voice(id).is_none() && crate::myvoice::profile_id(id).is_none() {
        return Err("idea:unknownVoice".into());
    }
    let running = speaking.flag();
    if running.swap(true, Ordering::SeqCst) {
        return Err("idea:busy".into());
    }
    let result = crate::basics::made_dir(&app, "voice-overs").and_then(|dir| {
        let stamp = crate::basics::stamp().to_string();
        read_cards(&video, &dir, &stamp, &running, &mut |text, out| read_aloud(&app, &running, id, text, video.speed, out), &mut |p| {
            let _ = app.emit("idea-voice-read", p);
        })
    });
    let stopped = !running.swap(false, Ordering::SeqCst);
    match result {
        // A download stopped part way fails in its own words: it was a Stop.
        Err(_) if stopped => Err("idea:cancelled".into()),
        r => r,
    }
}

/// Puts a text-and-voice draft on the open project's timeline, one undo
/// step. `voices` are the cards read by [`idea_read_cards`]; a copied
/// voice's files get their AI mark in the same step.
#[tauri::command(async)]
pub fn idea_text_video(app: AppHandle, engine: Shared, video: TextVideo, voices: Option<Vec<Option<ReadCard>>>) -> Result<Snapshot, String> {
    if !video.cards.iter().any(|c| !c.spoken.trim().is_empty() || !c.on_screen.trim().is_empty()) {
        return Err("idea:noCards".into());
    }
    let (w, h) = {
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        let s = &engine.timeline().settings;
        (s.width, s.height)
    };
    let stills = crate::basics::made_dir(&app, "stills")?;
    let stamp = crate::basics::stamp();
    let bg_path = stills.join(format!("card-{stamp}.png"));
    let png = qassa_engine::export_png(&gradient(w, h, video.background)).map_err(|e| e.to_string())?;
    std::fs::write(&bg_path, png).map_err(|e| e.to_string())?;
    let mut background = qassa_media::asset_from_file("card", &bg_path).map_err(|e| e.to_string())?;
    let read: Vec<Option<ReadCard>> = voices.unwrap_or_default();
    let mut voices: Vec<Option<Asset>> =
        read.iter().map(|r| r.as_ref().and_then(|r| qassa_media::asset_from_file("voice", &r.path).ok()).filter(|a| a.kind == AssetKind::Audio)).collect();
    let marks: Vec<Option<qassa_timeline::AiMade>> = read.iter().map(|r| r.as_ref().and_then(|r| r.mark.clone())).collect();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    background.id = engine.new_id("asset");
    for v in voices.iter_mut().flatten() {
        v.id = engine.new_id("asset");
    }
    let mut ops = text_video_ops(&mut engine, &video, &background, &voices);
    ops.extend(voices.iter().zip(&marks).filter_map(|(v, m)| Some(Op::SetAiMade { asset: v.as_ref()?.id.clone(), mark: Some(m.clone()?) })));
    engine.apply_ops(IDEA_LABEL, ops).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::Id;

    fn card(kind: BeatKind, spoken: &str, on_screen: &str) -> Card {
        Card { kind, spoken: spoken.into(), on_screen: on_screen.into() }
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
        let ops = text_video_ops(&mut engine, &video, &image("bg"), &[Some(voice("v1", 2.0)), Some(voice("v2", 1.5))]);
        engine.apply_ops(IDEA_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks.len(), 2);
        let starts: Vec<f64> = tl.tracks[0].clips.iter().map(|c| c.start.as_seconds()).collect();
        assert_eq!(starts, vec![0.0, 2.3]);
        let voices: Vec<f64> = tl.tracks[1].clips.iter().map(|c| c.start.as_seconds()).collect();
        assert_eq!(voices, vec![0.0, 2.3]);
        assert_eq!(tl.tracks[1].name, "Voice-over");
        assert_eq!(tl.titles.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), vec!["3 filming tips", "1. Face the window"]);
        assert_eq!(tl.titles[0].look, TitleLook::Hook);
        assert_eq!(tl.titles[1].look, TitleLook::Banner);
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
        let ops = text_video_ops(&mut engine, &video, &image("bg"), &[Some(voice("v1", 1.0))]);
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
        let ops = text_video_ops(&mut engine, &video, &image("bg"), &[None]);
        engine.apply_ops(IDEA_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks.len(), 1, "no voice track without a voice");
        assert!((tl.tracks[0].clips[0].duration.as_seconds() - 4.6).abs() < 1e-6);
        // No words for the screen: the spoken words show.
        assert_eq!(tl.titles[0].text, "one two three four five six seven eight nine ten");
        assert_eq!(card_seconds("قصير", Lang::Ar), 2.0);
    }

    #[test]
    fn backgrounds_fade_from_top_to_bottom() {
        let f = gradient(4, 10, 1);
        assert_eq!(f.data.len(), 4 * 10 * 4);
        assert_eq!(&f.data[..4], &[10, 61, 58, 255]);
        assert_eq!(&f.data[f.data.len() - 4..], &[18, 120, 96, 255]);
    }

    fn spoken(cards: &[&str]) -> TextVideo {
        TextVideo { cards: cards.iter().map(|c| card(BeatKind::Fix, c, "")).collect(), voice: Some("x".into()), speed: 1.0, background: 0, lang: Lang::En }
    }

    #[test]
    fn read_cards_are_named_as_a_computer_voice() {
        let dir = std::env::temp_dir().join(format!("qassa-idea-read-{}", std::process::id())).join("voice-overs");
        std::fs::create_dir_all(&dir).unwrap();
        let running = AtomicBool::new(true);
        let got = read_cards(
            &spoken(&["One.", "  ", "Two."]),
            &dir,
            "s1",
            &running,
            &mut |_, out| std::fs::write(out, "wav").map(|_| None).map_err(|e| e.to_string()),
            &mut |_| {},
        )
        .unwrap();
        assert!(got[1].is_none(), "a card with no words is not read");
        for r in got.iter().flatten() {
            assert!(Path::new(&r.path).exists());
            assert!(qassa_checks::post::is_computer_voice(&r.path), "{} must ask for the AI label", r.path);
        }
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn stop_while_reading_leaves_no_files_behind() {
        let dir = std::env::temp_dir().join(format!("qassa-idea-stop-{}", std::process::id())).join("voice-overs");
        std::fs::create_dir_all(&dir).unwrap();
        let running = AtomicBool::new(true);
        let mut n = 0;
        let mut read = |_: &str, out: &Path| {
            n += 1;
            std::fs::write(out, "wav").map_err(|e| e.to_string())?;
            // Stop is pressed while the second card is read.
            if n == 2 {
                running.store(false, Ordering::SeqCst);
            }
            Ok(None)
        };
        let err = read_cards(&spoken(&["One.", "Two.", "Three."]), &dir, "s2", &running, &mut read, &mut |_| {}).unwrap_err();
        assert_eq!(err, "idea:cancelled");
        assert_eq!(n, 2, "the third card is not read");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "the read files are removed");
        // A failure part way also cleans up.
        let running = AtomicBool::new(true);
        let mut k = 0;
        let mut failing = |_: &str, out: &Path| {
            k += 1;
            std::fs::write(out, "wav").map_err(|e| e.to_string())?;
            if k == 2 {
                Err("no voice".to_owned())
            } else {
                Ok(None)
            }
        };
        assert_eq!(read_cards(&spoken(&["One.", "Two."]), &dir, "s3", &running, &mut failing, &mut |_| {}).unwrap_err(), "no voice");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }
}
