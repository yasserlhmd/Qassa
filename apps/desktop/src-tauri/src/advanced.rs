//! The advanced tools that need the engine's own work: words pinned to a
//! moving thing (tracking), nested clips (group and ungroup) and plugins.

use crate::{snapshot, Shared, Snapshot};
use qassa_timeline::Id;
use std::sync::PoisonError;

/// Pins a title or sticker to what moves under it: the face, the point the
/// person clicked (parts of the frame), or else whatever moves most.
#[tauri::command(async)]
pub fn pin_to(engine: Shared, id: String, point: Option<(f32, f32)>, face: Option<bool>) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.pin_to(&Id(id), point, face.unwrap_or(false), &mut |_| true).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

/// Folds the clips into one nested clip.
#[tauri::command(async)]
pub fn group_clips(engine: Shared, clips: Vec<String>, name: Option<String>) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let ids: Vec<Id> = clips.into_iter().map(Id).collect();
    engine.group_clips(&ids, name.as_deref().unwrap_or("")).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

/// Opens a nested clip back out onto the timeline.
#[tauri::command(async)]
pub fn ungroup(engine: Shared, clip: String) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.ungroup(&Id(clip)).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

/// Every plugin: the ones that come with Qassa, then installed ones.
#[tauri::command]
pub fn list_plugins() -> Vec<qassa_plugins::Manifest> {
    qassa_plugins::list()
}

/// Installs a plugin from its folder (or from the folder of a plugin.json picked).
#[tauri::command(async)]
pub fn install_plugin(path: String) -> Result<qassa_plugins::Manifest, String> {
    let p = std::path::PathBuf::from(&path);
    let dir = if p.is_file() { p.parent().map(|d| d.to_path_buf()).unwrap_or(p) } else { p };
    qassa_plugins::install(&dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn uninstall_plugin(id: String) -> Result<(), String> {
    qassa_plugins::uninstall(&id).map_err(|e| e.to_string())
}
