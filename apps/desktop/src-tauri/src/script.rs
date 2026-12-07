//! Script-true captions: after a teleprompter take, the captions use the
//! script's own words (Arabic spelling, punctuation) on the speech's timing,
//! the lines that were skipped or misread are listed, and a new take of just
//! those lines is spliced in where they belong, as one undo step.
//!
//! The teleprompter keeps each take's script beside the recording
//! ("take.webm.script.txt"), so the script is known without asking.
//!
//! Errors the panel words itself are codes, "script:<code>".

use crate::{snapshot, Shared, Snapshot};
use qassa_engine::Engine;
use qassa_speech::align::{align, line_reports, script_true_words, script_words, split_take, LineStatus};
use qassa_timeline::{retime_line, Asset, AssetKind, Clip, Command, Id, Op, Time, TrackKind, Transcript, Word};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use tauri::AppHandle;

pub const SPLICE_LABEL: &str = "Re-record lines";

fn code(c: &str) -> String {
    format!("script:{c}")
}

/// Where a take's script is kept: next to it, "<file>.script.txt".
pub fn sidecar(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".script.txt");
    path.with_file_name(name)
}

/// Keeps the script a teleprompter take was read from, beside the take.
#[tauri::command(async)]
pub fn script_remember(path: String, script: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.is_file() || script.trim().is_empty() {
        return Ok(());
    }
    std::fs::write(sidecar(&path), script.trim()).map_err(|e| e.to_string())
}

/// A file on the timeline someone speaks in.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Take {
    asset: Id,
    path: String,
    /// The script it was read from, when the teleprompter kept it.
    script: Option<String>,
    /// Captions were made for it.
    has_words: bool,
}

/// Every file with speech on the timeline, in timeline order.
#[tauri::command]
pub fn script_takes(engine: Shared) -> Vec<Take> {
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    takes(&engine)
}

fn takes(engine: &Engine) -> Vec<Take> {
    let tl = engine.timeline();
    let mut clips: Vec<&Clip> = tl.tracks.iter().filter(|t| !t.muted).flat_map(|t| t.clips.iter()).collect();
    clips.sort_by_key(|c| c.start);
    let mut out: Vec<Take> = Vec::new();
    for c in clips {
        let Some(a) = tl.assets.get(&c.asset) else { continue };
        if !a.has_audio || a.kind == AssetKind::Image || out.iter().any(|t| t.asset == a.id) {
            continue;
        }
        let script = std::fs::read_to_string(sidecar(Path::new(&a.path))).ok().filter(|s| !s.trim().is_empty());
        out.push(Take { asset: a.id.clone(), path: a.path.clone(), script, has_words: tl.transcripts.get(&a.id).is_some_and(|t| !t.words.is_empty()) });
    }
    out
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineView {
    index: usize,
    text: String,
    /// "good", "unclear" or "skipped".
    status: &'static str,
    said: usize,
    words: usize,
    /// Where the line is in the take's own time (ticks).
    from: i64,
    to: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptResult {
    snap: Snapshot,
    lines: Vec<LineView>,
    /// Caption words whose text changed to the script's.
    changed: usize,
}

fn status(s: LineStatus) -> &'static str {
    match s {
        LineStatus::Good => "good",
        LineStatus::Unclear => "unclear",
        LineStatus::Skipped => "skipped",
    }
}

/// The captions in the script's words, and how each line went.
pub fn script_words_for(transcript: &Transcript, script: &str, length: Time) -> (Vec<Word>, Vec<LineView>) {
    let (lines, words) = script_words(script);
    let pairs = align(&words, &transcript.words);
    let new_words = script_true_words(&words, &transcript.words, &pairs);
    let reports = line_reports(&lines, &words, &transcript.words, &pairs, length);
    let views = reports
        .into_iter()
        .map(|r| LineView { index: r.index, text: r.text, status: status(r.status), said: r.said, words: r.words, from: r.from.0, to: r.to.0 })
        .collect();
    (new_words, views)
}

/// Puts the script's words on an asset's captions (one undo step) and says
/// which lines were skipped or unclear. The matching runs without the
/// project locked (a long take against a long script takes a while); if the
/// captions changed meanwhile, it matches again.
#[tauri::command(async)]
pub fn script_captions(engine: Shared, asset: Id, script: String) -> Result<ScriptResult, String> {
    if script_words(&script).1.is_empty() {
        return Err(code("noScript"));
    }
    for _ in 0..3 {
        let (transcript, length) = {
            let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
            let tl = engine.timeline();
            let transcript = tl.transcripts.get(&asset).filter(|t| !t.words.is_empty()).cloned().ok_or_else(|| code("noWords"))?;
            (transcript, tl.assets.get(&asset).map_or(Time::ZERO, |a| a.duration))
        };
        let (words, lines) = script_words_for(&transcript, &script, length);
        let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(result) = put_script_words(&mut engine, &asset, &transcript, words, lines)? {
            return Ok(result);
        }
    }
    Err(code("changed"))
}

/// Puts the matched words on the captions, or None when the captions are no
/// longer the ones they were matched against (an edit while matching).
fn put_script_words(engine: &mut Engine, asset: &Id, matched: &Transcript, words: Vec<Word>, lines: Vec<LineView>) -> Result<Option<ScriptResult>, String> {
    if engine.timeline().transcripts.get(asset) != Some(matched) {
        return Ok(None);
    }
    let changed = words.iter().zip(&matched.words).filter(|(a, b)| a.text != b.text.trim()).count() + words.len().abs_diff(matched.words.len());
    if changed > 0 && !words.is_empty() {
        let transcript = Transcript { language: matched.language.clone(), words };
        engine.execute(&Command::EditCaptions { asset: asset.clone(), transcript }).map_err(|e| e.to_string())?;
    }
    Ok(Some(ScriptResult { snap: snapshot(engine), lines, changed }))
}

/// One line to film again: its words and where it is in the old take.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpliceLine {
    pub text: String,
    pub from: i64,
    pub to: i64,
}

