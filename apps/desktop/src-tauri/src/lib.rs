//! Sard desktop: a thin Tauri shell around [`sard_engine::Engine`].
//!
//! The React UI calls these commands. Edits travel as the same JSON
//! [`Command`]s the AI assistant will use; preview frames travel back as raw
//! bytes (8-byte header: width and height as little-endian u32, then RGBA).

mod player;

use player::AudioPlayer;
use sard_engine::Engine;
use sard_timeline::{Command, Time, Timeline};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    timeline: Timeline,
    revision: u64,
    can_undo: bool,
    can_redo: bool,
    undo_label: Option<String>,
    redo_label: Option<String>,
}

fn snapshot(engine: &Engine) -> Snapshot {
    let ed = engine.editor();
    Snapshot {
        timeline: ed.timeline().clone(),
        revision: ed.revision(),
        can_undo: ed.can_undo(),
        can_redo: ed.can_redo(),
        undo_label: ed.undo_label().map(str::to_owned),
        redo_label: ed.redo_label().map(str::to_owned),
    }
}

type Shared<'a> = State<'a, Mutex<Engine>>;

#[tauri::command]
fn get_project(engine: Shared) -> Snapshot {
    snapshot(&engine.lock().unwrap())
}

#[tauri::command]
fn import_media(engine: Shared, paths: Vec<String>) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap();
    engine.import(&paths).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

#[tauri::command]
fn execute(engine: Shared, command: Command) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap();
    engine.execute(&command).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

#[tauri::command]
fn new_id(engine: Shared, prefix: String) -> String {
    engine.lock().unwrap().new_id(&prefix).0
}

#[tauri::command]
fn undo(engine: Shared) -> Snapshot {
    let mut engine = engine.lock().unwrap();
    engine.undo();
    snapshot(&engine)
}

#[tauri::command]
fn redo(engine: Shared) -> Snapshot {
    let mut engine = engine.lock().unwrap();
    engine.redo();
    snapshot(&engine)
}

/// Starts sound from `time`. The UI runs its own clock for the picture.
#[tauri::command]
fn play(engine: Shared, player: State<AudioPlayer>, time: i64) {
    let timeline = engine.lock().unwrap().timeline().clone();
    player.play(timeline, Time(time.max(0)));
}

#[tauri::command]
fn pause(player: State<AudioPlayer>) {
    player.stop();
}

/// Lets audio that is already playing follow an edit.
#[tauri::command]
fn sync_audio(engine: Shared, player: State<AudioPlayer>) {
    player.update(engine.lock().unwrap().timeline().clone());
}

/// Set while an export runs; clearing it cancels the export.
#[derive(Default)]
struct Exporting(Arc<AtomicBool>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportDone {
    path: String,
    error: Option<String>,
    cancelled: bool,
}

/// Starts writing the project to an MP4 in the background. Progress comes
/// as "export-progress" events (0 to 1), the end as one "export-done".
#[tauri::command]
fn export_video(app: AppHandle, engine: Shared, exporting: State<Exporting>, path: String) -> Result<(), String> {
    if exporting.0.swap(true, Ordering::SeqCst) {
        return Err("An export is already running.".into());
    }
    let timeline = engine.lock().unwrap().timeline().clone();
    let running = exporting.0.clone();
    std::thread::spawn(move || {
        let mut last = -1.0f32;
        let result = sard_engine::export(&timeline, &path, Default::default(), |p| {
            if p - last >= 0.005 || p >= 1.0 {
                last = p;
                let _ = app.emit("export-progress", p);
            }
            running.load(Ordering::SeqCst)
        });
        running.store(false, Ordering::SeqCst);
        let done = match result {
            Ok(()) => ExportDone { path, error: None, cancelled: false },
            Err(sard_engine::ExportError::Cancelled) => ExportDone { path, error: None, cancelled: true },
            Err(e) => ExportDone { path, error: Some(e.to_string()), cancelled: false },
        };
        let _ = app.emit("export-done", done);
    });
    Ok(())
}

#[tauri::command]
fn cancel_export(exporting: State<Exporting>) {
    exporting.0.store(false, Ordering::SeqCst);
}

#[tauri::command]
fn render_frame(engine: Shared, time: i64, max_width: u32, max_height: u32) -> Result<Response, String> {
    let frame = engine
        .lock()
        .unwrap()
        .render_frame(Time(time), max_width, max_height)
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::with_capacity(8 + frame.data.len());
    bytes.extend_from_slice(&frame.width.to_le_bytes());
    bytes.extend_from_slice(&frame.height.to_le_bytes());
    bytes.extend_from_slice(&frame.data);
    Ok(Response::new(bytes))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Files given on the command line ("Open with Sard") are imported at start.
    let mut engine = Engine::default();
    let files: Vec<String> = std::env::args().skip(1).filter(|a| std::path::Path::new(a).is_file()).collect();
    if !files.is_empty() {
        if let Err(e) = engine.import(&files) {
            eprintln!("could not import {files:?}: {e}");
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(engine))
        .manage(AudioPlayer::new())
        .manage(Exporting::default())
        .invoke_handler(tauri::generate_handler![get_project, import_media, execute, new_id, undo, redo, render_frame, play, pause, sync_audio, export_video, cancel_export])
        .run(tauri::generate_context!())
        .expect("error while running Sard");
}
