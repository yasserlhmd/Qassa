//! "Make new things" (v1.11, No filming): the optional AI pack from
//! `qassa_make`, set up from the AI models screen, then used by No filming
//! (a picture or a short clip for a scene, depth motion on a photo) and the
//! Music panel (music from words). Each part is off until downloaded, and
//! not offered where this device can't run it.
//!
//! Everything made comes back with its AI mark and its model's credit, so
//! the scene that uses it marks the file in the project, the ready-to-post
//! check asks for the AI label, and an export gets a note beside it. In an
//! ad, only backgrounds and moods are made, never the product (checked here
//! as well as in the window).
//!
//! Errors the panels word themselves are codes, "make:<code>".
//!
//! Test switch (debug builds only, see `crate::testing`):
//! `QASSA_FAKE_MAKE=1` acts as a computer with a strong graphics card, sets
//! parts up with nothing downloaded (the music part too, which has no
//! pinned program yet), draws a picture, writes a short clip, plays the
//! built-in music for "music from words", and runs the real depth motion
//! with a stand-in depth model.

use crate::basics::{made_dir, stamp};
use crate::{snapshot, Shared, Snapshot};
use qassa_engine::device::{Facts, Level};
use qassa_make::catalog::pack;
use qassa_make::depth::{DepthAnything, DepthModel, FakeDepth};
use qassa_make::fit::{self, Fit};
use qassa_make::install::{self, FakeRunner, Layout, Plan, PlanError, SystemRunner};
use qassa_make::parallax::{self, Move};
use qassa_make::prompt::{self, MusicMood, Style};
use qassa_make::run::{self, SystemMaker};
use qassa_make::{record, Kind, MakeError};
use qassa_media::{RgbaFrame, VideoDecoder};
use qassa_timeline::{AiMade, Credit, Op, Time};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

fn code(c: &str) -> String {
    format!("make:{c}")
}

pub(crate) fn fake() -> bool {
    crate::testing::on("QASSA_FAKE_MAKE")
}

fn layout(app: &AppHandle) -> Result<Layout, String> {
    Ok(Layout::new(made_dir(app, "make")?))
}

