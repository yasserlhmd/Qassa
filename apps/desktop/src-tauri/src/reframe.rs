//! One-click vertical: make the frame 9:16 and have every video clip fill
//! it, following the speaker's face. Runs in the background.

use qassa_engine::faces::{FaceFinder, FACE_STEP};
use qassa_engine::Engine;
use qassa_timeline::{AssetKind, Command, Framing, Id, Settings, Time, TrackKind};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Reframing(Arc<AtomicBool>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    progress: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    error: Option<String>,
    cancelled: bool,
}

/// What needs looking at: each video file's path and the part of it the
/// timeline uses, and every clip shown in the picture.
struct Plan {
    files: BTreeMap<Id, (String, Time, Time)>,
    clips: Vec<(Id, Option<Id>)>,
    settings: Settings,
}

fn plan(tl: &qassa_timeline::Timeline) -> Plan {
    let mut files: BTreeMap<Id, (String, Time, Time)> = BTreeMap::new();
    let mut clips = Vec::new();
    for track in tl.tracks.iter().filter(|t| t.kind == TrackKind::Video && !t.locked) {
        for clip in &track.clips {
            let Some(asset) = tl.assets.get(&clip.asset) else { continue };
            if asset.kind == AssetKind::Video {
                let e = files.entry(asset.id.clone()).or_insert((asset.path.clone(), clip.source_in, clip.source_out()));
                e.1 = e.1.min(clip.source_in);
                e.2 = e.2.max(clip.source_out());
                clips.push((clip.id.clone(), Some(asset.id.clone())));
            } else {
                clips.push((clip.id.clone(), None));
            }
        }
    }
    let settings = Settings { width: 1080, height: 1920, ..tl.settings.clone() };
    Plan { files, clips, settings }
}

/// The focus points that matter for one clip, so each clip carries only its own.
fn clip_framing(whole: &Framing, from: Time, to: Time) -> Framing {
    let keys: Vec<_> = whole.keys.iter().copied().filter(|k| k.at + FACE_STEP >= from && k.at <= to + FACE_STEP).collect();
    if keys.is_empty() && !whole.keys.is_empty() {
        let (x, y) = whole.focus_at(from);
        return Framing { keys: vec![qassa_timeline::FocusKey { at: from, x, y }] };
    }
    Framing { keys }
}

#[tauri::command]
pub fn make_vertical(app: AppHandle, running: State<Reframing>) -> Result<(), String> {
    if running.0.swap(true, Ordering::SeqCst) {
        return Err("Already making the video vertical.".into());
    }
    let flag = running.0.clone();
    std::thread::spawn(move || {
        let result = reframe(&app, &flag);
        let cancelled = !flag.swap(false, Ordering::SeqCst);
        let done = match result {
            Ok(()) => Done { error: None, cancelled: false },
            Err(_) if cancelled => Done { error: None, cancelled: true },
            Err(e) => Done { error: Some(e), cancelled: false },
        };
        let _ = app.emit("reframe-done", done);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_vertical(running: State<Reframing>) {
    running.0.store(false, Ordering::SeqCst);
}

fn reframe(app: &AppHandle, running: &AtomicBool) -> Result<(), String> {
    let engine = app.state::<Mutex<Engine>>();
    let timeline = engine.lock().unwrap_or_else(PoisonError::into_inner).timeline().clone();
    let settings = plan(&timeline).settings;
    let framing = face_framings(&timeline, &mut |p| {
        let _ = app.emit("reframe-progress", Progress { progress: p });
        running.load(Ordering::SeqCst)
    })?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    // Clips removed while faces were being found are skipped.
    let framing = framing.into_iter().filter(|(c, _)| engine.timeline().clip(c).is_some()).collect();
    engine.execute(&Command::Reframe { settings, framing }).map_err(|e| e.to_string())
}

/// Where the speaker is in every picture clip, following their face: what
/// fills a frame of another shape. Pictures and clips with no face found
/// stay centred. `progress` returns false to stop.
pub(crate) fn face_framings(timeline: &qassa_timeline::Timeline, progress: &mut dyn FnMut(f32) -> bool) -> Result<Vec<(Id, Option<Framing>)>, String> {
    let plan = plan(timeline);
    if plan.clips.is_empty() {
        return Err("There is no video to make vertical.".into());
    }
    let total: f32 = plan.files.values().map(|(_, a, b)| (*b - *a).0 as f32).sum::<f32>().max(1.0);
    let mut done = 0.0f32;
    let mut finder = FaceFinder::new();
    let mut found: BTreeMap<Id, Framing> = BTreeMap::new();
    let mut stopped = false;
    for (asset, (path, from, to)) in &plan.files {
        let span = (*to - *from).0 as f32;
        let mut last = -1.0f32;
        let framing = finder
            .framing(path, *from, *to, &mut |p| {
                let overall = (done + p * span) / total;
                if overall - last >= 0.01 {
                    last = overall;
                    if !progress(overall) {
                        stopped = true;
                    }
                }
                !stopped
            })
            .map_err(|e| e.to_string())?;
        if stopped {
            return Err("cancelled".into());
        }
        done += span;
        found.insert(asset.clone(), framing);
    }
    Ok(plan
        .clips
        .iter()
        .filter_map(|(clip, asset)| {
            let c = timeline.clip(clip)?;
            let f = match asset.as_ref().and_then(|a| found.get(a)) {
                Some(whole) => clip_framing(whole, c.source_in, c.source_out()),
                None => Framing::centre(),
            };
            Some((clip.clone(), Some(f)))
        })
        .collect())
}