/// A stretch of the old take (`from`..`to`, empty for a skipped line) that
/// becomes `take_in`..`take_out` of the new take.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Replace {
    pub from: Time,
    pub to: Time,
    pub take_in: Time,
    pub take_out: Time,
}

/// Hears the new take, if speech recognition can run without a download.
pub(crate) fn hear(app: &AppHandle, path: &str, language: Option<&str>) -> Vec<Word> {
    let mut transcriber: Box<dyn qassa_speech::Transcriber> = if crate::captions::fake() {
        Box::new(qassa_speech::FakeTranscriber)
    } else {
        match ready_model(app) {
            Some(t) => t,
            None => return Vec::new(),
        }
    };
    qassa_speech::transcribe_file(path, transcriber.as_mut(), language, &mut |_| true).map(|t| t.words).unwrap_or_default()
}

#[cfg(feature = "whisper")]
fn ready_model(app: &AppHandle) -> Option<Box<dyn qassa_speech::Transcriber>> {
    let dir = crate::captions::models_dir(app)?;
    let model = crate::models::speech_model(app);
    if !model.is_ready_in(&dir) {
        return None;
    }
    qassa_speech::WhisperTranscriber::load(model.path_in(&dir)).ok().map(|t| Box::new(t) as Box<dyn qassa_speech::Transcriber>)
}

#[cfg(not(feature = "whisper"))]
fn ready_model(_: &AppHandle) -> Option<Box<dyn qassa_speech::Transcriber>> {
    None
}

/// The new take's captions: the lines' own words on its speech, or spread
/// over each line's stretch when it could not be heard line by line.
pub fn take_words(lines: &[String], heard: &[Word], parts: &[(Time, Time)]) -> Vec<Word> {
    let (script_lines, words) = script_words(&lines.join("\n"));
    let pairs = align(&words, heard);
    let reports = line_reports(&script_lines, &words, heard, &pairs, parts.last().map_or(Time::ZERO, |p| p.1));
    if !heard.is_empty() && reports.iter().all(|r| r.status != LineStatus::Skipped) {
        return script_true_words(&words, heard, &pairs);
    }
    lines.iter().zip(parts).flat_map(|(text, (a, b))| retime_line(&[Word::new("x", *a, (*b).max(*a + Time(1)))], text)).collect()
}