fn made_folder(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = layout(app)?.made();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// The device's facts: the device screen's saved ones, else read now. The
/// test mode acts as a computer with a 12 GB NVIDIA card.
fn facts(app: &AppHandle) -> Facts {
    if fake() {
        return Facts {
            os: std::env::consts::OS.into(),
            cores: 8,
            memory_gb: 32.0,
            gpus: vec![qassa_engine::device::Gpu { name: "Test card".into(), vendor: "nvidia".into(), discrete: true, memory_gb: Some(12.0) }],
            ..Facts::default()
        };
    }
    crate::device::saved(app).map(|p| p.facts).unwrap_or_else(crate::device::facts)
}

fn plan_of(kind: Kind, fit: &Fit, lay: &Layout) -> Result<Plan, PlanError> {
    // This computer's system libraries are looked at before anything downloads.
    let host = if fake() { install::Host::plain(std::env::consts::OS, std::env::consts::ARCH) } else { install::Host::this() };
    match install::plan_on(kind, fit, &host, lay) {
        // The test mode sets music up too, with its stand-in program.
        Err(PlanError::NotReady) if fake() => {
            let bytes = pack(kind).model_bytes();
            Ok(Plan { kind, engine: fit.engine, runtime: None, download_bytes: bytes, disk_bytes: bytes })
        }
        other => other,
    }
}

#[derive(Default)]
pub struct Making {
    running: Arc<AtomicBool>,
    /// The depth model, kept loaded between photos.
    depth: Mutex<Option<DepthAnything>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartView {
    kind: Kind,
    model: &'static str,
    licence: &'static str,
    maker: &'static str,
    installed: bool,
    /// Room it takes now.
    bytes: u64,
    /// An unfinished download, kept to resume.
    partial: u64,
    /// What a set-up would download and take, when it can run here.
    plan: Option<Plan>,
    /// Why it can't: "card", "memory", "phone", "system", "notReady".
    problem: Option<&'static str>,
    /// The download's size even when it can't be set up (to say so).
    model_bytes: u64,
    fit: Fit,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MakeState {
    parts: Vec<PartView>,
    fake: bool,
}

fn state_of(app: &AppHandle) -> Result<MakeState, String> {
    let lay = layout(app)?;
    let facts = facts(app);
    let parts = Kind::ALL
        .into_iter()
        .map(|kind| {
            let p = pack(kind);
            let fit = fit::fit(kind, &facts);
            let st = install::status(kind, &lay);
            let (plan, problem) = match plan_of(kind, &fit, &lay) {
                Ok(plan) => (Some(plan), None),
                Err(PlanError::NotHere(r)) => (None, Some(r)),
                Err(PlanError::System) => (None, Some("system")),
                Err(PlanError::NotReady) => (None, Some("notReady")),
                Err(PlanError::OldSystem) => (None, Some("oldSystem")),
            };
            PartView {
                kind,
                model: p.model,
                licence: p.licence,
                maker: p.maker,
                installed: st.installed && problem.is_none(),
                bytes: st.bytes,
                partial: st.partial,
                plan,
                problem,
                model_bytes: p.model_bytes(),
                fit,
            }
        })
        .collect();
    Ok(MakeState { parts, fake: fake() })
}

#[tauri::command]
pub async fn make_state(app: AppHandle) -> Result<MakeState, String> {
    tauri::async_runtime::spawn_blocking(move || state_of(&app)).await.map_err(|e| e.to_string())?
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    kind: Kind,
    /// Setting up: "program", "models", "finish". Making: "make".
    stage: &'static str,
    progress: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Installed {
    kind: Kind,
    error: Option<String>,
    cancelled: bool,
}

fn emit(app: &AppHandle, kind: Kind, stage: &'static str, progress: f32) {
    let _ = app.emit("make-progress", Progress { kind, stage, progress });
}

fn kind_of(name: &str) -> Result<Kind, String> {
    Kind::from_name(name).ok_or_else(|| code("unknown"))
}

/// Words for an error from `qassa_make`: only its code, which the window
/// words (the program's own words go to the log, never on screen).
fn err(e: MakeError) -> String {
    match &e {
        MakeError::Failed(m) if m == "outOfMemory" => {}
        MakeError::Failed(_) | MakeError::Network(_) | MakeError::Runtime(_) | MakeError::Disk(_) => eprintln!("make: {e}"),
        _ => {}
    }
    match e {
        MakeError::Cancelled => code("cancelled"),
        MakeError::Product => code("product"),
        MakeError::NoWords => code("noWords"),
        MakeError::NotHere => code("notHere"),
        MakeError::NotReady => code("notReady"),
        MakeError::NotInstalled => code("notInstalled"),
        MakeError::Failed(m) if m == "outOfMemory" => code("outOfMemory"),
        MakeError::Network(_) => code("network"),
        MakeError::Damaged => code("damaged"),
        MakeError::Runtime(_) => code("runtime"),
        MakeError::Disk(e) if e.kind() == std::io::ErrorKind::StorageFull => code("room"),
        _ => code("failed"),
    }
}

/// Sets a part up in the background ("make-progress", then
/// "make-installed"). The person saw the size and time first.
#[tauri::command]
pub fn make_install(app: AppHandle, state: State<Making>, kind: String) -> Result<(), String> {
    let kind = kind_of(&kind)?;
    let lay = layout(&app)?;
    let fit = fit::fit(kind, &facts(&app));
    let plan = plan_of(kind, &fit, &lay).map_err(|e| match e {
        PlanError::NotHere(_) => code("notHere"),
        PlanError::System => code("system"),
        PlanError::NotReady => code("notReady"),
        PlanError::OldSystem => code("oldSystem"),
    })?;
    // Room for it all, and some to spare, before a byte is downloaded.
    // (The test mode downloads nothing: it is "full" only when told to be.)
    let free = if fake() {
        (!fake_full()).then_some(u64::MAX)
    } else {
        crate::sysfacts::free_disk_gb(&lay.dir)
            .or_else(|| lay.dir.parent().and_then(crate::sysfacts::free_disk_gb))
            .map(|gb| (gb as f64 * 1_073_741_824.0) as u64)
    };
    if free.is_some_and(|f| !install::room_for(plan.disk_bytes, f)) || (fake() && fake_full()) {
        return Err(code("room"));
    }
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(code("busy"));
    }
    let flag = state.running.clone();
    std::thread::spawn(move || {
        let mut last = ("", -1.0f32);
        let mut progress = |stage: &'static str, p: f32| {
            if stage != last.0 || p - last.1 >= 0.005 || p >= 1.0 {
                last = (stage, p);
                emit(&app, kind, stage, p);
            }
            flag.load(Ordering::SeqCst)
        };
        let now = crate::consenting::now_secs();
        let r = if fake() {
            let mut runner = FakeRunner { pause: Duration::from_millis(80), ..FakeRunner::default() };
            // Music's stand-in program: its folder, as a real set-up leaves it.
            let made = if kind == Kind::Music { std::fs::create_dir_all(lay.ace_dir()).map_err(|e| MakeError::Failed(e.to_string())) } else { Ok(()) };
            made.and_then(|()| install::install(&plan, &lay, &mut runner, now, &mut progress))
        } else {
            install::install(&plan, &lay, &mut SystemRunner, now, &mut progress)
        };
        let stopped = !flag.load(Ordering::SeqCst);
        flag.store(false, Ordering::SeqCst);
        let done = match r {
            Ok(()) => Installed { kind, error: None, cancelled: false },
            Err(MakeError::Cancelled) => Installed { kind, error: None, cancelled: true },
            Err(_) if stopped => Installed { kind, error: None, cancelled: true },
            Err(e) => Installed { kind, error: Some(err(e)), cancelled: false },
        };
        let _ = app.emit("make-installed", done);
    });
    Ok(())
}

/// Stops what runs (a set-up or something being made).
#[tauri::command]
pub fn make_cancel(state: State<Making>) {
    state.running.store(false, Ordering::SeqCst);
}

/// Removes a part (and its downloads).
#[tauri::command]
pub fn make_remove(app: AppHandle, state: State<Making>, kind: String) -> Result<MakeState, String> {
    let kind = kind_of(&kind)?;
    if state.running.load(Ordering::SeqCst) {
        return Err(code("busy"));
    }
    if kind == Kind::Depth {
        state.depth.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
    install::remove(kind, &layout(&app)?).map_err(err)?;
    state_of(&app)
}

/// Something made, ready for a scene: its file, how long it plays (0 for a
/// still), its AI mark and its model's credit.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    path: String,
    seconds: f64,
    width: u32,
    height: u32,
    mark: AiMade,
    credit: Credit,
}

fn made(kind: Kind, path: &Path, seconds: f64, (width, height): (u32, u32)) -> Made {
    Made { path: path.display().to_string(), seconds, width, height, mark: record::mark(kind), credit: record::credit(kind) }
}

/// Checks a part can run and is set up; gives its fit.
fn ready(app: &AppHandle, kind: Kind) -> Result<Fit, String> {
    let fit = fit::fit(kind, &facts(app));
    if fit.level == Level::NotHere {
        return Err(code("notHere"));
    }
    if !install::status(kind, &layout(app)?).installed {
        return Err(code("notInstalled"));
    }
    Ok(fit)
}

/// Runs a job off the main thread, one at a time, with Stop.
async fn job<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&AppHandle, &dyn Fn() -> bool) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let running = app.state::<Making>().running.clone();
    if running.swap(true, Ordering::SeqCst) {
        return Err(code("busy"));
    }
    let flag = running.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let go = || flag.load(Ordering::SeqCst);
        f(&app, &go)
    })
    .await
    .map_err(|e| e.to_string());
    let stopped = !running.swap(false, Ordering::SeqCst);
    match r? {
        Err(_) if stopped => Err(code("cancelled")),
        other => other,
    }
}

