//! Copy a style: study a video the person likes, show its editing as plain
//! sentences, and apply it (or a preset) to their video in one undo step.
//! Only numbers are kept from the reference; its frames are never saved.

use crate::{snapshot, Shared, Snapshot};
use qassa_style::{Strength, StyleLine, StyleRecipe};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use tauri::{AppHandle, Emitter, Manager, State};

/// A style with its card sentences.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleCard {
    recipe: StyleRecipe,
    lines: Vec<StyleLine>,
}

fn card(recipe: StyleRecipe, lang: &str) -> StyleCard {
    let lines = qassa_style::describe(&recipe, lang);
    StyleCard { recipe, lines }
}

/// The 12 ready-made styles, the three that fit this video first.
#[tauri::command]
pub fn style_presets(engine: Shared, lang: String) -> Vec<StyleCard> {
    let tl = engine.lock().unwrap_or_else(PoisonError::into_inner).timeline().clone();
    let fits = qassa_style::suggest(&qassa_style::Signals::from_timeline(&tl));
    let mut all = qassa_style::presets();
    all.sort_by_key(|r| fits.iter().position(|f| *f == r.id).unwrap_or(fits.len()));
    all.into_iter().map(|r| card(r, &lang)).collect()
}

/// The card sentences again (the language changed).
#[tauri::command]
pub fn style_describe(recipe: StyleRecipe, lang: String) -> Vec<StyleLine> {
    qassa_style::describe(&recipe, &lang)
}

/// Stops a study.
#[derive(Default)]
pub struct Studying(Arc<AtomicBool>);

/// Learns the editing style of a video file (progress as "style-progress").
#[tauri::command(async)]
pub fn style_study(app: AppHandle, studying: State<Studying>, path: String, lang: String) -> Result<StyleCard, String> {
    let running = studying.0.clone();
    // One study at a time (a second one would share the stop switch).
    if running.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err("Qassa is already studying a video. Wait for it or press Stop.".into());
    }
    let mut last = -1.0f32;
    let result = crate::crash::guard(|| {
        qassa_style::analyse(&path, |p| {
            if p - last >= 0.01 || p >= 1.0 {
                last = p;
                let _ = app.emit("style-progress", p);
            }
            running.load(Ordering::SeqCst)
        })
        .map_err(|e| e.to_string())
    });
    running.store(false, Ordering::SeqCst);
    Ok(card(result?, &lang))
}

#[tauri::command]
pub fn style_stop(studying: State<Studying>) {
    studying.0.store(false, Ordering::SeqCst);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleApplied {
    snap: Snapshot,
    applied: qassa_style::Applied,
}

/// Applies a style with the parts that are switched on. Music and the
/// whoosh are written and the beat is found first (outside the lock), then
/// everything lands as one "Apply style" undo step.
#[tauri::command(async)]
pub fn style_apply(app: AppHandle, recipe: StyleRecipe, strength: Strength, parts: Vec<String>) -> Result<StyleApplied, String> {
    recipe.validate()?;
    let engine: Shared = app.state();
    let seconds = engine.lock().unwrap_or_else(PoisonError::into_inner).length().as_seconds() as f32;
    if seconds < 0.5 {
        return Err("Add a video first, then apply a style to it.".into());
    }
    let on = |p: &str| parts.iter().any(|x| x == p);
    let mut files = qassa_style::ApplyFiles::default();
    if let (true, Some(m)) = (on("music"), &recipe.music) {
        files.music = Some(crate::music::music_file(&app, m.mood, 1, seconds)?);
    }
    if on("sfx") && recipe.sfx_on_cuts {
        let e = qassa_music::sfx::Effect::Whoosh;
        files.whoosh = Some((crate::music::effect_file(&app, e)?, e.hit() as f64));
    }
    // Listening for the beat takes a few seconds: before taking the engine,
    // so the preview keeps playing meanwhile.
    if on("beat") && recipe.on_beat.on {
        files.beats = match &files.music {
            Some(music) => qassa_engine::beats::file_beats(music).ok(),
            None => {
                let tl = engine.lock().unwrap_or_else(PoisonError::into_inner).timeline().clone();
                qassa_engine::beats::music_beats(&tl).ok()
            }
        };
    }
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let applied = crate::crash::guard(|| qassa_style::apply(&mut engine, &recipe, strength, &parts, &files).map_err(|e| e.to_string()))?;
    Ok(StyleApplied { snap: snapshot(&engine), applied })
}

/// Saves a style as a small `.qassastyle` file (numbers and ids only).
#[tauri::command]
pub fn style_save(recipe: StyleRecipe, path: String) -> Result<String, String> {
    recipe.validate()?;
    let mut path = std::path::PathBuf::from(path);
    if path.extension().and_then(|e| e.to_str()) != Some(qassa_style::STYLE_EXTENSION) {
        path.set_extension(qassa_style::STYLE_EXTENSION);
    }
    std::fs::write(&path, recipe.to_json()).map_err(|e| format!("Could not save the style: {e}"))?;
    Ok(path.display().to_string())
}

/// Opens a `.qassastyle` file someone shared.
#[tauri::command]
pub fn style_open(path: String, lang: String) -> Result<StyleCard, String> {
    let meta = std::fs::metadata(&path).map_err(|e| format!("Could not open the style: {e}"))?;
    if meta.len() > 256 << 10 {
        return Err("That file is too big to be a style.".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not open the style: {e}"))?;
    Ok(card(qassa_style::read_style(&text).map_err(|e| e.to_string())?, &lang))
}
