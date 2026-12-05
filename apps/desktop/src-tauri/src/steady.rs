//! Steadying in the background: measures the shake of each file whose clips
//! are set to steady. Preview and export pick the result up by themselves.

use qassa_engine::steady::{measure, shake_path};
use qassa_engine::{Engine, EngineError};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Steadying {
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    error: Option<String>,
    cancelled: bool,
}

/// Files whose shake could not be measured this run: skipped, so one bad
/// file neither blocks the others nor holds up export.
static FAILED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn failed(path: &str) -> bool {
    FAILED.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|p| p == path)
}

/// Files with steady clips whose shake is not measured yet.
fn waiting(engine: &Engine) -> Vec<qassa_timeline::Asset> {
    let tl = engine.timeline();
    let mut out: Vec<qassa_timeline::Asset> = Vec::new();
    for c in tl.tracks.iter().flat_map(|t| t.clips.iter()).filter(|c| c.steady) {
        if let Some(a) = tl.assets.get(&c.asset).filter(|a| a.kind == qassa_timeline::AssetKind::Video) {
            if !shake_path(a).exists() && !failed(&a.path) && !out.iter().any(|o| o.id == a.id) {
                out.push(a.clone());
            }
        }
    }
    out
}

pub fn pending(engine: &Engine) -> bool {
    !waiting(engine).is_empty()
}

#[tauri::command]
pub fn steady_pending(engine: crate::Shared) -> bool {
    pending(&engine.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Starts the work; progress comes as "steady-progress" events (0 to 1) and
/// the end as "steady-done". Does nothing if a run is going already.
#[tauri::command]
pub fn prepare_steady(app: AppHandle, state: State<Steadying>) {
    start(app, &state);
}

/// Starts measuring unless it is running; a run being stopped carries on.
pub fn start(app: AppHandle, state: &Steadying) {
    if state.running.swap(true, Ordering::SeqCst) {
        state.stop.store(false, Ordering::SeqCst);
        return;
    }
    state.stop.store(false, Ordering::SeqCst);
    let (running, stop) = (state.running.clone(), state.stop.clone());
    std::thread::spawn(move || {
        let result = run(&app, &stop);
        running.store(false, Ordering::SeqCst);
        let (error, cancelled) = match result {
            Ok(()) => (None, false),
            Err(EngineError::Cancelled) => (None, true),
            Err(e) => (Some(e.to_string()), false),
        };
        let _ = app.emit("steady-done", Done { error, cancelled });
    });
}

fn run(app: &AppHandle, stop: &AtomicBool) -> Result<(), EngineError> {
    let mut last_error = None;
    // Look again after each file: more may have been set to steady meanwhile.
    loop {
        let next = {
            let engine = app.state::<Mutex<Engine>>();
            let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
            waiting(&engine).into_iter().next()
        };
        let Some(asset) = next else { break };
        let _ = app.emit("steady-progress", 0.0f32);
        let measured = measure(&asset, |p| {
            let _ = app.emit("steady-progress", p);
            !stop.load(Ordering::SeqCst)
        })
        .and_then(|shake| shake.save(&shake_path(&asset)));
        match measured {
            Ok(()) => {}
            Err(EngineError::Cancelled) => return Err(EngineError::Cancelled),
            Err(e) => {
                FAILED.lock().unwrap_or_else(PoisonError::into_inner).push(asset.path.clone());
                last_error = Some(e);
            }
        }
    }
    last_error.map_or(Ok(()), Err)
}

#[tauri::command]
pub fn cancel_steady(state: State<Steadying>) {
    state.stop.store(true, Ordering::SeqCst);
}
