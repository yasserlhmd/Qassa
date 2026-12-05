//! Background removal in the background: downloads the model the first time,
//! then finds the person in each file whose clips have a new backdrop.
//! Preview and export pick the masks up by themselves.

use qassa_engine::Engine;
use qassa_matte::{download_model, mask_path, prepare, MatteError, RVM_MOBILENET};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Matting {
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "download" or "find".
    stage: &'static str,
    progress: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    error: Option<String>,
    cancelled: bool,
}

/// `QASSA_MATTE_MODEL` points at a model file to use as it is (tests).
fn model_path(app: &AppHandle) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("QASSA_MATTE_MODEL") {
        return Some(p.into());
    }
    Some(RVM_MOBILENET.path_in(&crate::captions::models_dir(app)?))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatteState {
    /// The model is on this computer.
    ready: bool,
    bytes: u64,
    /// Some clips have a new backdrop whose person is not found yet.
    pending: bool,
}

#[tauri::command]
pub fn matte_state(app: AppHandle, engine: crate::Shared) -> MatteState {
    let ready = model_path(&app).is_some_and(|p| p.is_file());
    MatteState { ready, bytes: RVM_MOBILENET.bytes, pending: pending(&engine.lock().unwrap_or_else(PoisonError::into_inner)) }
}

/// Files that have clips with a backdrop and no mask track yet.
fn waiting(engine: &Engine) -> Vec<qassa_timeline::Asset> {
    let tl = engine.timeline();
    let mut out: Vec<qassa_timeline::Asset> = Vec::new();
    for c in tl.tracks.iter().flat_map(|t| t.clips.iter()).filter(|c| c.backdrop.is_some() && c.green_screen.is_none()) {
        if let Some(a) = tl.assets.get(&c.asset) {
            if !mask_path(a).exists() && !out.iter().any(|o| o.id == a.id) {
                out.push(a.clone());
            }
        }
    }
    out
}

pub fn pending(engine: &Engine) -> bool {
    !waiting(engine).is_empty()
}

/// Starts the work; progress comes as "matte-progress" events and the end as
/// "matte-done". Does nothing if a run is going already.
#[tauri::command]
pub fn prepare_background(app: AppHandle, state: State<Matting>) {
    if state.running.swap(true, Ordering::SeqCst) {
        return;
    }
    state.stop.store(false, Ordering::SeqCst);
    let (running, stop) = (state.running.clone(), state.stop.clone());
    std::thread::spawn(move || {
        let result = run(&app, &stop);
        running.store(false, Ordering::SeqCst);
        let (error, cancelled) = match result {
            Ok(()) => (None, false),
            Err(MatteError::Cancelled) => (None, true),
            Err(e) => (Some(e.to_string()), false),
        };
        let _ = app.emit("matte-done", Done { error, cancelled });
    });
}

fn run(app: &AppHandle, stop: &AtomicBool) -> Result<(), MatteError> {
    let emit = |stage, progress| {
        let _ = app.emit("matte-progress", Progress { stage, progress });
    };
    let model = model_path(app).ok_or_else(|| MatteError::Disk("no folder to keep the background model in".into()))?;
    if !model.is_file() {
        let dir = model.parent().map(|p| p.to_owned()).unwrap_or_default();
        let mut last = 0.0;
        download_model(&RVM_MOBILENET, RVM_MOBILENET.url, &dir, &mut |done, total| {
            let p = done as f32 / total.max(1) as f32;
            if p - last >= 0.01 {
                last = p;
                emit("download", p);
            }
            !stop.load(Ordering::SeqCst)
        })?;
    }
    // Look again after each file: more may have been given a backdrop meanwhile.
    loop {
        let next = {
            let engine = app.state::<Mutex<Engine>>();
            let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
            waiting(&engine).into_iter().next()
        };
        let Some(asset) = next else { break };
        let mut last = 0.0;
        emit("find", 0.0);
        prepare(&asset, &model, &mut |p| {
            if p - last >= 0.01 {
                last = p;
                emit("find", p);
            }
            !stop.load(Ordering::SeqCst)
        })?;
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_background(state: State<Matting>) {
    state.stop.store(true, Ordering::SeqCst);
}
