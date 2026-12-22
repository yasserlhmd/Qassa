//! Qassa desktop: a thin Tauri shell around [`qassa_engine::Engine`].
//!
//! The React UI calls these commands. Edits travel as the same JSON
//! [`Command`]s the AI assistant will use; preview frames travel back as raw
//! bytes (8-byte header: width and height as little-endian u32, then RGBA).

mod ads;
mod advanced;
mod basics;
mod brand;
mod captions;
mod chat;
// v1.7: clip check on import and ready-to-post check before export.
mod checks;
mod consenting;
mod cover;
mod crash;
mod device;
mod fonts;
// Make a video from an idea
mod idea;
mod legacy;
mod library;
// v1.11 No filming: the optional AI pack (pictures, clips, music from words; depth motion).
mod make;
mod matte;
mod models;
mod music;
mod scenes;
// v1.11 No filming, wave 3: numbers to charts and a picture drawn on a board, made on the device.
mod drawing;
// v1.11 No filming, wave 2: a PDF or slides to scenes, and free stock found online (off until turned on).
mod pdf;
mod stock;
// v1.9 Your voice
mod myvoice;
mod outputs;
// Post pack folder
mod pack;
mod phone;
// Files picked on a phone (content:// addresses)
mod phone_files;
mod player;
mod postkit;
// v1.10 Your presenter
mod presenter;
mod projects;
mod proxies;
mod recording;
mod reframe;
// Script-true captions
mod script;
mod series;
mod shorts;
mod stage;
mod steady;
mod style;
mod sync;
// Memory, processor, free space, device name (sysinfo, or iOS's own calls)
mod sysfacts;
mod testing;
mod textedit;
mod translate;
mod tts;
mod updater;
mod voice;

use player::AudioPlayer;
use qassa_engine::Engine;
use qassa_timeline::{Command, Time, Timeline};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    timeline: Timeline,
    revision: u64,
    can_undo: bool,
    undo_depth: usize,
    can_redo: bool,
    undo_label: Option<String>,
    redo_label: Option<String>,
    project_path: Option<String>,
    dirty: bool,
    missing_media: Vec<String>,
    /// Made with a newer Qassa: it opens, but changes are never saved.
    read_only: bool,
}

pub(crate) fn snapshot(engine: &Engine) -> Snapshot {
    let ed = engine.editor();
    Snapshot {
        timeline: ed.timeline().clone(),
        revision: ed.revision(),
        can_undo: ed.can_undo(),
        undo_depth: ed.undo_depth(),
        can_redo: ed.can_redo(),
        undo_label: ed.undo_label().map(str::to_owned),
        redo_label: ed.redo_label().map(str::to_owned),
        project_path: engine.path().map(|p| p.display().to_string()),
        dirty: engine.is_dirty(),
        missing_media: engine.missing_media(),
        read_only: engine.read_only(),
    }
}

pub(crate) type Shared<'a> = State<'a, Mutex<Engine>>;

#[tauri::command]
fn get_project(engine: Shared) -> Snapshot {
    snapshot(&engine.lock().unwrap_or_else(PoisonError::into_inner))
}

#[tauri::command(async)]
fn import_media(app: AppHandle, engine: Shared, paths: Vec<String>) -> Result<Snapshot, String> {
    let paths = phone_files::local_copies(&app, &paths)?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    // A file made with AI (from the pack's folder, or already marked in this
    // project, like a scene's picture) keeps its mark, in the import's step.
    let marks = make::import_marks(&app, engine.timeline());
    engine.import_with(&paths, &marks).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

#[tauri::command]
fn execute(engine: Shared, command: Command) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.execute(&command).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

#[tauri::command]
fn new_id(engine: Shared, prefix: String) -> String {
    engine.lock().unwrap_or_else(PoisonError::into_inner).new_id(&prefix).0
}

#[tauri::command]
fn undo(engine: Shared) -> Snapshot {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.undo();
    snapshot(&engine)
}

#[tauri::command]
fn redo(engine: Shared) -> Snapshot {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.redo();
    snapshot(&engine)
}

/// Where work on a project that was never saved is kept between sessions.
fn recovery_file(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("unsaved-project.qassa"))
}

