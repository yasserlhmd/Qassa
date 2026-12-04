//! Translate captions into another language, on this computer (or with the
//! person's own AI service when they set one), then show them.

use crate::shorts::{fake, local_thinker};
use qassa_director::translate::{translate_transcript, LANGUAGES};
use qassa_director::{ThinkError, Thinker};
use qassa_engine::Engine;
use qassa_timeline::{Command, Id, Transcript};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Translating(Arc<AtomicBool>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "download" or "translate".
    stage: &'static str,
    progress: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    error: Option<String>,
    cancelled: bool,
}

/// Starts translating every transcript into `to` (an ISO 639-1 code).
/// Progress comes as "translate-progress", the end as "translate-done";
/// the translation is then shown, as one undo step.
#[tauri::command]
pub fn translate_captions(app: AppHandle, running: State<Translating>, to: String) -> Result<(), String> {
    if !LANGUAGES.contains(&to.as_str()) {
        return Err(format!("Qassa can't translate into {to} yet."));
    }
    if running.0.swap(true, Ordering::SeqCst) {
        return Err("Already translating.".into());
    }
    let flag = running.0.clone();
    std::thread::spawn(move || {
        let result = translate(&app, &flag, &to);
        let stopped = !flag.swap(false, Ordering::SeqCst);
        let done = match result {
            Ok(()) => Done { error: None, cancelled: false },
            Err(ThinkError::Cancelled) => Done { error: None, cancelled: true },
            Err(_) if stopped => Done { error: None, cancelled: true },
            Err(e) => Done { error: Some(e.to_string()), cancelled: false },
        };
        let _ = app.emit("translate-done", done);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_translate(running: State<Translating>) {
    running.0.store(false, Ordering::SeqCst);
}

fn translate(app: &AppHandle, running: &AtomicBool, to: &str) -> Result<(), ThinkError> {
    let transcripts: Vec<(Id, Transcript)> = {
        let engine = app.state::<Mutex<Engine>>();
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        engine.timeline().transcripts.iter().map(|(a, t)| (a.clone(), t.clone())).collect()
    };
    if transcripts.is_empty() {
        return Err(ThinkError::Model("Add captions first, then translate them.".into()));
    }
    let emit = |stage, progress: f32| {
        let _ = app.emit("translate-progress", Progress { stage, progress });
    };
    let thinker: Option<Thinker> = if let Some(remote) = crate::models::own_service(app) {
        Some(Thinker::remote(remote))
    } else if fake() {
        None
    } else {
        Some(local_thinker(app, running, &emit)?)
    };
    emit("translate", 0.0);
    let n = transcripts.len() as f32;
    let mut out = Vec::new();
    for (i, (asset, tr)) in transcripts.iter().enumerate() {
        let from = tr.language.clone();
        // Already in that language: nothing to translate.
        let translated = if from == to {
            tr.clone()
        } else {
            translate_transcript(
                asset,
                tr,
                to,
                &mut |lines| match &thinker {
                    Some(t) => t.translate(lines, &from, to, &mut |_| running.load(Ordering::SeqCst)),
                    // QASSA_FAKE_THINK: marks each line so tests can see it changed.
                    None => Ok(lines.iter().map(|l| format!("[{to}] {l}")).collect()),
                },
                &mut |p| {
                    emit("translate", (i as f32 + p) / n);
                    running.load(Ordering::SeqCst)
                },
            )?
        };
        out.push((asset.clone(), translated));
    }
    let engine = app.state::<Mutex<Engine>>();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    // Drop translations of files the person removed meanwhile.
    out.retain(|(a, _)| engine.timeline().assets.contains_key(a));
    engine.execute(&Command::SetTranslations { translations: out, show: true }).map_err(|e| ThinkError::Model(e.to_string()))?;
    Ok(())
}
