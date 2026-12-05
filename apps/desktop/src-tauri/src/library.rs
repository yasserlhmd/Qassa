//! The library of shapes, cards, calls to action, intros, outros, stickers
//! and sound effects that ships with the app.

use crate::{snapshot, Shared, Snapshot};
use qassa_timeline::Time;
use std::sync::PoisonError;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

/// Uses the library bundled with the app when it is there (the source
/// tree's otherwise, in development).
pub fn find(app: &tauri::App) {
    if let Ok(dir) = app.path().resource_dir() {
        let dir = dir.join("library");
        if dir.join("manifest.json").exists() {
            qassa_engine::overlays::set_library_dir(dir);
        }
    }
}

#[derive(serde::Serialize)]
pub struct Library {
    dir: String,
    items: serde_json::Value,
}

/// The library's items, as its manifest lists them.
#[tauri::command(async)]
pub fn library() -> Result<Library, String> {
    let text = qassa_engine::overlays::read_file("manifest.json").ok_or("The library is missing.")?;
    let manifest: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(Library { dir: qassa_engine::overlays::library_dir().display().to_string(), items: manifest["items"].clone() })
}

/// A library picture or template, as text.
#[tauri::command(async)]
pub fn library_file(file: String) -> Result<String, String> {
    if !(file.ends_with(".svg") || file.ends_with(".json")) {
        return Err("not a library picture".into());
    }
    qassa_engine::overlays::read_file(&file).ok_or_else(|| format!("{file} is missing"))
}

fn sound_path(file: &str) -> Result<std::path::PathBuf, String> {
    let safe = file.starts_with("sounds/") && file.ends_with(".ogg") && !file.contains("..") && !file.contains('\\');
    if !safe {
        return Err("not a library sound".into());
    }
    Ok(qassa_engine::overlays::library_dir().join(file))
}

/// A library sound's bytes, to hear it.
#[tauri::command(async)]
pub fn library_sound(file: String) -> Result<Response, String> {
    std::fs::read(sound_path(&file)?).map(Response::new).map_err(|e| e.to_string())
}

/// Puts a library sound on the "Sound effects" track at `at`. The file is
/// copied next to the app's other sounds first, so the project keeps
/// working when the app moves or updates. One undo step.
#[tauri::command(async)]
pub fn add_library_sound(app: AppHandle, engine: Shared, file: String, at: Time) -> Result<Snapshot, String> {
    let from = sound_path(&file)?;
    let name = file.trim_start_matches("sounds/");
    let to = crate::music::music_dir(&app)?.join(format!("qassa-lib-{name}"));
    if !to.exists() {
        let tmp = to.with_extension("ogg.part");
        std::fs::copy(&from, &tmp).and_then(|_| std::fs::rename(&tmp, &to)).map_err(|e| format!("could not copy the sound: {e}"))?;
    }
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.add_sound_at(&to, at).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}
