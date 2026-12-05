//! Auto captions: download the speech model once, listen to each media file
//! on the timeline, and store the words in the project.

use crate::snapshot;
use qassa_engine::Engine;
use qassa_speech::{DownloadError, SpeechError, Transcriber};
use qassa_timeline::{decode_subtitle_bytes, parse_subtitles, retime_line, transcript_from_cues, AssetKind, AudioSetup, Command, Id, TrackKind, Transcript};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

/// Set while captions are being made; clearing it cancels.
#[derive(Default)]
pub struct Captioning(Arc<AtomicBool>);

/// `QASSA_FAKE_SPEECH=1` uses the stand-in transcriber: no model, numbered
/// words. For tests and for trying the flow offline.
pub(crate) fn fake() -> bool {
    std::env::var_os("QASSA_FAKE_SPEECH").is_some_and(|v| v == "1")
}

pub(crate) fn models_dir(app: &AppHandle) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("QASSA_MODELS_DIR") {
        return Some(dir.into());
    }
    Some(app.path().app_data_dir().ok()?.join("models"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelState {
    ready: bool,
    bytes: u64,
}

#[tauri::command]
pub fn captions_model(app: AppHandle) -> ModelState {
    let model = crate::models::speech_model(&app);
    let ready = fake() || models_dir(&app).is_some_and(|d| model.is_ready_in(&d));
    ModelState { ready, bytes: model.bytes }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "download" or "listen".
    stage: &'static str,
    progress: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    error: Option<String>,
    cancelled: bool,
    /// How many words were found.
    words: usize,
}

/// Media files on the timeline that can be heard and have no words yet.
fn to_transcribe(engine: &Engine) -> Vec<(Id, String, AudioSetup)> {
    let tl = engine.timeline();
    let mut out: Vec<(Id, String, AudioSetup)> = Vec::new();
    for track in tl.tracks.iter().filter(|t| !t.muted) {
        for clip in &track.clips {
            let Some(a) = tl.assets.get(&clip.asset) else { continue };
            let audible = a.has_audio && (track.kind == TrackKind::Audio || a.kind == AssetKind::Video);
            if audible && !tl.transcripts.contains_key(&a.id) && !out.iter().any(|(id, ..)| id == &a.id) {
                out.push((a.id.clone(), a.path.clone(), a.audio));
            }
        }
    }
    out
}

/// Starts making captions in the background. Progress arrives as
/// "captions-progress" events and the end as "captions-done".
#[tauri::command]
pub fn add_captions(app: AppHandle, running: State<Captioning>, language: Option<String>) -> Result<(), String> {
    if running.0.swap(true, Ordering::SeqCst) {
        return Err("Captions are already being made.".into());
    }
    let flag = running.0.clone();
    std::thread::spawn(move || {
        let result = make_captions(&app, &flag, language.as_deref());
        flag.store(false, Ordering::SeqCst);
        let done = match result {
            Ok(words) => Done { error: None, cancelled: false, words },
            Err(Failure::Cancelled) => Done { error: None, cancelled: true, words: 0 },
            Err(Failure::Message(m)) => Done { error: Some(m), cancelled: false, words: 0 },
        };
        let _ = app.emit("captions-done", done);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_captions(running: State<Captioning>) {
    running.0.store(false, Ordering::SeqCst);
}

enum Failure {
    Cancelled,
    Message(String),
}

impl From<SpeechError> for Failure {
    fn from(e: SpeechError) -> Failure {
        match e {
            SpeechError::Cancelled => Failure::Cancelled,
            e => Failure::Message(e.to_string()),
        }
    }
}

fn make_captions(app: &AppHandle, running: &AtomicBool, language: Option<&str>) -> Result<usize, Failure> {
    let engine = app.state::<Mutex<Engine>>();
    let files = to_transcribe(&engine.lock().unwrap_or_else(PoisonError::into_inner));
    if files.is_empty() {
        return Err(Failure::Message("There is no speech on the timeline to caption.".into()));
    }
    let emit = |stage, progress: f32| {
        let _ = app.emit("captions-progress", Progress { stage, progress });
    };

    let mut transcriber: Box<dyn Transcriber> = if fake() { Box::new(qassa_speech::FakeTranscriber) } else { load_model(app, running, &emit)? };
    // The person's word notes: names spelled their way.
    let notes = crate::myvoice::word_notes(app);
    transcriber.set_hint(&qassa_clone::notes::hint(&notes));

    let mut found = Vec::new();
    let n = files.len() as f32;
    for (i, (asset, path, setup)) in files.iter().enumerate() {
        let mut last = -1.0f32;
        let mut report = |p: f32| {
            let overall = (i as f32 + p.clamp(0.0, 1.0)) / n;
            if overall - last >= 0.01 || p >= 1.0 {
                last = overall;
                emit("listen", overall);
            }
            running.load(Ordering::SeqCst)
        };
        let mut transcript = qassa_speech::transcribe_file_with(path, *setup, transcriber.as_mut(), language, &mut report)?;
        qassa_clone::notes::respell(&mut transcript.words, &notes);
        found.push((asset.clone(), transcript));
    }
    let words = found.iter().map(|(_, t): &(Id, Transcript)| t.words.len()).sum();
    if words == 0 {
        return Err(Failure::Message("No speech was heard.".into()));
    }
    engine.lock().unwrap_or_else(PoisonError::into_inner).execute(&Command::AddCaptions { transcripts: found }).map_err(|e| Failure::Message(e.to_string()))?;
    Ok(words)
}

#[cfg(feature = "whisper")]
fn load_model(app: &AppHandle, running: &AtomicBool, emit: &dyn Fn(&'static str, f32)) -> Result<Box<dyn Transcriber>, Failure> {
    let dir = models_dir(app).ok_or_else(|| Failure::Message("No folder to keep the speech model in.".into()))?;
    let model = crate::models::speech_model(app);
    if !model.is_ready_in(&dir) {
        let mut last = 0u64;
        qassa_speech::download_model(&model, model.url, &dir, &mut |done, total| {
            if done - last > total / 200 || done == total {
                last = done;
                emit("download", done as f32 / total as f32);
            }
            running.load(Ordering::SeqCst)
        })
        .map_err(|e| match e {
            DownloadError::Cancelled => Failure::Cancelled,
            e => Failure::Message(e.to_string()),
        })?;
    }
    emit("listen", 0.0);
    Ok(Box::new(qassa_speech::WhisperTranscriber::load(model.path_in(&dir))?))
}

#[cfg(not(feature = "whisper"))]
fn load_model(_: &AppHandle, _: &AtomicBool, _: &dyn Fn(&'static str, f32)) -> Result<Box<dyn Transcriber>, Failure> {
    let _ = DownloadError::Cancelled;
    Err(Failure::Message("This build of Qassa has no speech recognition.".into()))
}

/// One caption as the panel shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionLine {
    asset: Id,
    /// Index of the first word in the asset's transcript, and how many.
    first: usize,
    count: usize,
    start: i64,
    end: i64,
    text: String,
}

#[tauri::command]
pub fn caption_lines(engine: crate::Shared) -> Vec<CaptionLine> {
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine
        .timeline()
        .caption_pages()
        .into_iter()
        .map(|p| CaptionLine {
            asset: p.words[0].asset.clone(),
            first: p.words[0].index,
            count: p.words.len(),
            start: p.start.0,
            end: p.end.0,
            text: p.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "),
        })
        .collect()
}

/// Replaces the words of one caption with corrected text, keeping its timing.
/// Empty text removes the caption.
#[tauri::command]
pub fn edit_caption_line(engine: crate::Shared, asset: Id, first: usize, count: usize, text: String) -> Result<crate::Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let old = engine.timeline().transcripts.get(&asset).ok_or("These captions are gone.")?.clone();
    if first + count > old.words.len() || count == 0 {
        return Err("These captions changed; please try again.".into());
    }
    let mut words = old.words[..first].to_vec();
    words.extend(retime_line(&old.words[first..first + count], &text));
    words.extend_from_slice(&old.words[first + count..]);
    let transcript = Transcript { language: old.language, words };
    engine.execute(&Command::EditCaptions { asset, transcript }).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

/// Reads an SRT or WebVTT file as the captions of the first video with
/// sound on the timeline (times in that file's own time, as subtitle files are made).
/// One undo step; captions made before for that file are replaced.
#[tauri::command]
pub fn import_subtitles(engine: crate::Shared, path: String) -> Result<crate::Snapshot, String> {
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let cues = parse_subtitles(&decode_subtitle_bytes(&bytes)).map_err(|_| "This file has no subtitles Qassa can read (SRT or VTT).".to_string())?;
    let transcript = transcript_from_cues(&cues);
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let tl = engine.timeline();
    let asset = tl
        .tracks
        .iter()
        .filter(|t| !t.muted)
        .flat_map(|t| t.clips.iter().map(move |c| (t, c)))
        .filter(|(t, c)| tl.assets.get(&c.asset).is_some_and(|a| a.has_audio && (t.kind == TrackKind::Audio || a.kind == AssetKind::Video)))
        // A video with sound first: music or a voice-over on an audio track
        // is not what a subtitles file is timed to.
        .min_by_key(|(_, c)| (tl.assets.get(&c.asset).is_none_or(|a| a.kind != AssetKind::Video), c.start))
        .map(|(_, c)| c.asset.clone())
        .ok_or("Add a video with speech first, then its subtitles.")?;
    engine.execute(&Command::AddCaptions { transcripts: vec![(asset, transcript)] }).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}
