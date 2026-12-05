//! The clip check (after import, or asked for). It copies what it needs
//! under the engine lock and does the work after letting go of it, so
//! editing never waits; progress comes as "clip-check-progress" events.

use crate::Shared;
use qassa_checks::{check_clip, ClipReport};
use qassa_engine::EngineError;
use qassa_timeline::{AssetKind, Id};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::PoisonError;
use tauri::{AppHandle, Emitter};

/// Each new run stops the one before it (a newer import).
static CLIP_RUN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClipProgress {
    progress: f32,
    /// The file being looked at.
    name: String,
}

/// Looks at these files (all video files in the project when empty) and
/// says what is worth fixing in each. Files that can't be read are skipped.
#[tauri::command(async)]
pub fn clip_check(app: AppHandle, engine: Shared, assets: Vec<Id>) -> Result<Vec<ClipReport>, String> {
    let run = CLIP_RUN.fetch_add(1, Ordering::SeqCst) + 1;
    let (list, project) = {
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        let tl = engine.timeline();
        let list: Vec<_> = tl.assets.values().filter(|a| a.kind == AssetKind::Video && (assets.is_empty() || assets.contains(&a.id))).cloned().collect();
        (list, (tl.settings.width, tl.settings.height))
    };
    let mut out = Vec::new();
    let n = list.len().max(1) as f32;
    for (i, asset) in list.iter().enumerate() {
        let name = std::path::Path::new(&asset.path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let mut progress = |p: f32| {
            let _ = app.emit("clip-check-progress", ClipProgress { progress: (i as f32 + p) / n, name: name.clone() });
            CLIP_RUN.load(Ordering::SeqCst) == run
        };
        match check_clip(asset, project, &mut progress) {
            Ok(r) => out.push(r),
            Err(EngineError::Cancelled) => return Err("stopped".into()),
            Err(e) => eprintln!("clip check skipped {}: {e}", asset.path),
        }
    }
    Ok(out)
}
