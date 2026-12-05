//! Makes cleaned copies of voices in the background, after clean-up is
//! turned on for some clips. Playback and export pick them up by themselves.

use qassa_engine::{voice, Engine};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Cleaning(Arc<AtomicBool>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    error: Option<String>,
}

/// Starts cleaning every voice that is set to be cleaned and isn't yet.
/// Ends with a "voice-done" event. Does nothing if a run is going already.
#[tauri::command]
pub fn prepare_voice(app: AppHandle, running: State<Cleaning>) {
    if running.0.swap(true, Ordering::SeqCst) {
        return;
    }
    let flag = running.0.clone();
    std::thread::spawn(move || {
        let mut error = None;
        // Look again after each file: more may have been switched on meanwhile.
        loop {
            let next = {
                let engine = app.state::<Mutex<Engine>>();
                let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
                let tl = engine.timeline();
                tl.tracks
                    .iter()
                    .flat_map(|t| t.clips.iter())
                    .filter(|c| c.clean_voice)
                    .filter_map(|c| tl.assets.get(&c.asset).map(|a| (a, c.voice)))
                    .find(|(a, v)| a.has_audio && !voice::is_ready(a, *v))
                    .map(|(a, v)| (a.clone(), v))
            };
            let Some((asset, preset)) = next else { break };
            if let Err(e) = voice::prepare(&asset, preset, &mut |_| true) {
                error = Some(e.to_string());
                break;
            }
        }
        flag.store(false, Ordering::SeqCst);
        let _ = app.emit("voice-done", Done { error });
    });
}

/// Whether any voice set to be cleaned is still waiting for its copy.
#[tauri::command]
pub fn voice_pending(engine: crate::Shared) -> bool {
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let tl = engine.timeline();
    tl.tracks
        .iter()
        .flat_map(|t| t.clips.iter())
        .filter(|c| c.clean_voice)
        .filter_map(|c| tl.assets.get(&c.asset).map(|a| (a, c.voice)))
        .any(|(a, v)| a.has_audio && !voice::is_ready(a, v))
}