fn seed_from(seed: Option<i64>) -> i64 {
    seed.unwrap_or_else(|| (stamp() % 1_000_000_007) as i64)
}

/// A picture for a scene, from its words. In an ad (`ad` holds what is
/// sold), only a background or mood, never the product.
#[tauri::command]
pub async fn make_picture(app: AppHandle, words: String, style: Style, ad: Option<String>, width: u32, height: u32, seed: Option<i64>) -> Result<Made, String> {
    if cfg!(mobile) {
        return Err(code("notHere"));
    }
    let prompt = prompt::picture_prompt(&words, style, ad.as_deref().filter(|a| !a.trim().is_empty())).map_err(err)?;
    let fit = ready(&app, Kind::Picture)?;
    let size = fit::picture_size(width, height, fit.engine);
    let seed = seed_from(seed);
    job(app, move |app, go| {
        let out = made_folder(app)?.join(format!("made-picture-{}.png", stamp()));
        let mut progress = |p: f32| emit(app, Kind::Picture, "make", p);
        if fake() {
            fake_picture(&prompt, size, &out, go, &mut progress)?;
        } else {
            let lay = layout(app)?;
            let sd = lay.sd_cli().ok_or_else(|| code("notInstalled"))?;
            run::picture(&mut SystemMaker, &sd, &lay.models(Kind::Picture), &prompt, size, seed, fit.offload, &out, go, &mut progress).map_err(err)?;
        }
        Ok(made(Kind::Picture, &out, 0.0, size))
    })
    .await
}

