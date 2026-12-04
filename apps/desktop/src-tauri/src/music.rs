//! Music made for the video: original pieces from `sard-music`, written to
//! the video's exact length so the last chord lands on the last frame.

use crate::{snapshot, Shared, Snapshot};
use sard_music::{compose, wav, Mood};
use std::path::PathBuf;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

/// Previews are short and at a lower rate, so they arrive at once.
const PREVIEW_SECONDS: f32 = 14.0;
const PREVIEW_RATE: u32 = 32_000;
const RATE: u32 = 48_000;

/// Where made music is kept: with the person's data, not a cache, since
/// videos point at these files. `SARD_PROJECTS_DIR` (tests) keeps it there.
fn music_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = match std::env::var_os("SARD_PROJECTS_DIR") {
        Some(d) => PathBuf::from(d).join(".music"),
        None => app.path().app_data_dir().map_err(|e| e.to_string())?.join("music"),
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    Ok(dir)
}

fn mood_name(m: Mood) -> String {
    serde_json::to_value(m).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// A short WAV of a mood, to hear before choosing.
#[tauri::command]
pub async fn music_preview(mood: Mood, seed: u64) -> Result<Response, String> {
    let bytes = tauri::async_runtime::spawn_blocking(move || wav(&compose(mood, PREVIEW_SECONDS, seed, PREVIEW_RATE), PREVIEW_RATE))
        .await
        .map_err(|e| e.to_string())?;
    Ok(Response::new(bytes))
}

/// Writes the music for the whole video and puts it under it.
#[tauri::command]
pub async fn add_music(app: AppHandle, mood: Mood, seed: u64) -> Result<Snapshot, String> {
    let seconds = {
        let engine = app.state::<std::sync::Mutex<sard_engine::Engine>>();
        let length = engine.lock().unwrap().length();
        length.as_seconds() as f32
    };
    if seconds < 1.0 {
        return Err("Add a video first, so the music knows how long to be.".into());
    }
    let dir = music_dir(&app)?;
    let path = dir.join(format!("sard-music-{}-{seed}-{}.wav", mood_name(mood), (seconds * 1000.0).round() as u64));
    if !path.exists() {
        let p = path.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let tmp = p.with_extension("wav.part");
            std::fs::write(&tmp, wav(&compose(mood, seconds, seed, RATE), RATE))?;
            std::fs::rename(&tmp, &p)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("could not save the music: {e}"))?;
    }
    let engine: Shared = app.state();
    let mut engine = engine.lock().unwrap();
    engine.add_music(&path).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}
