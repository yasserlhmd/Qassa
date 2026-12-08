//! The AI director: find the moments of a long video that make good
//! shorts, and turn one into its own vertical project.

use crate::{snapshot, Shared, Snapshot};
use qassa_director::{outline, quick_moments, sentences, Moment, Part, ShortLength, ThinkError, Thinker};
use qassa_engine::Engine;
use qassa_timeline::{Command, CutReason, Id, Time, Title, TitleLook, TrackKind};
use std::sync::PoisonError;

/// How long the hook of a new short stays on screen.
const HOOK_TIME: Time = Time(3 * qassa_timeline::TICKS_PER_SECOND);
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Directing(Arc<AtomicBool>);

/// `QASSA_FAKE_THINK=1` answers with the simple rules instead of the model,
/// as if the model were there. For tests and for trying the flow offline.
pub(crate) fn fake() -> bool {
    crate::testing::on("QASSA_FAKE_THINK")
}

/// The helper program sits next to the app (`QASSA_THINK_HELPER` overrides).
pub(crate) fn helper() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("QASSA_THINK_HELPER") {
        return Some(p.into());
    }
    beside_app("qassa-think")
}

/// The graphics-card build of the helper, if this build has one
/// (`QASSA_THINK_GPU` overrides; `QASSA_THINK_GPU=0` turns it off).
pub(crate) fn gpu_helper() -> Option<PathBuf> {
    if std::env::var_os("QASSA_NO_GPU").is_some_and(|v| v == "1") {
        return None;
    }
    match std::env::var_os("QASSA_THINK_GPU") {
        Some(v) if v == "0" => None,
        Some(p) => Some(p.into()),
        None if std::env::var_os("QASSA_THINK_HELPER").is_some() => None,
        None => beside_app("qassa-think-gpu"),
    }
}

