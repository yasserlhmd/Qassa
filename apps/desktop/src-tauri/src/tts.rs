//! Read text aloud: Piper voices on this computer, put on the voice-over
//! track at the playhead (or played first, to hear it).

use crate::basics::made_dir;
use qassa_engine::Engine;
use qassa_timeline::Time;
use qassa_voice::{VoiceError, Voices, VOICES};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Speaking {
    running: Arc<AtomicBool>,
    /// The last thing read for hearing first.
    preview: Arc<Mutex<Option<PathBuf>>>,
}

impl Speaking {
    /// The "still reading" switch, shared with the idea maker's read cards
    /// so one Stop (tts_cancel) stops either, and only one reads at a time.
    pub(crate) fn flag(&self) -> Arc<AtomicBool> {
        self.running.clone()
    }
}

/// `QASSA_FAKE_TTS=1` makes a tone as long as the words would take instead
/// of downloading Piper. For tests.
pub(crate) fn fake() -> bool {
    crate::testing::on("QASSA_FAKE_TTS")
}

fn voices(app: &AppHandle) -> Option<Voices> {
    crate::captions::models_dir(app).map(|d| Voices::new(&d))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    #[serde(flatten)]
    voice: qassa_voice::Voice,
    /// Bytes still to download before it can speak (0: ready).
    missing: u64,
}

/// Piper's voices, or none on a phone: Piper has no Android or iOS build,
/// so reading there would only fail (the idea video then uses "My own
/// voice", like read aloud, which phones hide too).
#[tauri::command]
pub fn tts_voices(app: AppHandle) -> Vec<VoiceInfo> {
    if !piper_here(cfg!(mobile)) {
        return Vec::new();
    }
    let v = voices(&app);
    VOICES
        .iter()
        .map(|voice| VoiceInfo { voice: *voice, missing: if fake() { 0 } else { v.as_ref().map_or(voice.bytes, |v| v.missing_bytes(voice)) } })
        .collect()
}

/// Whether Piper can read on this device.
fn piper_here(phone: bool) -> bool {
    !phone
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "download" or "speak".
    stage: &'static str,
    progress: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    error: Option<String>,
    cancelled: bool,
    /// It was read to hear first (fetch it with tts_preview).
    preview: bool,
    /// A copied voice was asked for but could not read; a voice on this
    /// computer read it instead.
    fell_back: bool,
}

/// Reads `text` with `voice` at `speed`. `voice` is a Piper voice id, or
/// "profile:<id>" for a copied voice ("Read in my voice"), with a Piper
/// voice of the text's language when that can't read. With `at` it goes on
/// the timeline there (one undo step, marked as AI for a copied voice);
/// without, it is kept to hear first. The person's word notes are applied
/// first. Progress comes as "tts-progress", the end as "tts-done".
#[tauri::command]
pub fn tts_speak(app: AppHandle, state: State<Speaking>, text: String, voice: String, speed: f32, at: Option<i64>) -> Result<(), String> {
    if qassa_voice::voice(&voice).is_none() && crate::myvoice::profile_id(&voice).is_none() {
        return Err("Unknown voice.".into());
    }
    if qassa_voice::clean_text(&text).is_empty() {
        return Err(VoiceError::NoText.to_string());
    }
    if state.running.swap(true, Ordering::SeqCst) {
        return Err("Already reading something.".into());
    }
    let (flag, preview) = (state.running.clone(), state.preview.clone());
    std::thread::spawn(move || {
        let result = speak(&app, &flag, &voice, &text, speed, at);
        let stopped = !flag.swap(false, Ordering::SeqCst);
        let done = match result {
            Ok((path, fell_back)) => {
                if at.is_none() {
                    *preview.lock().unwrap_or_else(PoisonError::into_inner) = Some(path);
                }
                Done { error: None, cancelled: false, preview: at.is_none(), fell_back }
            }
            Err(e) if e == VoiceError::Cancelled.to_string() || stopped => Done { error: None, cancelled: true, preview: false, fell_back: false },
            Err(e) => Done { error: Some(e), cancelled: false, preview: false, fell_back: false },
        };
        let _ = app.emit("tts-done", done);
    });
    Ok(())
}

#[tauri::command]
pub fn tts_cancel(state: State<Speaking>) {
    state.running.store(false, Ordering::SeqCst);
}

/// The last text read to hear first, as a WAV.
#[tauri::command]
pub fn tts_preview(state: State<Speaking>) -> Result<Response, String> {
    let path = state.preview.lock().unwrap_or_else(PoisonError::into_inner).clone().ok_or("Nothing was read yet.")?;
    std::fs::read(&path).map(Response::new).map_err(|e| e.to_string())
}

/// What reading aloud made.
pub(crate) struct Read {
    /// Set for a copied voice: the file is marked as made by AI.
    pub mark: Option<qassa_timeline::AiMade>,
    /// A copied voice could not read; a Piper voice did.
    pub fell_back: bool,
}

/// The Piper voice for text in its own language, when a copied voice can't read.
pub(crate) fn fallback_voice(text: &str) -> &'static qassa_voice::Voice {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let arabic = letters.iter().filter(|c| ('\u{0600}'..='\u{06FF}').contains(*c)).count();
    let lang = if !letters.is_empty() && arabic * 2 >= letters.len() { "ar" } else { "en" };
    VOICES.iter().find(|v| v.language == lang).unwrap_or(&VOICES[0])
}

