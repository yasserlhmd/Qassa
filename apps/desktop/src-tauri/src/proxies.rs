//! Smooth preview copies, made in the background for heavy footage (4K,
//! phone HEVC). One worker looks for files that need one every couple of
//! seconds; the preview switches to a copy as soon as it is made.

use qassa_engine::{proxy, Engine};
use qassa_timeline::{Asset, Id};
use serde::Serialize;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    progress: f32,
    /// Files still waiting after this one.
    left: usize,
}

/// Starts the worker. It runs for the life of the app.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        // Files already looked at: made, not wanted, or failed.
        let mut seen: HashSet<(Id, String)> = HashSet::new();
        loop {
            if app.state::<crate::Exporting>().0.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
            let todo: Vec<Asset> = {
                let engine = app.state::<Mutex<Engine>>();
                let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
                engine.timeline().assets.values().filter(|a| !seen.contains(&(a.id.clone(), a.path.clone()))).cloned().collect()
            };
            let wanted: Vec<Asset> = todo
                .into_iter()
                .filter(|a| {
                    let want = proxy::wanted(a) && proxy::ready(a).is_none();
                    if !want {
                        seen.insert((a.id.clone(), a.path.clone()));
                    }
                    want
                })
                .collect();
            let total = wanted.len();
            for (i, asset) in wanted.into_iter().enumerate() {
                seen.insert((asset.id.clone(), asset.path.clone()));
                let left = total - i - 1;
                let _ = app.emit("proxy-progress", Progress { progress: 0.0, left });
                // Stop when the file leaves the project or an export starts
                // (it is tried again later); checked about once a second.
                let mut last_check = std::time::Instant::now();
                let mut stopped = false;
                let made = proxy::make(&asset, |p| {
                    let _ = app.emit("proxy-progress", Progress { progress: p, left });
                    if last_check.elapsed() >= Duration::from_secs(1) {
                        last_check = std::time::Instant::now();
                        let exporting = app.state::<crate::Exporting>().0.load(Ordering::SeqCst);
                        let gone = app.state::<Mutex<Engine>>().try_lock().is_ok_and(|e| !e.timeline().assets.contains_key(&asset.id));
                        stopped = exporting || gone;
                    }
                    !stopped
                });
                if stopped {
                    seen.remove(&(asset.id.clone(), asset.path.clone()));
                    let _ = app.emit("proxy-done", 0usize);
                    break;
                }
                if made.is_ok() {
                    let engine = app.state::<Mutex<Engine>>();
                    engine.lock().unwrap_or_else(PoisonError::into_inner).proxy_made(&asset.id);
                } else if let Err(e) = made {
                    eprintln!("could not make a preview copy of {}: {e}", asset.path);
                }
                let _ = app.emit("proxy-done", left);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}