fn forget_recovery(app: &AppHandle) {
    if let Some(f) = recovery_file(app) {
        let _ = std::fs::remove_file(f);
    }
}

#[tauri::command]
fn list_projects(app: AppHandle) -> Result<Vec<projects::ProjectSummary>, String> {
    projects::list(&app)
}

/// Starts a new video in the library. `format` is vertical, landscape or square.
#[tauri::command]
fn create_project(
    app: AppHandle,
    engine: Shared,
    player: State<AudioPlayer>,
    format: String,
    name: String,
    captions: Option<qassa_timeline::CaptionStyle>,
) -> Result<Snapshot, String> {
    let created = projects::create(&app, &format, &name, captions)?;
    player.stop();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    *engine = created;
    Ok(snapshot(&engine))
}

#[tauri::command]
fn rename_project(app: AppHandle, engine: Shared, name: String) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    projects::rename(&app, &mut engine, &name)?;
    Ok(snapshot(&engine))
}

/// Saves and leaves the open project (back to the home screen).
#[tauri::command]
fn close_project(engine: Shared, player: State<AudioPlayer>) -> Result<Snapshot, String> {
    player.stop();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    // A project from a newer Qassa is never written over.
    if engine.is_dirty() && !engine.read_only() {
        if let Some(path) = engine.path().map(|p| p.to_owned()) {
            engine.save_as(path).map_err(|e| e.to_string())?;
        }
    }
    *engine = Engine::default();
    Ok(snapshot(&engine))
}

/// Where "Export" writes, without asking: My videos/Qassa/Exports/<name>.mp4.
#[tauri::command]
fn export_path(app: AppHandle, engine: Shared) -> Result<String, String> {
    let dir = projects::projects_dir(&app)?.join("Exports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = engine
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .path()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "My video".into());
    Ok(free_name(&dir, &name, &["mp4"])[0].display().to_string())
}

/// Files in `dir` named `name` (or "name 2", "name 3"…) with each of
/// `exts`, where none of them is taken yet, so nothing is written over.
fn free_name(dir: &std::path::Path, name: &str, exts: &[&str]) -> Vec<std::path::PathBuf> {
    let with = |stem: &str| exts.iter().map(|e| dir.join(format!("{stem}.{e}"))).collect::<Vec<_>>();
    let mut paths = with(name);
    let mut n = 2;
    while paths.iter().any(|p| p.exists()) {
        paths = with(&format!("{name} {n}"));
        n += 1;
    }
    paths
}