fn beside_app(name: &str) -> Option<PathBuf> {
    // A phone cannot start helper programs: there the language model is off,
    // and Shorts use Quick picks or the person's own AI key.
    if cfg!(mobile) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let name = if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    let p = exe.parent()?.join(name);
    p.exists().then_some(p)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThinkState {
    /// The model is downloaded (or not needed).
    ready: bool,
    /// The helper program is there, so the model can be used at all.
    available: bool,
    bytes: u64,
    /// Shorts are picked by the person's own AI service.
    own: bool,
}

#[tauri::command]
pub fn shorts_model(app: AppHandle) -> ThinkState {
    let available = fake() || helper().is_some();
    if crate::models::own_service(&app).is_some() {
        return ThinkState { ready: true, available: true, bytes: 0, own: true };
    }
    let model = crate::models::language_model(&app);
    let ready = fake() || crate::captions::models_dir(&app).is_some_and(|d| model.is_ready_in(&d));
    ThinkState { ready, available, bytes: model.bytes, own: false }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "download" or "think".
    stage: &'static str,
    progress: f32,
    /// The graphics card doing the work; None on the processor.
    device: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    moments: Vec<Moment>,
    /// Picked by the language model (false: by the simple rules).
    smart: bool,
    error: Option<String>,
    cancelled: bool,
}

/// How many shorts to suggest.
const COUNT: usize = 5;

/// Starts looking for shorts. `smart` uses the language model (downloading
/// it first if needed); otherwise the simple rules answer at once. Progress
/// comes as "shorts-progress", the answer as "shorts-done".
#[tauri::command]
pub fn find_shorts(app: AppHandle, running: State<Directing>, smart: bool) -> Result<(), String> {
    if running.0.swap(true, Ordering::SeqCst) {
        return Err("Already looking for shorts.".into());
    }
    let flag = running.0.clone();
    std::thread::spawn(move || {
        let result = find(&app, &flag, smart);
        let cancelled = !flag.swap(false, Ordering::SeqCst);
        let done = match result {
            Ok(moments) => Done { moments, smart, error: None, cancelled: false },
            Err(ThinkError::Cancelled) => Done { moments: vec![], smart, error: None, cancelled: true },
            Err(_) if cancelled => Done { moments: vec![], smart, error: None, cancelled: true },
            Err(e) => Done { moments: vec![], smart, error: Some(e.to_string()), cancelled: false },
        };
        let _ = app.emit("shorts-done", done);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_shorts(running: State<Directing>) {
    running.0.store(false, Ordering::SeqCst);
}

fn find(app: &AppHandle, running: &AtomicBool, smart: bool) -> Result<Vec<Moment>, ThinkError> {
    let (words, language) = {
        let engine = app.state::<Mutex<Engine>>();
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        let tl = engine.timeline();
        let mut langs: BTreeMap<&str, usize> = BTreeMap::new();
        for t in tl.transcripts.values() {
            *langs.entry(t.language.as_str()).or_default() += t.words.len();
        }
        let lang = langs.into_iter().max_by_key(|(_, n)| *n).map(|(l, _)| l.to_owned()).unwrap_or_else(|| "en".into());
        (tl.timed_words(), lang)
    };
    let all = sentences(&words);
    if all.is_empty() {
        return Err(ThinkError::Model("Qassa needs to hear the video first.".into()));
    }
    let len = ShortLength::default();
    if !smart {
        return Ok(quick_moments(&all, len, COUNT));
    }
    let emit = |stage, progress: f32| {
        let _ = app.emit("shorts-progress", Progress { stage, progress, device: None });
    };
    if let Some(remote) = crate::models::own_service(app) {
        // The person's own AI service: only the words are sent.
        emit("think", 0.0);
        let thinker = Thinker::remote(remote);
        return thinker.find(&all, &language, len, COUNT, &mut |p| {
            emit("think", p);
            running.load(Ordering::SeqCst)
        });
    }
    if fake() {
        for i in 0..=10 {
            emit("think", i as f32 / 10.0);
            std::thread::sleep(std::time::Duration::from_millis(60));
            if !running.load(Ordering::SeqCst) {
                return Err(ThinkError::Cancelled);
            }
        }
        return Ok(quick_moments(&all, len, COUNT));
    }
    let thinker = local_thinker(app, running, &emit)?;
    emit("think", 0.0);
    let mut last = 0.0f32;
    thinker.find(&all, &language, len, COUNT, &mut |p| {
        if p - last >= 0.01 {
            last = p;
            let _ = app.emit("shorts-progress", Progress { stage: "think", progress: p, device: thinker.device() });
        }
        running.load(Ordering::SeqCst)
    })
}

/// The built-in language model, downloaded first if needed (progress as
/// "download").
pub(crate) fn local_thinker(app: &AppHandle, running: &AtomicBool, emit: &dyn Fn(&'static str, f32)) -> Result<Thinker, ThinkError> {
    let helper = helper().ok_or_else(|| ThinkError::Model("This build of Qassa has no AI helper.".into()))?;
    let dir = crate::captions::models_dir(app).ok_or_else(|| ThinkError::Model("No folder to keep the AI model in.".into()))?;
    let model = crate::models::language_model(app);
    if !model.is_ready_in(&dir) {
        let mut last = 0u64;
        qassa_director::download_model(&model, model.url, &dir, &mut |done, total| {
            if done - last > total / 200 || done == total {
                last = done;
                emit("download", done as f32 / total as f32);
            }
            running.load(Ordering::SeqCst)
        })?;
    }
    Ok(Thinker::new(helper, model.path_in(&dir)).with_gpu(gpu_helper()))
}

/// Turns a moment into a new project in the library: that part of the
/// video, its captions, pauses taken out, named after the title. The
/// project being edited is saved first. The UI then makes it vertical.
#[tauri::command(async)]
pub fn make_short(app: AppHandle, engine: Shared, player: State<crate::player::AudioPlayer>, moment: Moment) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    if moment.end <= moment.start || moment.start < Time::ZERO {
        return Err("That moment is empty.".into());
    }
    let short = engine.timeline().excerpt(moment.start, moment.end);
    if short.tracks.iter().all(|t| t.clips.is_empty()) {
        return Err("Nothing is on the timeline at that moment.".into());
    }
    player.stop();
    if engine.is_dirty() {
        if let Some(path) = engine.path().map(|p| p.to_owned()) {
            engine.save_as(path).map_err(|e| e.to_string())?;
        }
    }
    let mut created = Engine::new(short);
    let pauses = created.timeline().pause_cuts();
    if !pauses.is_empty() {
        created.execute(&Command::CutSource { cuts: pauses, reason: CutReason::Pauses }).map_err(|e| e.to_string())?;
    }
    // The hook goes on screen for the first seconds, where viewers decide.
    let hook = short_hook(&moment.hook);
    if !hook.is_empty() {
        let length = created.timeline().duration();
        let title = Title {
            id: "hook".into(),
            text: hook,
            start: Time::ZERO,
            duration: HOOK_TIME.min(length),
            look: TitleLook::Hook,
            motion: qassa_timeline::TitleMotion::Pop,
            pin: Default::default(),
        };
        if title.duration > Time::ZERO {
            created.execute(&Command::AddTitle { title }).map_err(|e| e.to_string())?;
        }
    }
    let dir = crate::projects::projects_dir(&app)?;
    created.save_as(crate::projects::unused_path(&dir, &moment.title)).map_err(|e| e.to_string())?;
    *engine = created;
    Ok(snapshot(&engine))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outline {
    parts: Vec<Part>,
    /// The tracks a part moves on: the picture and anything with speech.
    /// Music stays where it is.
    tracks: Vec<Id>,
}

/// The story outline: the video's parts, named by their opening words.
#[tauri::command]
pub fn story_outline(engine: Shared) -> Outline {
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let tl = engine.timeline();
    let parts = outline(&sentences(&tl.timed_words()), tl.duration());
    let tracks = tl
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video || t.clips.iter().any(|c| tl.transcripts.contains_key(&c.asset)))
        .map(|t| t.id.clone())
        .collect();
    Outline { parts, tracks }
}

/// A hook short enough to read in the seconds it is on screen: at most ten
/// words, or the first eight and "…".
fn short_hook(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let hook = if words.len() <= 10 { words.join(" ") } else { format!("{}…", words[..8].join(" ")) };
    hook.chars().take(200).collect()
}

#[cfg(test)]
mod hook_tests {
    #[test]
    fn long_hooks_are_shortened() {
        assert_eq!(super::short_hook("  Why   do we  sleep? "), "Why do we sleep?");
        let long = "one two three four five six seven eight nine ten eleven";
        assert_eq!(super::short_hook(long), "one two three four five six seven eight…");
    }
}