/// A short clip (about two seconds) for a scene, from its words. Graphics
/// cards only. The ad rule is the same as for pictures.
#[tauri::command]
pub async fn make_clip(app: AppHandle, words: String, style: Style, ad: Option<String>, width: u32, height: u32, seed: Option<i64>) -> Result<Made, String> {
    if cfg!(mobile) {
        return Err(code("notHere"));
    }
    let prompt = prompt::clip_prompt(&words, style, ad.as_deref().filter(|a| !a.trim().is_empty())).map_err(err)?;
    let fit = ready(&app, Kind::Clip)?;
    let size = fit::clip_size(width, height);
    let seed = seed_from(seed);
    job(app, move |app, go| {
        let out = made_folder(app)?.join(format!("made-clip-{}.mp4", stamp()));
        let mut progress = |p: f32| emit(app, Kind::Clip, "make", p);
        if fake() {
            fake_clip(size, &out, go, &mut progress)?;
        } else {
            let lay = layout(app)?;
            let sd = lay.sd_cli().ok_or_else(|| code("notInstalled"))?;
            run::clip(&mut SystemMaker, &sd, &lay.models(Kind::Clip), &prompt, prompt::CLIP_AVOID, size, seed, fit.offload, &out, go, &mut progress)
                .map_err(err)?;
        }
        let seconds = qassa_media::probe(&out).map(|i| i.duration.as_seconds()).unwrap_or(run::CLIP_FRAMES as f64 / run::CLIP_FPS as f64);
        Ok(made(Kind::Clip, &out, seconds, size))
    })
    .await
}

/// A real photo moved in depth: a silent clip `seconds` long, the frame's
/// shape, looking at `focus` (a face). Runs on any computer.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn make_depth(
    app: AppHandle,
    path: String,
    motion: Move,
    seconds: f32,
    width: u32,
    height: u32,
    focus: Option<[f32; 2]>,
    gentle: Option<bool>,
) -> Result<Made, String> {
    // A product shot in an ad barely moves, so the real product is never bent.
    let strength = if gentle.unwrap_or(false) { parallax::GENTLE } else { parallax::FULL };
    ready(&app, Kind::Depth)?;
    let seconds = seconds.clamp(1.0, 20.0);
    // At most 1080 on the long side; the editor scales it to the frame.
    let scale = (1080.0 / width.max(height).max(1) as f32).min(1.0);
    let size = (((width as f32 * scale) as u32).max(2) & !1, ((height as f32 * scale) as u32).max(2) & !1);
    job(app, move |app, go| {
        let mut dec = VideoDecoder::open(&path).map_err(|_| code("photo"))?;
        let photo = dec.frame_at(Time::ZERO, 2160, 2160).map_err(|_| code("photo"))?;
        emit(app, Kind::Depth, "make", 0.02);
        let depth = if fake() {
            FakeDepth.depth(&photo).map_err(err)?
        } else {
            let state = app.state::<Making>();
            let mut model = state.depth.lock().unwrap_or_else(PoisonError::into_inner);
            if model.is_none() {
                let file = layout(app)?.models(Kind::Depth).join(qassa_make::catalog::DEPTH_FILES[0].file);
                *model = Some(DepthAnything::load(&file).map_err(err)?);
            }
            model.as_mut().map(|m| m.depth(&photo)).ok_or_else(|| code("notInstalled"))?.map_err(err)?
        };
        if !go() {
            return Err(code("cancelled"));
        }
        let out = made_folder(app)?.join(format!("made-depth-{}.mp4", stamp()));
        let focus = focus.unwrap_or([0.5, 0.5]);
        parallax::render(&photo, &depth, size, motion, strength, seconds, 30, focus, &out, &mut |p| {
            emit(app, Kind::Depth, "make", 0.1 + p * 0.9);
            go()
        })
        .map_err(err)?;
        Ok(made(Kind::Depth, &out, seconds as f64, size))
    })
    .await
}