/// Splices pieces of the new take into every clip of `asset` that shows
/// the stretches being replaced: the old stretch comes out, the new piece
/// goes in, and later clips on that track move to make room (or close up).
/// Each stretch is used once, in the first clip (in timeline order) that
/// holds its start. Returns the ops and how many stretches found a place.
pub fn splice_ops(engine: &mut Engine, asset: &Id, take: &Asset, mut reps: Vec<Replace>) -> (Vec<Op>, usize) {
    reps.sort_by_key(|r| r.from);
    let tl = engine.timeline().clone();
    let mut used = vec![false; reps.len()];
    let mut removes = Vec::new();
    let mut inserts: Vec<(Id, Clip)> = Vec::new();
    for track in &tl.tracks {
        let mut shift = Time::ZERO;
        for clip in &track.clips {
            let (src_in, src_out) = (clip.source_in, clip.source_out());
            let mine: Vec<usize> = if clip.asset == *asset {
                (0..reps.len()).filter(|&i| !used[i] && reps[i].from >= src_in && reps[i].from <= src_out).collect()
            } else {
                Vec::new()
            };
            if mine.is_empty() {
                if shift != Time::ZERO {
                    removes.push(Op::RemoveClip { clip: clip.id.clone() });
                    let mut moved = clip.clone();
                    moved.start = clip.start + shift;
                    inserts.push((track.id.clone(), moved));
                }
                continue;
            }
            let mut at = clip.start + shift;
            let mut cursor = src_in;
            let mut pieces: Vec<Clip> = Vec::new();
            let own_piece = |engine: &mut Engine, pieces: &mut Vec<Clip>, at: &mut Time, a: Time, b: Time| {
                let mut c = clip.clone();
                if !pieces.is_empty() {
                    c.id = engine.new_id("clip");
                    c.transition = None;
                }
                c.start = *at;
                c.source_in = a;
                c.duration = clip.unscaled(b - a);
                *at = *at + c.duration;
                pieces.push(c);
            };
            for i in mine {
                used[i] = true;
                let r = reps[i];
                let a = r.from.max(cursor);
                let b = r.to.min(src_out).max(a);
                if a > cursor {
                    own_piece(engine, &mut pieces, &mut at, cursor, a);
                }
                if r.take_out > r.take_in {
                    let mut c = Clip::new(engine.new_id("clip"), take.id.clone(), at, r.take_in, r.take_out - r.take_in);
                    // The new take looks and sounds like the old one.
                    c.volume = clip.volume;
                    c.framing = clip.framing.clone();
                    c.look = clip.look.clone();
                    c.picture = clip.picture.clone();
                    c.layout = clip.layout;
                    c.clean_voice = clip.clean_voice;
                    c.voice = clip.voice;
                    if pieces.is_empty() {
                        c.transition = clip.transition.clone();
                    }
                    at = at + c.duration;
                    pieces.push(c);
                }
                cursor = b;
            }
            if cursor < src_out {
                own_piece(engine, &mut pieces, &mut at, cursor, src_out);
            }
            removes.push(Op::RemoveClip { clip: clip.id.clone() });
            shift = shift + (at - (clip.start + shift)) - clip.duration;
            inserts.extend(pieces.into_iter().map(|c| (track.id.clone(), c)));
        }
    }
    let placed = used.iter().filter(|u| **u).count();
    if placed == 0 {
        return (Vec::new(), 0);
    }
    let mut ops = vec![Op::AddAsset { asset: take.clone() }];
    ops.extend(removes);
    inserts.sort_by_key(|(_, c)| c.start);
    ops.extend(inserts.into_iter().map(|(track, clip)| Op::InsertClip { track, clip }));
    (ops, placed)
}

