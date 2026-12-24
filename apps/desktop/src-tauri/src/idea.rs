//! Make a video from an idea: the questions and plan (rules, in qassa-ads),
//! and the no-filming way: a text-and-voice draft, each part of the script
//! a scene (its words over a painted background or a photo) read by a voice
//! on this computer with captions, or left for the person's own voice-over. Filmed takes use the ad maker's
//! draft (`ads_draft`).

use crate::{snapshot, Shared, Snapshot};
use qassa_ads::{idea_answer, idea_check, idea_plan, idea_questions, IdeaBrief, IdeaPlan, Issue, Lang, Question, Script};
use qassa_draft::{backdrop, text_video_ops, Files, TextVideo, IDEA_LABEL};
use qassa_timeline::{Asset, AssetKind, Op, Transcript};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use tauri::{AppHandle, Emitter, State};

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

/// The words of a read card, timed: as heard where the captions model is
/// here, else spread over the sound.
fn card_transcript(app: &AppHandle, video: &TextVideo, card: usize, voice: &Asset) -> Option<Transcript> {
    let language = if video.lang == Lang::En { "en" } else { "ar" };
    let card = video.cards.get(card)?;
    let text = if card.spoken.trim().is_empty() { &card.on_screen } else { &card.spoken };
    let heard = crate::script::hear(app, &voice.path, Some(language));
    let words = crate::scenes::words_for(std::slice::from_ref(text), &heard, voice.duration, false);
    Some(Transcript { language: language.into(), words })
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
    let mut files = Files::default();
    for i in 0..video.cards.len() {
        // Soft light has no fine detail: half the size looks the same.
        let png = qassa_engine::export_png(&backdrop(w / 2, h / 2, video.background, i)).map_err(|e| e.to_string())?;
        let path = stills.join(format!("card-{stamp}-{}.png", i + 1));
        std::fs::write(&path, png).map_err(|e| e.to_string())?;
        files.backdrops.push(qassa_media::asset_from_file("card", &path).map_err(|e| e.to_string())?);
    }
    // A photo that is gone or unreadable is left out: its card keeps its background.
    let photo = |path: &str| qassa_media::asset_from_file("photo", path).ok().filter(|a| a.kind == AssetKind::Image);
    files.pictures = video.cards.iter().map(|c| photo(&c.picture.as_ref()?.path)).collect();
    let read: Vec<Option<ReadCard>> = voices.unwrap_or_default();
    for (i, r) in read.iter().enumerate() {
        let voice = r.as_ref().and_then(|r| qassa_media::asset_from_file("voice", &r.path).ok()).filter(|a| a.kind == AssetKind::Audio);
        files.voices.push(voice.map(|v| {
            let words = card_transcript(&app, &video, i, &v);
            (v, words)
        }));
    }
    let marks: Vec<Option<qassa_timeline::AiMade>> = read.iter().map(|r| r.as_ref().and_then(|r| r.mark.clone())).collect();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    files.name(&mut engine);
    let mut ops = text_video_ops(&mut engine, &video, &files);
    ops.extend(files.voices.iter().zip(&marks).filter_map(|(v, m)| Some(Op::SetAiMade { asset: v.as_ref()?.0.id.clone(), mark: Some(m.clone()?) })));
    engine.apply_ops(IDEA_LABEL, ops).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_ads::BeatKind;
    use qassa_draft::Card;

    fn card(kind: BeatKind, spoken: &str, on_screen: &str) -> Card {
        Card { kind, spoken: spoken.into(), on_screen: on_screen.into(), icon: None, picture: None }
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