/// Music from words, the video's length (or `seconds`), put on the Music
/// track like the built-in music, marked as AI-made with its model. One
/// undo step.
#[tauri::command]
pub async fn make_music(app: AppHandle, words: String, mood: MusicMood, seconds: Option<f32>) -> Result<Snapshot, String> {
    if cfg!(mobile) {
        return Err(code("notHere"));
    }
    ready(&app, Kind::Music)?;
    let length = {
        let engine: Shared = app.state();
        let l = engine.lock().unwrap_or_else(PoisonError::into_inner).length().as_seconds() as f32;
        l
    };
    let seconds = seconds.unwrap_or(length).clamp(prompt::MUSIC_SECONDS.0, prompt::MUSIC_SECONDS.1);
    let path = job(app.clone(), move |app, go| {
        // Named like the built-in music, so adding again replaces it.
        let out = made_folder(app)?.join(format!("qassa-music-words-{}.wav", stamp()));
        emit(app, Kind::Music, "make", 0.05);
        if fake() {
            let m = match mood {
                MusicMood::Calm => qassa_music::Mood::Calm,
                MusicMood::Upbeat => qassa_music::Mood::Upbeat,
                MusicMood::Warm | MusicMood::Lofi => qassa_music::Mood::Chill,
                MusicMood::Epic => qassa_music::Mood::Inspiring,
            };
            std::fs::write(&out, qassa_music::wav(&qassa_music::compose(m, seconds, stamp() as u64, 48_000), 48_000)).map_err(|e| e.to_string())?;
            if !go() {
                let _ = std::fs::remove_file(&out);
                return Err(code("cancelled"));
            }
        } else {
            let lay = layout(app)?;
            let request = prompt::music_request(&words, mood, seconds, seed_from(None), None);
            run::music(&mut SystemMaker, &lay.ace_dir(), &lay.models(Kind::Music), &request, &out, go, &mut |p| emit(app, Kind::Music, "make", p))
                .map_err(err)?;
        }
        emit(app, Kind::Music, "make", 1.0);
        Ok(out)
    })
    .await?;
    let engine: Shared = app.state();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let tl = engine.timeline().clone();
    let (mut ops, _) = engine.music_ops(&tl, &path).map_err(|e| e.to_string())?;
    let asset = ops.iter().find_map(|o| match o {
        Op::AddAsset { asset } => Some(asset.id.clone()),
        _ => None,
    });
    if let Some(asset) = asset {
        ops.push(Op::SetAiMade { asset: asset.clone(), mark: Some(record::mark(Kind::Music)) });
        ops.push(Op::SetCredit { asset, credit: Some(record::credit(Kind::Music)) });
    }
    engine.apply_ops("Add music", ops).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

/// The test mode's "the disk is full" (`QASSA_FAKE_DISK_FULL=1`).
fn fake_full() -> bool {
    crate::testing::on("QASSA_FAKE_DISK_FULL")
}

/// The pack's folder of made things, if there is a data folder.
fn made_here(app: &AppHandle) -> Option<PathBuf> {
    layout(app).ok().map(|l| l.made())
}

/// Ops marking files the pack made among `asset` (an import's own step):
/// a file in the pack's folder, or one `tl` already holds with a mark (a
/// scene's made picture is a still of its own, outside that folder).
pub fn import_marks(app: &AppHandle, tl: &qassa_timeline::Timeline) -> impl Fn(&qassa_timeline::Asset) -> Vec<Op> {
    let made = made_here(app);
    let known: std::collections::HashMap<String, (AiMade, Option<Credit>)> =
        tl.ai_made.iter().filter_map(|(id, m)| Some((tl.assets.get(id)?.path.clone(), (m.clone(), tl.credits.get(id).cloned())))).collect();
    move |a| {
        let (mark, credit) = match made.as_deref().and_then(|m| record::made_kind(Path::new(&a.path), m)) {
            Some(kind) => (record::mark(kind), Some(record::credit(kind))),
            None => match known.get(&a.path) {
                Some((m, c)) => (m.clone(), c.clone()),
                None => return Vec::new(),
            },
        };
        let mut ops = vec![Op::SetAiMade { asset: a.id.clone(), mark: Some(mark) }];
        ops.extend(credit.map(|c| Op::SetCredit { asset: a.id.clone(), credit: Some(c) }));
        ops
    }
}

/// The project as the checks and the export note see it: files the pack
/// made carry their marks, even if the project lost them.
pub fn seen(app: &AppHandle, tl: &qassa_timeline::Timeline) -> qassa_timeline::Timeline {
    match made_here(app) {
        Some(m) => record::with_marks(tl, &m),
        None => tl.clone(),
    }
}

/// [`write_note`] for each file an export wrote that holds pictures or
/// sound (the video, its other shapes, its hooks, its sound alone).
pub fn notes_for(app: &AppHandle, tl: &qassa_timeline::Timeline, files: &[String]) {
    notes_in(&seen(app, tl), files);
}

fn notes_in(tl: &qassa_timeline::Timeline, files: &[String]) {
    for f in files {
        let ext = Path::new(f).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "mp4" | "mov" | "webm" | "mkv" | "m4a" | "mp3" | "wav" | "gif") {
            write_note(tl, f);
        }
    }
}

