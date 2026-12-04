//! The cover maker: good frames to choose from, a preview, and the cover
//! saved as a picture in Exports.

use crate::Shared;
use qassa_engine::cover::{CoverMoment, CoverShape};
use qassa_timeline::Time;
use std::path::PathBuf;
use std::sync::PoisonError;
use tauri::ipc::Response;
use tauri::AppHandle;

/// Frames worth putting on a cover, best first.
#[tauri::command(async)]
pub fn cover_moments(engine: Shared) -> Result<Vec<CoverMoment>, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    if engine.length() <= Time::ZERO {
        return Err("Add a video first.".into());
    }
    engine.cover_moments(6, &mut |_| true).map_err(|e| e.to_string())
}

/// A small cover preview, as PNG bytes.
#[tauri::command(async)]
pub fn cover_preview(engine: Shared, at: i64, text: String, shape: CoverShape, top: bool) -> Result<Response, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = engine.cover(Time(at), &text, shape, top, 0.4).map_err(|e| e.to_string())?;
    let png = qassa_engine::export_png(&frame).map_err(|e| e.to_string())?;
    Ok(Response::new(png))
}

/// Saves the cover in Exports as "<project> cover wide.png"; gives its path.
#[tauri::command(async)]
pub fn save_cover(app: AppHandle, engine: Shared, at: i64, text: String, shape: CoverShape, top: bool) -> Result<String, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let name = engine.path().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "My video".into());
    let path = free_path(&crate::projects::projects_dir(&app)?.join("Exports"), &format!("{name} cover {}", shape.name()), "png")?;
    engine.save_cover(Time(at), &text, shape, top, &path).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// `dir/<name>.<ext>`, or `<name> 2.<ext>` and so on when that is taken.
pub(crate) fn free_path(dir: &std::path::Path, name: &str, ext: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut path = dir.join(format!("{name}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{name} {n}.{ext}"));
        n += 1;
    }
    Ok(path)
}