/// Reads `text` (word notes applied here) with voice id `voice` into `out`,
/// a WAV: a copied voice ("profile:<id>", Piper if it can't), or a Piper
/// voice (downloaded first if needed). A tone in tests (`QASSA_FAKE_TTS`
/// for Piper, `QASSA_FAKE_CLONE` for copied voices).
pub(crate) fn read_aloud(
    app: &AppHandle,
    running: &AtomicBool,
    voice: &str,
    text: &str,
    speed: f32,
    out: &std::path::Path,
    emit: &dyn Fn(&'static str, f32),
) -> Result<Read, String> {
    let said = qassa_clone::notes::apply(text, &crate::myvoice::word_notes(app));
    let mut fell_back = false;
    let piper = match crate::myvoice::profile_id(voice) {
        Some(id) => match crate::myvoice::speak_with_profile(app, running, id, &said, out, emit) {
            Ok(mark) => return Ok(Read { mark: Some(mark), fell_back: false }),
            Err(_) if !running.load(Ordering::SeqCst) => return Err(VoiceError::Cancelled.to_string()),
            Err(_) => {
                fell_back = true;
                fallback_voice(&said)
            }
        },
        None => qassa_voice::voice(voice).ok_or("Unknown voice.")?,
    };
    if fake() {
        let words = qassa_voice::clean_text(&said).split_whitespace().count().max(1);
        std::fs::write(out, tone(words as f32 * 0.35 / speed.clamp(0.5, 2.0))).map_err(|e| e.to_string())?;
    } else {
        let voices = voices(app).ok_or_else(|| "no folder to keep voices in".to_string())?;
        if voices.missing_bytes(piper) > 0 {
            let mut last = 0u64;
            voices
                .prepare(piper, &mut |done, total| {
                    if done - last > total / 200 || done >= total {
                        last = done;
                        emit("download", done as f32 / total as f32);
                    }
                    running.load(Ordering::SeqCst)
                })
                .map_err(|e| e.to_string())?;
        }
        emit("speak", 0.0);
        voices.speak(piper, &said, speed, out).map_err(|e| e.to_string())?;
    }
    Ok(Read { mark: None, fell_back })
}

/// The name a read-aloud file gets, from what actually read it: a copied
/// voice ("cloned-", marked as AI) or a computer voice ("spoken-", which the
/// ready-to-post check knows by its name), or a try ("hear-first-").
pub(crate) fn made_name(placed: bool, copied: bool) -> &'static str {
    match (placed, copied) {
        (false, _) => "hear-first",
        (true, true) => "cloned",
        (true, false) => "spoken",
    }
}

fn speak(app: &AppHandle, running: &AtomicBool, voice: &str, text: &str, speed: f32, at: Option<i64>) -> Result<(PathBuf, bool), String> {
    let dir = made_dir(app, "voice-overs")?;
    let n = crate::basics::stamp();
    let reading = dir.join(format!("reading-{n}.wav"));
    let emit = |stage, progress: f32| {
        let _ = app.emit("tts-progress", Progress { stage, progress });
    };
    let read = read_aloud(app, running, voice, text, speed, &reading, &emit).inspect_err(|_| {
        let _ = std::fs::remove_file(&reading);
    })?;
    if !running.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(&reading);
        return Err(VoiceError::Cancelled.to_string());
    }
    // Named after what read it: a copied voice that fell back to a computer
    // voice gives a "spoken-" file, so its AI label is still asked for.
    let out = dir.join(format!("{}-{n}.wav", made_name(at.is_some(), read.mark.is_some())));
    std::fs::rename(&reading, &out).map_err(|e| e.to_string())?;
    if let Some(at) = at {
        let engine = app.state::<Mutex<Engine>>();
        let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        engine.add_spoken_text_marked(&out, Time(at), read.mark).map_err(|e| e.to_string())?;
    }
    Ok((out, read.fell_back))
}

/// A soft tone `seconds` long (16-bit mono WAV at 22.05 kHz), standing in
/// for a voice in tests.
pub(crate) fn tone(seconds: f32) -> Vec<u8> {
    let rate = 22_050u32;
    let n = (seconds * rate as f32) as usize;
    let samples: Vec<f32> = (0..n).map(|i| 0.2 * (i as f32 * 220.0 * std::f32::consts::TAU / rate as f32).sin()).collect();
    crate::basics::mono_wav(&samples, rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_offer_no_piper_voices() {
        assert!(!piper_here(true));
        assert!(piper_here(false));
        assert_eq!(piper_here(cfg!(mobile)), !cfg!(mobile));
    }

    #[test]
    fn a_file_is_named_after_the_voice_that_really_read_it() {
        assert_eq!(made_name(true, true), "cloned");
        // A copied voice that could not read: a computer voice did, so the
        // file is named like one and the ready-to-post check asks for the label.
        assert_eq!(made_name(true, false), "spoken");
        assert!(qassa_checks::post::is_computer_voice(&format!("/a/voice-overs/{}-1.wav", made_name(true, false))));
        assert_eq!(made_name(false, true), "hear-first");
    }

    #[test]
    fn a_copied_voice_that_cannot_read_falls_back_to_the_texts_language() {
        assert_eq!(fallback_voice("أهلاً بكم في قصّة").language, "ar");
        assert_eq!(fallback_voice("Welcome to Qassa").language, "en");
        assert_eq!(fallback_voice("123").language, "en");
        let t = tone(0.5);
        assert_eq!(t.len(), 44 + 2 * 11_025);
    }
}