/// Writes `<video>.ai.txt` beside an export that holds AI-made things
/// (C2PA content credentials are not written: see `qassa_make::record`).
pub fn write_note(tl: &qassa_timeline::Timeline, video: &str) {
    let used: Vec<&qassa_timeline::Id> = tl.tracks.iter().flat_map(|t| t.clips.iter()).map(|c| &c.asset).collect();
    let items: Vec<(String, AiMade, Option<Credit>)> = tl
        .ai_made
        .iter()
        .filter(|(id, _)| used.contains(id))
        .filter_map(|(id, m)| {
            let a = tl.assets.get(id)?;
            let name = Path::new(&a.path).file_name()?.to_string_lossy().into_owned();
            Some((name, m.clone(), tl.credits.get(id).cloned()))
        })
        .collect();
    if let Some(note) = record::note(&items) {
        let _ = std::fs::write(format!("{video}.ai.txt"), note);
    }
}

// ---- The test mode's stand-ins ----

/// A small number from words, so the same words give the same picture.
fn hash(s: &str) -> u32 {
    s.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619))
}

/// Draws a calm scene (a sky, a sun, two hills) in colours from the words.
fn fake_picture(prompt: &str, (w, h): (u32, u32), out: &Path, go: &dyn Fn() -> bool, progress: &mut dyn FnMut(f32)) -> Result<(), String> {
    let k = hash(prompt);
    let hue = (k % 360) as f32;
    let rgb = |hue: f32, s: f32, l: f32| -> [f32; 3] {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
        let (r, g, b) = match (hue / 60.0) as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        [(r + m) * 255.0, (g + m) * 255.0, (b + m) * 255.0]
    };
    let (top, bottom, hill, sun) = (rgb(hue, 0.55, 0.72), rgb((hue + 40.0) % 360.0, 0.6, 0.55), rgb((hue + 160.0) % 360.0, 0.35, 0.32), [255.0, 240.0, 200.0]);
    let mut data = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        if y % 64 == 0 {
            progress(y as f32 / h as f32 * 0.9);
            if !go() {
                return Err(code("cancelled"));
            }
        }
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let mut c = [0.0; 3];
            for i in 0..3 {
                c[i] = top[i] + (bottom[i] - top[i]) * v;
            }
            let d = ((u - 0.68).powi(2) + (v - 0.3).powi(2) * (h as f32 / w as f32).powi(2)).sqrt();
            if d < 0.12 {
                c = sun;
            }
            let ridge = 0.68 + 0.06 * (u * 6.0 + (k % 7) as f32).sin();
            let near = 0.8 + 0.05 * (u * 4.0 + 1.3).cos();
            if v > ridge {
                c = hill.map(|x| x * 1.25);
            }
            if v > near {
                c = hill;
            }
            let i = ((y * w + x) * 4) as usize;
            data[i..i + 4].copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, 255]);
        }
    }
    let frame = RgbaFrame { width: w, height: h, data, time: Time::ZERO };
    std::fs::write(out, qassa_engine::export_png(&frame).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    progress(1.0);
    Ok(())
}

