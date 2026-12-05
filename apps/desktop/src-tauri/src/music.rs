//! Music made for the video: original pieces from `qassa-music`, written to
//! the video's exact length so the last chord lands on the last frame.

use crate::{snapshot, Shared, Snapshot};
use qassa_music::sfx::{effect, Effect};
use qassa_music::{compose, wav, Mood};
use qassa_timeline::Time;
use std::path::PathBuf;
use std::sync::PoisonError;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

/// Previews are short and at a lower rate, so they arrive at once.
const PREVIEW_SECONDS: f32 = 14.0;
const PREVIEW_RATE: u32 = 32_000;
const RATE: u32 = 48_000;

/// Where made music is kept: with the person's data, not a cache, since
/// videos point at these files. `QASSA_PROJECTS_DIR` (tests) keeps it there.
pub(crate) fn music_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = match std::env::var_os("QASSA_PROJECTS_DIR") {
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
        let engine = app.state::<std::sync::Mutex<qassa_engine::Engine>>();
        let length = engine.lock().unwrap_or_else(PoisonError::into_inner).length();
        length.as_seconds() as f32
    };
    if seconds < 1.0 {
        return Err("Add a video first, so the music knows how long to be.".into());
    }
    let a = app.clone();
    let path = tauri::async_runtime::spawn_blocking(move || music_file(&a, mood, seed, seconds)).await.map_err(|e| e.to_string())??;
    let engine: Shared = app.state();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.add_music(&path).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

/// The music file for a mood and length, written the first time.
pub(crate) fn music_file(app: &AppHandle, mood: Mood, seed: u64, seconds: f32) -> Result<PathBuf, String> {
    let path = music_dir(app)?.join(format!("qassa-music-{}-{seed}-{}.wav", mood_name(mood), (seconds * 1000.0).round() as u64));
    if !path.exists() {
        let tmp = path.with_extension("wav.part");
        std::fs::write(&tmp, wav(&compose(mood, seconds, seed, RATE), RATE))
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|e| format!("could not save the music: {e}"))?;
    }
    Ok(path)
}

/// Sound effects are tiny, so each is written once and reused.
pub(crate) fn effect_file(app: &AppHandle, e: Effect) -> Result<PathBuf, String> {
    let path = music_dir(app)?.join(format!("qassa-sfx-{}.wav", e.name()));
    if !path.exists() {
        let tmp = path.with_extension("wav.part");
        std::fs::write(&tmp, wav(&effect(e, RATE), RATE)).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| format!("could not save the sound: {e}"))?;
    }
    Ok(path)
}

/// One effect as a WAV, to hear it.
#[tauri::command(async)]
pub fn sfx_preview(effect: Effect) -> Response {
    Response::new(wav(&qassa_music::sfx::effect(effect, PREVIEW_RATE), PREVIEW_RATE))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SfxAdded {
    snap: Snapshot,
    placed: usize,
}

/// With an effect: puts it at `at` (its hit on that moment). Without one:
/// a whoosh on every cut and a pop on every title and sticker. One undo step.
#[tauri::command(async)]
pub fn add_sound_effects(app: AppHandle, effect: Option<Effect>, at: Option<Time>) -> Result<SfxAdded, String> {
    let spots: Vec<(Effect, Time)> = match effect {
        Some(e) => vec![(e, at.unwrap_or(Time::ZERO))],
        None => {
            let engine: Shared = app.state();
            let tl = engine.lock().unwrap_or_else(PoisonError::into_inner).timeline().clone();
            tl.sound_effect_spots().into_iter().map(|(name, t)| (if name == "pop" { Effect::Pop } else { Effect::Whoosh }, t)).collect()
        }
    };
    let mut placed = Vec::new();
    for (e, t) in spots {
        let start = Time((t - Time::from_seconds(e.hit() as f64)).0.max(0));
        placed.push((effect_file(&app, e)?, start));
    }
    let engine: Shared = app.state();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let n = engine.add_sound_effects(&placed).map_err(|e| e.to_string())?;
    Ok(SfxAdded { snap: snapshot(&engine), placed: n })
}