/// Splices a new take of the listed lines into the old take, one undo step.
#[tauri::command(async)]
pub fn script_splice(app: AppHandle, engine: Shared, asset: Id, lines: Vec<SpliceLine>, take: String) -> Result<Snapshot, String> {
    if lines.is_empty() {
        return Err(code("noLines"));
    }
    let mut new_asset = qassa_media::asset_from_file("take", &take).map_err(|e| format!("{}|{e}", code("takeOpen")))?;
    if new_asset.kind != AssetKind::Video && new_asset.kind != AssetKind::Audio {
        return Err(code("takeOpen"));
    }
    let language = {
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        engine.timeline().transcripts.get(&asset).map(|t| t.language.clone())
    };
    // Listening is slow: done before the project is locked.
    let heard = hear(&app, &take, language.as_deref());
    let texts: Vec<String> = lines.iter().map(|l| l.text.clone()).collect();
    let parts = split_take(&texts, &heard, new_asset.duration);
    let words = take_words(&texts, &heard, &parts);
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    if !engine.timeline().assets.contains_key(&asset) {
        return Err(code("gone"));
    }
    new_asset.id = engine.new_id("asset");
    let reps = lines.iter().zip(&parts).map(|(l, (a, b))| Replace { from: Time(l.from), to: Time(l.to.max(l.from)), take_in: *a, take_out: *b }).collect();
    let on_video = engine.timeline().tracks.iter().any(|t| t.kind == TrackKind::Video && t.clips.iter().any(|c| c.asset == asset));
    if new_asset.kind == AssetKind::Audio && on_video {
        return Err(code("takeSound"));
    }
    let (mut ops, placed) = splice_ops(&mut engine, &asset, &new_asset, reps);
    if placed == 0 {
        return Err(code("notOnTimeline"));
    }
    if !words.is_empty() {
        let language = language.unwrap_or_else(|| "und".into());
        ops.insert(1, Op::SetTranscript { asset: new_asset.id.clone(), transcript: Some(Transcript { language, words }) });
    }
    engine.apply_ops(SPLICE_LABEL, ops).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::Track;

    fn video(id: &str, path: &str, seconds: f64) -> Asset {
        Asset {
            id: Id::new(id),
            kind: AssetKind::Video,
            path: path.into(),
            duration: Time::from_seconds(seconds),
            width: 640,
            height: 360,
            has_audio: true,
            audio: Default::default(),
        }
    }

    /// One track: the 10 s take from 0 s, then a 2 s outro clip.
    fn engine_with_take() -> Engine {
        let mut engine = Engine::default();
        let mut track = Track::new("v1", TrackKind::Video);
        track.clips.push(Clip::new("c1", "take", Time::ZERO, Time::ZERO, Time::from_seconds(10.0)));
        track.clips.push(Clip::new("c2", "outro", Time::from_seconds(10.0), Time::ZERO, Time::from_seconds(2.0)));
        let ops = vec![
            Op::AddAsset { asset: video("take", "/t/take.webm", 10.0) },
            Op::AddAsset { asset: video("outro", "/t/outro.mp4", 2.0) },
            Op::AddTrack { index: 0, track },
        ];
        engine.apply_ops("setup", ops).unwrap();
        engine
    }

    fn secs(t: Time) -> f64 {
        (t.as_seconds() * 100.0).round() / 100.0
    }

    #[test]
    fn a_misread_stretch_is_replaced_and_later_clips_move() {
        let mut engine = engine_with_take();
        let new = video("asset9", "/t/retake.webm", 3.0);
        let reps =
            vec![Replace { from: Time::from_seconds(4.0), to: Time::from_seconds(6.0), take_in: Time::from_seconds(0.5), take_out: Time::from_seconds(3.0) }];
        let (ops, placed) = splice_ops(&mut engine, &Id::new("take"), &new, reps);
        assert_eq!(placed, 1);
        engine.apply_ops(SPLICE_LABEL, ops).unwrap();
        let clips = &engine.timeline().tracks[0].clips;
        let got: Vec<(&str, f64, f64, f64)> = clips.iter().map(|c| (c.asset.0.as_str(), secs(c.start), secs(c.source_in), secs(c.duration))).collect();
        assert_eq!(got, vec![("take", 0.0, 0.0, 4.0), ("asset9", 4.0, 0.5, 2.5), ("take", 6.5, 6.0, 4.0), ("outro", 10.5, 0.0, 2.0)]);
        // The first piece keeps the clip's id; one undo puts it all back.
        assert_eq!(clips[0].id, Id::new("c1"));
        assert!(engine.undo());
        let back: Vec<f64> = engine.timeline().tracks[0].clips.iter().map(|c| secs(c.start)).collect();
        assert_eq!(back, vec![0.0, 10.0]);
        assert!(!engine.timeline().assets.contains_key(&Id::new("asset9")));
    }

    #[test]
    fn a_skipped_line_is_put_in_at_its_place_and_two_lines_go_in_one_step() {
        let mut engine = engine_with_take();
        let new = video("asset9", "/t/retake.webm", 4.0);
        let reps = vec![
            // Inserted where the skipped line belongs.
            Replace { from: Time::from_seconds(2.0), to: Time::from_seconds(2.0), take_in: Time::ZERO, take_out: Time::from_seconds(1.5) },
            // Replaces 8 s to 9 s with 1.5 s to 4 s.
            Replace { from: Time::from_seconds(8.0), to: Time::from_seconds(9.0), take_in: Time::from_seconds(1.5), take_out: Time::from_seconds(4.0) },
        ];
        let (ops, placed) = splice_ops(&mut engine, &Id::new("take"), &new, reps);
        assert_eq!(placed, 2);
        engine.apply_ops(SPLICE_LABEL, ops).unwrap();
        let got: Vec<(&str, f64, f64)> = engine.timeline().tracks[0].clips.iter().map(|c| (c.asset.0.as_str(), secs(c.start), secs(c.duration))).collect();
        assert_eq!(got, vec![("take", 0.0, 2.0), ("asset9", 2.0, 1.5), ("take", 3.5, 6.0), ("asset9", 9.5, 2.5), ("take", 12.0, 1.0), ("outro", 13.0, 2.0)]);
        assert_eq!(engine.editor().undo_label(), Some(SPLICE_LABEL));
    }

    #[test]
    fn a_stretch_no_clip_shows_is_not_placed() {
        let mut engine = engine_with_take();
        let new = video("asset9", "/t/retake.webm", 1.0);
        let reps = vec![Replace { from: Time::from_seconds(20.0), to: Time::from_seconds(21.0), take_in: Time::ZERO, take_out: Time::from_seconds(1.0) }];
        let (ops, placed) = splice_ops(&mut engine, &Id::new("take"), &new, reps);
        assert_eq!(placed, 0);
        assert!(ops.is_empty());
    }

    #[test]
    fn the_scripts_words_go_on_the_captions_and_lines_are_reported() {
        let words: Vec<Word> = ["word1", "word2", "word3", "um", "word5"]
            .iter()
            .enumerate()
            .map(|(i, w)| Word::new(*w, Time::from_seconds(i as f64), Time::from_seconds(i as f64 + 0.5)))
            .collect();
        let transcript = Transcript { language: "en".into(), words };
        let (new, lines) = script_words_for(&transcript, "Word1, word2!\nWord3 word5.\nNever said at all.", Time::from_seconds(5.0));
        let texts: Vec<&str> = new.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, vec!["Word1,", "word2!", "Word3", "um", "word5."]);
        let st: Vec<&str> = lines.iter().map(|l| l.status).collect();
        assert_eq!(st, vec!["good", "good", "skipped"]);
        assert_eq!(lines[2].from, Time::from_seconds(4.5).0);
    }

    #[test]
    fn a_retake_not_heard_line_by_line_gets_words_spread_over_each_part() {
        let parts = vec![(Time::ZERO, Time::from_seconds(1.0)), (Time::from_seconds(1.0), Time::from_seconds(3.0))];
        let words = take_words(&["Never said.".into(), "Also missed here.".into()], &[], &parts);
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, vec!["Never", "said.", "Also", "missed", "here."]);
        assert!(words[2].start >= Time::from_seconds(1.0));
        assert!(words.last().unwrap().end <= Time::from_seconds(3.0));
    }

    #[test]
    fn the_script_sidecar_sits_beside_the_take() {
        assert_eq!(sidecar(Path::new("/r/Take 1.webm")), PathBuf::from("/r/Take 1.webm.script.txt"));
    }

    #[test]
    fn script_words_are_not_put_on_captions_that_changed_while_matching() {
        let mut engine = engine_with_take();
        let heard = Transcript {
            language: "en".into(),
            words: vec![Word::new("helo", Time::ZERO, Time::from_seconds(0.5)), Word::new("world", Time::from_seconds(0.5), Time::from_seconds(1.0))],
        };
        engine.execute(&Command::EditCaptions { asset: Id::new("take"), transcript: heard.clone() }).unwrap();
        let (words, lines) = script_words_for(&heard, "Hello world", Time::from_seconds(10.0));
        // Someone fixed a caption by hand while the script was being matched.
        let mut edited = heard.clone();
        edited.words[1].text = "there".into();
        engine.execute(&Command::EditCaptions { asset: Id::new("take"), transcript: edited.clone() }).unwrap();
        let depth = engine.editor().undo_depth();
        assert!(put_script_words(&mut engine, &Id::new("take"), &heard, words.clone(), lines.clone()).unwrap().is_none());
        assert_eq!(engine.timeline().transcripts.get(&Id::new("take")), Some(&edited), "the hand edit stays");
        assert_eq!(engine.editor().undo_depth(), depth);
        // Matched against the captions as they are, the words go on in one step.
        let (words, lines) = script_words_for(&edited, "Hello world", Time::from_seconds(10.0));
        let done = put_script_words(&mut engine, &Id::new("take"), &edited, words, lines).unwrap().unwrap();
        assert!(done.changed > 0);
        assert_eq!(engine.editor().undo_depth(), depth + 1);
        assert_eq!(engine.timeline().transcripts[&Id::new("take")].words[0].text, "Hello");
    }
}