/// A two-second clip of a slowly moving light.
fn fake_clip((w, h): (u32, u32), out: &Path, go: &dyn Fn() -> bool, progress: &mut dyn FnMut(f32)) -> Result<(), String> {
    let (w, h) = ((w / 2) & !1, (h / 2) & !1);
    let quality = qassa_media::VideoQuality { hardware: false, ..qassa_media::VideoQuality::default() };
    let mut writer = qassa_media::Mp4Writer::create(out, w, h, (run::CLIP_FPS as i32, 1), 0, quality).map_err(|e| e.to_string())?;
    let frames = run::CLIP_FRAMES as i64;
    for i in 0..frames {
        let t = i as f32 / frames as f32;
        let data = (0..w * h)
            .flat_map(|p| {
                let (x, y) = ((p % w) as f32 / w as f32, (p / w) as f32 / h as f32);
                let glow = (1.0 - ((x - t).powi(2) + (y - 0.4).powi(2)).sqrt() * 2.0).max(0.0);
                [(40.0 + 180.0 * glow) as u8, (70.0 + 120.0 * glow) as u8, (120.0 + 60.0 * y) as u8, 255]
            })
            .collect();
        writer.write_video(&RgbaFrame { width: w, height: h, data, time: Time::ZERO }, i).map_err(|e| e.to_string())?;
        progress((i + 1) as f32 / frames as f32);
        if !go() {
            drop(writer);
            let _ = std::fs::remove_file(out);
            return Err(code("cancelled"));
        }
    }
    writer.finish().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_made_picture_carries_its_mark_and_credit() {
        let m = made(Kind::Picture, Path::new("/x/made-picture-1.png"), 0.0, (576, 1024));
        assert_eq!(m.mark.kind, qassa_timeline::AiKind::MadePicture);
        assert!(m.credit.title.contains("Z-Image-Turbo") && m.credit.licence == "Apache-2.0");
    }

    #[test]
    fn errors_become_codes_the_panel_words() {
        assert_eq!(err(MakeError::Product), "make:product");
        assert_eq!(err(MakeError::Failed("outOfMemory".into())), "make:outOfMemory");
        // The program's own words never reach the screen: only the code.
        assert_eq!(err(MakeError::Failed("ggml_vulkan: /home/me/x".into())), "make:failed");
        assert_eq!(err(MakeError::Network("dns error: huggingface.co".into())), "make:network");
        assert_eq!(err(MakeError::Runtime("GLIBC_2.39 not found".into())), "make:runtime");
        assert_eq!(err(MakeError::Disk(std::io::Error::from(std::io::ErrorKind::StorageFull))), "make:room");
    }

    #[test]
    fn the_stand_in_picture_is_the_size_asked_for() {
        let dir = std::env::temp_dir().join(format!("qassa-make-fake-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("p.png");
        fake_picture("a calm sea", (128, 192), &out, &|| true, &mut |_| {}).unwrap();
        let info = qassa_media::probe(&out).unwrap();
        assert_eq!((info.width, info.height), (128, 192));
        assert!(fake_picture("x", (64, 128), &dir.join("q.png"), &|| false, &mut |_| {}).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_export_note_is_written_only_for_ai_made_things() {
        let dir = std::env::temp_dir().join(format!("qassa-make-note-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("v.mp4").display().to_string();
        let mut tl = qassa_timeline::Timeline::default();
        write_note(&tl, &video);
        assert!(!Path::new(&format!("{video}.ai.txt")).exists());
        let id = qassa_timeline::Id::new("a");
        let mut asset = qassa_media::asset_from_file("a", Path::new(env!("CARGO_MANIFEST_DIR")).join("icons/32x32.png")).unwrap();
        asset.id = id.clone();
        tl.assets.insert(id.clone(), asset);
        let mut track = qassa_timeline::Track::new(qassa_timeline::Id::new("t"), qassa_timeline::TrackKind::Video);
        track.clips.push(qassa_timeline::Clip::new(qassa_timeline::Id::new("c"), id.clone(), Time::ZERO, Time::ZERO, Time::from_seconds(2.0)));
        tl.tracks.push(track);
        tl.ai_made.insert(id.clone(), record::mark(Kind::Picture));
        tl.credits.insert(id, record::credit(Kind::Picture));
        write_note(&tl, &video);
        let note = std::fs::read_to_string(format!("{video}.ai.txt")).unwrap();
        assert!(note.contains("32x32.png: picture made from words — Z-Image-Turbo"), "{note}");
        // Many files from one export: a note beside each video or sound, none beside captions.
        let files: Vec<String> = ["many.mp4", "many (square).mp4", "many.m4a", "many.srt"].iter().map(|n| dir.join(n).display().to_string()).collect();
        notes_in(&tl, &files);
        for (f, noted) in files.iter().zip([true, true, true, false]) {
            assert_eq!(Path::new(&format!("{f}.ai.txt")).exists(), noted, "{f}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