/// Saves the captions as a subtitle file ("srt" or "vtt") in the Exports
/// folder, next to exported videos, and returns where.
#[tauri::command]
fn save_captions(app: AppHandle, engine: Shared, format: String) -> Result<String, String> {
    let fmt = if format == "vtt" { qassa_timeline::SubtitleFormat::Vtt } else { qassa_timeline::SubtitleFormat::Srt };
    let video = std::path::PathBuf::from(export_path(app, engine.clone())?);
    let text = engine.lock().unwrap_or_else(PoisonError::into_inner).timeline().subtitles(fmt);
    if text.trim().is_empty() || text.trim() == "WEBVTT" {
        return Err("There are no captions to save yet.".into());
    }
    let path = video.with_extension(if fmt == qassa_timeline::SubtitleFormat::Vtt { "vtt" } else { "srt" });
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Saves `look`'s colours as a .cube file (a 33-point 3D LUT other editors
/// load) in the Exports folder, named after the video. Grain, dark edges
/// and bars are not colour, so a LUT cannot carry them. Returns the path.
#[tauri::command]
fn save_look_cube(app: AppHandle, engine: Shared, look: qassa_timeline::Look) -> Result<String, String> {
    look.validate()?;
    if look.colour_is_plain() {
        return Err("look:plain".into());
    }
    let dir = projects::projects_dir(&app)?.join("Exports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = engine
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .path()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "My video".into());
    let text = qassa_engine::colour::cube(&look, &format!("{name} look"));
    let path = cube_path(&dir, &name);
    std::fs::write(&path, text).map_err(|e| format!("could not save {}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

/// "Trip look.cube", or "Trip look 2.cube" when that is taken; never
/// characters a file name cannot have.
fn cube_path(dir: &std::path::Path, name: &str) -> PathBuf {
    let clean = projects::safe_file_stem(name, "");
    let base = if clean.is_empty() { "My video look".to_owned() } else { format!("{clean} look") };
    std::iter::once(dir.join(format!("{base}.cube")))
        .chain((2..).map(|n| dir.join(format!("{base} {n}.cube"))))
        .find(|p| !p.exists())
        .expect("some name is free")
}

/// Saves the project for another editor in the Exports folder: "fcpxml"
/// (Final Cut, Resolve, Premiere), "otio" (OpenTimelineIO) or "mlt"
/// (Kdenlive, Shotcut), with the captions as an .srt beside it. Returns the
/// project file's path.
#[tauri::command]
fn export_handoff(app: AppHandle, engine: Shared, format: String) -> Result<String, String> {
    let dir = projects::projects_dir(&app)?.join("Exports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = engine
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .path()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "My video".into());
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let tl = engine.timeline();
    if tl.tracks.iter().all(|t| t.clips.is_empty()) {
        return Err("Add a video first.".into());
    }
    let (text, ext) = match format.as_str() {
        "fcpxml" => (qassa_handoff::to_fcpxml(tl, &name), "fcpxml"),
        "otio" => (qassa_handoff::to_otio(tl, &name), "otio"),
        "mlt" => (qassa_handoff::to_mlt(tl, &name), "mlt"),
        _ => return Err("Unknown project type.".into()),
    };
    // Never over a file already there (an earlier hand-off, saved captions).
    let paths = free_name(&dir, &name, &[ext, "srt"]);
    let path = paths[0].clone();
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    let subs = tl.subtitles(qassa_timeline::SubtitleFormat::Srt);
    if !subs.trim().is_empty() {
        std::fs::write(&paths[1], subs).map_err(|e| e.to_string())?;
    }
    Ok(path.display().to_string())
}

/// A small picture of a saved project for the home screen, same byte
/// layout as `render_frame`.
#[tauri::command]
async fn project_thumbnail(path: String, max_width: u32, max_height: u32) -> Result<Response, String> {
    let mut engine = Engine::open(&path).map_err(|e| e.to_string())?;
    let duration = engine.timeline().duration();
    let at = Time((duration.0 / 3).min(Time::from_seconds(1.0).0));
    let frame = engine.render_frame(at, max_width, max_height).map_err(|e| e.to_string())?;
    let mut bytes = Vec::with_capacity(8 + frame.data.len());
    bytes.extend_from_slice(&frame.width.to_le_bytes());
    bytes.extend_from_slice(&frame.height.to_le_bytes());
    bytes.extend_from_slice(&frame.data);
    Ok(Response::new(bytes))
}

/// Small pictures along a media file for the timeline. Header: count,
/// interval in ticks (i64), width, height (u32 LE), then the RGBA frames.
#[tauri::command]
async fn media_thumbnails(path: String, duration: i64, height: u32) -> Result<Response, String> {
    let secs = duration as f64 / qassa_timeline::TICKS_PER_SECOND as f64;
    let interval = Time::from_seconds((secs / 60.0).max(1.0));
    let count = if duration <= 0 { 1 } else { ((duration + interval.0 - 1) / interval.0).max(1) };
    let times: Vec<Time> = (0..count).map(|i| Time(i * interval.0)).collect();
    let frames = qassa_media::thumbnails(&path, &times, height).map_err(|e| e.to_string())?;
    let (w, h) = frames.first().map(|f| (f.width, f.height)).unwrap_or((0, 0));
    let mut bytes = Vec::with_capacity(20 + frames.iter().map(|f| f.data.len()).sum::<usize>());
    bytes.extend_from_slice(&(frames.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&interval.0.to_le_bytes());
    bytes.extend_from_slice(&w.to_le_bytes());
    bytes.extend_from_slice(&h.to_le_bytes());
    for f in &frames {
        bytes.extend_from_slice(&f.data);
    }
    Ok(Response::new(bytes))
}

/// Loudness peaks of a media file, 50 per second, 0 to 255.
#[tauri::command]
async fn media_waveform(path: String, track: Option<u32>, ears: Option<qassa_timeline::Ears>) -> Result<Response, String> {
    let setup = qassa_timeline::AudioSetup { tracks: 0, track: track.unwrap_or(0), ears: ears.unwrap_or_default() };
    qassa_media::waveform_with(&path, setup, WAVEFORM_PER_SECOND).map(Response::new).map_err(|e| e.to_string())
}
const WAVEFORM_PER_SECOND: u32 = 50;

#[tauri::command]
fn new_project(app: AppHandle, engine: Shared, player: State<AudioPlayer>) -> Snapshot {
    player.stop();
    forget_recovery(&app);
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    *engine = Engine::default();
    snapshot(&engine)
}

#[tauri::command(async)]
fn open_project(app: AppHandle, engine: Shared, player: State<AudioPlayer>, path: String) -> Result<Snapshot, String> {
    let opened = Engine::open(&path).map_err(|e| e.to_string())?;
    player.stop();
    forget_recovery(&app);
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    *engine = opened;
    Ok(snapshot(&engine))
}

/// Saves to `path`, which becomes the project file.
#[tauri::command(async)]
fn save_project(app: AppHandle, engine: Shared, path: String) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.save_as(&path).map_err(|e| e.to_string())?;
    forget_recovery(&app);
    Ok(snapshot(&engine))
}

/// Keeps work safe without asking: a project with a file is saved to it,
/// an unsaved one to the recovery file.
#[tauri::command(async)]
fn autosave(app: AppHandle, engine: Shared) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    if !engine.is_dirty() || engine.read_only() {
        return Ok(snapshot(&engine));
    }
    match engine.path().map(|p| p.to_owned()) {
        Some(path) => engine.save_as(path).map_err(|e| e.to_string())?,
        None => {
            if let Some(f) = recovery_file(&app) {
                engine.save_copy(f).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(snapshot(&engine))
}

/// True when the last session left unsaved work behind.
#[tauri::command]
fn has_recovery(app: AppHandle) -> bool {
    recovery_file(&app).is_some_and(|f| f.exists())
}

#[tauri::command]
fn restore_recovery(app: AppHandle, engine: Shared) -> Result<Snapshot, String> {
    let file = recovery_file(&app).ok_or("no recovery file")?;
    let restored = Engine::open(&file).map_err(|e| e.to_string())?;
    // It is still an unsaved project: keep the timeline, drop the path.
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    *engine = Engine::new(restored.timeline().clone());
    Ok(snapshot(&engine))
}

#[tauri::command]
fn discard_recovery(app: AppHandle) {
    forget_recovery(&app);
}

/// Starts sound from `time`. The UI runs its own clock for the picture.
#[tauri::command]
fn play(engine: Shared, player: State<AudioPlayer>, time: i64) {
    let timeline = engine.lock().unwrap_or_else(PoisonError::into_inner).timeline().clone();
    player.play(timeline, Time(time.max(0)));
}

/// The timeline time being heard, so the picture can follow the sound.
/// `None` when no sound is playing (no device, or not started yet).
#[tauri::command]
fn playback_clock(player: State<AudioPlayer>) -> Option<i64> {
    player.position().map(|t| t.0)
}

#[tauri::command]
fn pause(player: State<AudioPlayer>) {
    player.stop();
}

/// Lets audio that is already playing follow an edit.
#[tauri::command]
fn sync_audio(engine: Shared, player: State<AudioPlayer>) {
    player.update(engine.lock().unwrap_or_else(PoisonError::into_inner).timeline().clone());
}

/// Set while an export runs; clearing it cancels the export.
#[derive(Default)]
pub(crate) struct Exporting(pub(crate) Arc<AtomicBool>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportDone {
    path: String,
    error: Option<String>,
    cancelled: bool,
    /// Where the phone's gallery shows it ("Movies/Qassa/Trip.mp4" on Android).
    place: Option<String>,
}

/// Why an export has to wait: work for the picture that is not done yet.
pub fn still_working(app: &AppHandle, engine: &Engine) -> Option<&'static str> {
    if matte::pending(engine) {
        Some("Qassa is still finding you in the video for the new background. Export when it is done.")
    } else if steady::pending(engine) {
        // Measuring may have been stopped: start it again, so the wait ends.
        steady::start(app.clone(), &app.state::<steady::Steadying>());
        Some("Qassa is still measuring the shake to steady the video. Export when it is done.")
    } else {
        None
    }
}

/// Starts writing the project to an MP4 in the background. Progress comes
/// as "export-progress" events (0 to 1), the end as one "export-done".
#[tauri::command]
fn export_video(app: AppHandle, engine: Shared, exporting: State<Exporting>, path: String) -> Result<(), String> {
    if let Some(why) = still_working(&app, &engine.lock().unwrap_or_else(PoisonError::into_inner)) {
        return Err(why.into());
    }
    if exporting.0.swap(true, Ordering::SeqCst) {
        return Err("An export is already running.".into());
    }
    let timeline = engine.lock().unwrap_or_else(PoisonError::into_inner).timeline().clone();
    let running = exporting.0.clone();
    std::thread::spawn(move || {
        let mut last = -1.0f32;
        // A panic must still end the export, or every later one is "already running".
        let result = crash::guard(|| {
            Ok(qassa_engine::export(&timeline, &path, Default::default(), |p| {
                if p - last >= 0.005 || p >= 1.0 {
                    last = p;
                    let _ = app.emit("export-progress", p);
                }
                running.load(Ordering::SeqCst)
            }))
        });
        running.store(false, Ordering::SeqCst);
        let done = match result {
            Ok(Ok(())) => {
                // What AI made in it is said in a note beside the video.
                make::notes_for(&app, &timeline, std::slice::from_ref(&path));
                let place = phone::keep_export(&app, std::slice::from_ref(&path)).place;
                ExportDone { path, error: None, cancelled: false, place }
            }
            Ok(Err(qassa_engine::ExportError::Cancelled)) => ExportDone { path, error: None, cancelled: true, place: None },
            Ok(Err(e)) => ExportDone { path, error: Some(e.to_string()), cancelled: false, place: None },
            Err(broke) => ExportDone { path, error: Some(broke), cancelled: false, place: None },
        };
        let _ = app.emit("export-done", done);
    });
    Ok(())
}

#[tauri::command]
fn cancel_export(exporting: State<Exporting>) {
    exporting.0.store(false, Ordering::SeqCst);
}

#[tauri::command(async)]
fn render_frame(engine: Shared, time: i64, max_width: u32, max_height: u32) -> Result<Response, String> {
    let frame =
        crash::guard(|| engine.lock().unwrap_or_else(PoisonError::into_inner).render_frame(Time(time), max_width, max_height).map_err(|e| e.to_string()))?;
    let mut bytes = Vec::with_capacity(8 + frame.data.len());
    bytes.extend_from_slice(&frame.width.to_le_bytes());
    bytes.extend_from_slice(&frame.height.to_le_bytes());
    bytes.extend_from_slice(&frame.data);
    Ok(Response::new(bytes))
}

/// Small pictures of the frame at `time` in each look, packed as
/// count, width, height (u32 each) then the RGBA pictures one after another.
#[tauri::command(async)]
fn look_previews(engine: Shared, time: i64, size: u32, clips: Vec<qassa_timeline::Id>, looks: Vec<Option<qassa_timeline::Look>>) -> Result<Response, String> {
    let pics = crash::guard(|| {
        engine.lock().unwrap_or_else(PoisonError::into_inner).look_previews(Time(time), size, size, &clips, &looks).map_err(|e| e.to_string())
    })?;
    let (w, h) = pics.first().map(|p| (p.width, p.height)).unwrap_or((0, 0));
    let mut bytes = Vec::with_capacity(12 + pics.iter().map(|p| p.data.len()).sum::<usize>());
    for v in [pics.len() as u32, w, h] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    for p in &pics {
        bytes.extend_from_slice(&p.data);
    }
    Ok(Response::new(bytes))
}

/// The gentle correction for a clip ("Auto fix").
#[tauri::command(async)]
fn auto_look(engine: Shared, clip: qassa_timeline::Id) -> Result<qassa_timeline::Look, String> {
    engine.lock().unwrap_or_else(PoisonError::into_inner).auto_look(&clip).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // A .qassa file on the command line ("Open with Qassa") is opened; media
    // files are imported into a new project.
    let mut engine = Engine::default();
    let files: Vec<String> = std::env::args().skip(1).filter(|a| std::path::Path::new(a).is_file()).collect();
    let (projects, media): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| legacy::is_project(std::path::Path::new(f)));
    if let Some(p) = projects.first() {
        match Engine::open(p) {
            Ok(e) => engine = e,
            Err(e) => eprintln!("could not open {p}: {e}"),
        }
    }
    let builder = tauri::Builder::default();
    // Computers update themselves; phones scan the pairing code instead.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().pubkey(updater::PUBKEY.unwrap_or_default()).build());
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init()).plugin(tauri_plugin_fs::init());
    // The microphone question and the gallery copy of exports (src/phone.rs).
    #[cfg(target_os = "android")]
    let builder = builder.plugin(phone::init());
    builder
        .setup(move |app| {
            if let Ok(dir) = app.path().app_log_dir() {
                crash::install(&dir);
            }
            legacy::migrate(app.handle());
            // Consent recordings and job files a stopped session left behind.
            consenting::sweep(app.handle());
            recording::allow_camera(app);
            library::find(app);
            fonts::set_dir(app);
            models::set_key_dir(app.handle());
            // Installed plugins are kept with the app's own files, not its caches.
            if let Ok(dir) = basics::made_dir(app.handle(), "plugins") {
                for (bad, why) in qassa_plugins::set_folder(dir) {
                    eprintln!("plugin {} left out: {why}", bad.display());
                }
            }
            // Cleaned voices are a cache: keep them with the app's other caches.
            if let Ok(dir) = app.path().app_cache_dir() {
                qassa_engine::voice::set_cache_dir(dir.join("voice"));
                qassa_matte::set_cache_dir(dir.join("masks"));
                qassa_engine::steady::set_cache_dir(dir.join("steady"));
                qassa_engine::proxy::set_cache_dir(dir.join("proxies"));
            }
            device::apply_saved(app.handle());
            proxies::start(app.handle().clone());
            sync::start(app.handle());
            // Media files start a new video named after the first one.
            if let Some(first) = media.first() {
                let name = std::path::Path::new(first).file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let state = app.state::<Mutex<Engine>>();
                let mut engine = state.lock().unwrap_or_else(PoisonError::into_inner);
                match projects::create(app.handle(), "vertical", &name, None) {
                    Ok(e) => *engine = e,
                    Err(e) => eprintln!("could not create a project: {e}"),
                }
                if let Err(e) = engine.import(&media) {
                    eprintln!("could not import {media:?}: {e}");
                }
            }
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Mutex::new(engine))
        .manage(AudioPlayer::new())
        .manage(Exporting::default())
        .manage(ads::Seeing::default())
        .manage(style::Studying::default())
        .manage(captions::Captioning::default())
        .manage(reframe::Reframing::default())
        .manage(voice::Cleaning::default())
        .manage(shorts::Directing::default())
        .manage(translate::Translating::default())
        .manage(postkit::Packing::default())
        .manage(tts::Speaking::default())
        .manage(matte::Matting::default())
        .manage(steady::Steadying::default())
        .manage(basics::Recorder::default())
        .manage(myvoice::YourVoice::default())
        .manage(presenter::Presenting::default())
        .manage(make::Making::default())
        .manage(sync::SyncState::default())
        .invoke_handler(tauri::generate_handler![
            get_project,
            testing::test_switch,
            import_media,
            phone_files::local_files,
            execute,
            new_id,
            undo,
            redo,
            render_frame,
            look_previews,
            auto_look,
            captions::captions_model,
            captions::add_captions,
            captions::cancel_captions,
            captions::caption_lines,
            captions::edit_caption_line,
            captions::import_subtitles,
            textedit::transcript_words,
            textedit::cleanup_summary,
            textedit::remove_pauses,
            textedit::remove_fillers,
            textedit::remove_takes,
            basics::freeze_frame,
            basics::reverse_clip,
            advanced::pin_to,
            advanced::group_clips,
            advanced::ungroup,
            advanced::list_plugins,
            advanced::install_plugin,
            advanced::uninstall_plugin,
            basics::import_lut,
            basics::voice_start,
            basics::voice_level,
            basics::voice_stop,
            basics::voice_cancel,
            basics::make_slideshow,
            basics::cut_to_beats,
            basics::switch_cameras,
            crash::crash_log,
            library::library,
            fonts::fonts_list,
            fonts::font_download,
            fonts::font_file,
            library::library_file,
            library::library_sound,
            library::add_library_sound,
            basics::add_on_top,
            chat::chat_plan,
            chat::chat_diagnose,
            chat::idea_points_for,
            textedit::cut_words,
            reframe::make_vertical,
            reframe::cancel_vertical,
            voice::prepare_voice,
            voice::voice_pending,
            shorts::shorts_model,
            shorts::find_shorts,
            shorts::cancel_shorts,
            shorts::make_short,
            shorts::story_outline,
            translate::translate_captions,
            translate::cancel_translate,
            postkit::post_kit,
            postkit::cancel_post_kit,
            cover::cover_moments,
            cover::cover_preview,
            cover::save_cover,
            recording::recording_start,
            recording::recording_append,
            recording::recording_finish,
            recording::recording_cancel,
            ads::ads_fetch_page,
            ads::ads_read_photos,
            ads::ads_stop_photos,
            ads::ads_vision_model,
            ads::ads_check_draft,
            // Ad maker
            ads::ads_read_page,
            ads::ads_read_text,
            ads::ads_questions,
            ads::ads_answer,
            ads::ads_plan,
            ads::ads_more_hooks,
            ads::ads_check,
            ads::ads_variants,
            ads::ads_caption,
            ads::ads_draft,
            // Script-true captions
            script::script_remember,
            script::script_takes,
            script::script_captions,
            script::script_splice,
            updater::update_check,
            brand::brand_profiles,
            brand::brand_profile_save,
            brand::brand_profile_use,
            brand::brand_profile_delete,
            brand::brand_palettes,
            save_look_cube,
            series::series_list,
            series::series_save,
            series::series_delete,
            series::series_new_episode,
            updater::update_install,
            style::style_presets,
            style::style_describe,
            style::style_study,
            style::style_stop,
            style::style_apply,
            style::style_save,
            style::style_open,
            tts::tts_voices,
            tts::tts_speak,
            stage::stage_catalogue,
            stage::stage_ready_scene,
            stage::stage_understand,
            stage::stage_from_photo,
            stage::stage_check_model,
            stage::stage_open_in_blender,
            tts::tts_cancel,
            tts::tts_preview,
            // v1.9 Your voice
            myvoice::voice_profiles,
            myvoice::voice_delete,
            myvoice::voice_notes_save,
            myvoice::voice_notes_try,
            myvoice::voice_sync_save,
            myvoice::voice_consent_start,
            myvoice::voice_consent_check,
            myvoice::voice_reading_start,
            myvoice::voice_maker_cancel,
            myvoice::voice_make,
            myvoice::voice_change_clip,
            myvoice::fix_word_record,
            myvoice::fix_word_voice,
            make::make_state,
            make::make_install,
            make::make_cancel,
            make::make_remove,
            make::make_picture,
            make::make_clip,
            make::make_depth,
            make::make_music,
            presenter::presenter_state,
            presenter::presenter_install,
            presenter::presenter_cancel,
            presenter::presenter_remove,
            presenter::presenter_photo_save,
            presenter::presenter_delete,
            presenter::presenter_consent_start,
            presenter::presenter_take_start,
            presenter::presenter_consent_check,
            presenter::presenter_lip_sync,
            projects::save_click_test,
            projects::search_library,
            brand::get_brand,
            brand::save_brand,
            matte::matte_state,
            matte::prepare_background,
            device::device_profile,
            device::device_override,
            device::device_reset,
            steady::prepare_steady,
            steady::cancel_steady,
            steady::steady_pending,
            matte::cancel_background,
            models::ai_models,
            models::ai_use,
            models::ai_delete,
            models::ai_service_test,
            models::ai_service_save,
            models::ai_service_forget,
            music::music_preview,
            music::add_music,
            music::sfx_preview,
            music::add_sound_effects,
            play,
            pause,
            playback_clock,
            sync_audio,
            export_video,
            cancel_export,
            new_project,
            list_projects,
            create_project,
            rename_project,
            close_project,
            project_thumbnail,
            media_thumbnails,
            media_waveform,
            export_path,
            save_captions,
            export_handoff,
            outputs::export_many,
            // Post pack folder
            pack::post_pack_texts,
            pack::post_pack,
            // Coming up
            pack::moment_reminder,
            // Make a video from an idea
            idea::idea_questions_for,
            idea::idea_answer_for,
            idea::idea_plan_for,
            idea::idea_check_for,
            idea::idea_read_cards,
            idea::idea_text_video,
            // No filming: scenes
            scenes::scene_faces,
            scenes::scene_preview,
            scenes::scene_place,
            scenes::scene_video,
            drawing::drawing_svg_video,
            drawing::drawing_lines,
            drawing::drawing_board_video,
            drawing::drawing_read_table,
            drawing::drawing_stop,
            drawing::drawing_forget,
            pdf::pdf_read,
            pdf::pdf_pages,
            stock::stock_state,
            stock::stock_set,
            stock::stock_set_key,
            stock::stock_search,
            stock::stock_preview,
            stock::stock_fetch,
            open_project,
            save_project,
            autosave,
            has_recovery,
            restore_recovery,
            discard_recovery,
            sync::sync_status,
            sync::sync_invite,
            sync::sync_cancel_invite,
            sync::sync_answer,
            sync::sync_join,
            sync::sync_join_finish,
            sync::sync_now,
            sync::sync_remove,
            sync::sync_rename,
            sync::sync_set_local_only,
            sync::sync_project,
            sync::sync_open_elsewhere,
            sync::sync_set_pref,
            sync::sync_prefs,
            // v1.7: clip check and ready-to-post check
            checks::clip_check,
            checks::post_check,
            checks::safe_area,
            checks::execute_all
        ])
        .build(tauri::generate_context!())
        .expect("error while running Qassa")
        .run(|_, event| {
            // A picture, clip or music still being made stops with the app:
            // its program must not keep the graphics card busy after Qassa.
            if matches!(event, tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit) {
                qassa_make::child::stop_all(std::time::Duration::from_secs(3));
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn hand_off_files_never_go_over_others() {
        let dir = std::env::temp_dir().join(format!("qassa-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Talk.srt"), "mine").unwrap();
        let p = super::free_name(&dir, "Talk", &["fcpxml", "srt"]);
        assert_eq!(p[0].file_name().unwrap(), "Talk 2.fcpxml");
        assert_eq!(p[1].file_name().unwrap(), "Talk 2.srt");
        assert_eq!(super::free_name(&dir, "Talk", &["mp4"])[0].file_name().unwrap(), "Talk.mp4");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn look_files_get_free_safe_names() {
        let dir = std::env::temp_dir().join(format!("qassa-cube-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(super::cube_path(&dir, "Trip").file_name().unwrap(), "Trip look.cube");
        std::fs::write(dir.join("Trip look.cube"), "x").unwrap();
        assert_eq!(super::cube_path(&dir, "Trip").file_name().unwrap(), "Trip look 2.cube");
        assert_eq!(super::cube_path(&dir, "a/b").file_name().unwrap(), "a b look.cube");
        assert_eq!(super::cube_path(&dir, " ").file_name().unwrap(), "My video look.cube");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
