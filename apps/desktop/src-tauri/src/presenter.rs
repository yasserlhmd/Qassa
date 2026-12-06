//! "Your presenter" (v1.10): a talking clip of a person whose lips are moved
//! to match new words (their copied voice reading text, a new recording, or
//! the sound already under the clip), one undo step, marked as AI.
//!
//! - Only for a person who said on camera, with a code shown at that
//!   moment, that they agree (the same check as "Your voice"), naming who
//!   may use their face when that is someone else. The take must show a
//!   live face speaking: the mouth opens and closes with the voice (a photo
//!   or a face held still is refused). Their face's fingerprints are kept,
//!   and the face in the clip must be theirs.
//! - Not on phones (no PyTorch there): the commands say "notHere".
//! - The models need PyTorch, so they come as the optional "Presenter pack"
//!   (`qassa_presenter::install`), set up on request after the size and this
//!   computer's verdict are shown, into the app's data folder.
//! - A talking photo is plumbed through the same helper but stays off
//!   unless turned on, and needs a strong graphics card.
//!
//! Errors the panels word themselves are codes, "presenter:<code>".
//!
//! Test switches (debug builds only, see `crate::testing`):
//! `QASSA_FAKE_PRESENTER=1` uses stand-ins: the pack "installs" without
//! downloads, the consent take is a coloured clip made here (red, or
//! `QASSA_FAKE_FACE`) whose drawn mouth opens with its hum
//! (`QASSA_FAKE_TAKE=still`: a mouth that never moves), a face's
//! fingerprint is its colour, and the result draws a mouth that opens with
//! the new words.

use crate::basics::{finish, made_dir, stamp, Recorder};
use crate::consenting::{now_secs, CONSENT_LASTS};
use qassa_clone::profile::Consent;
use qassa_clone::{audio, consent, notes};
use qassa_engine::device::{Accel, Level, PresenterFit};
use qassa_engine::Engine;
use qassa_presenter::backend::{FakePresenter, Helper, Presenter};
use qassa_presenter::faces::{self, Embedder, FaceMatch, FakeEmbedder, SFace, TakeProblem};
use qassa_presenter::install::{self, FakeRunner, Layout, Plan, PlanError, StepKind, SystemRunner};
use qassa_presenter::person::{People, Person};
use qassa_presenter::placement::{self, NewWords};
use qassa_presenter::protocol::{FaceAt, LipSyncJob, PhotoJob};
use qassa_presenter::PresenterError;
use qassa_timeline::{AiKind, AssetKind, Clip, Id, Time, TrackKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// Pictures looked at to check whose face is in a clip.
const CHECK_SAMPLES: usize = 8;

fn code(c: &str) -> String {
    format!("presenter:{c}")
}

/// The presenter can't run on a phone.
fn here() -> Result<(), String> {
    if cfg!(mobile) {
        Err(code("notHere"))
    } else {
        Ok(())
    }
}

pub(crate) fn fake() -> bool {
    crate::testing::on("QASSA_FAKE_PRESENTER")
}

fn root(app: &AppHandle) -> Result<PathBuf, String> {
    made_dir(app, "presenter")
}

fn layout(app: &AppHandle) -> Result<Layout, String> {
    Ok(Layout::new(root(app)?.join("pack")))
}

fn people(app: &AppHandle) -> Result<People, String> {
    Ok(People::new(root(app)?.join("people")))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    /// Talking photos (off unless turned on).
    photo: bool,
}

fn settings(app: &AppHandle) -> Settings {
    root(app).ok().and_then(|d| std::fs::read(d.join("settings.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_settings(app: &AppHandle, s: &Settings) -> Result<(), String> {
    std::fs::write(root(app)?.join("settings.json"), serde_json::to_vec_pretty(s).unwrap_or_default()).map_err(|e| e.to_string())
}

/// What this computer can do for the presenter: from the device screen's
/// saved facts (read now if there are none). The stand-in mode acts as a
/// computer with a strong NVIDIA card.
fn fit(app: &AppHandle) -> PresenterFit {
    if fake() {
        return PresenterFit { accel: Accel::Cuda, level: Level::Fast, seconds_per_second: 1.0, photo: true, reason: None };
    }
    let facts = crate::device::saved(app).map(|p| p.facts).unwrap_or_else(crate::device::facts);
    qassa_engine::device::presenter_fit(&facts)
}

/// A consent being given.
struct Pending {
    speaker: String,
    /// Who may use the face, when that is not the speaker.
    owner: Option<String>,
    lang: String,
    code: String,
    sentence: String,
    asked: Instant,
}

#[derive(Default)]
pub struct Presenting {
    pending: Mutex<Option<Pending>>,
    running: Arc<AtomicBool>,
    /// The helper, kept running between jobs (it takes a while to load).
    helper: Mutex<Option<Helper>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackView {
    installed: bool,
    outdated: bool,
    accel: Option<Accel>,
    /// Room the pack takes now.
    bytes: u64,
    /// What a setup would download and take, when it can run here.
    plan: Option<Plan>,
    /// Why it can't: the device fit's reason, or "system".
    problem: Option<&'static str>,
    fit: PresenterFit,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonView {
    id: String,
    name: String,
    created: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenterState {
    pack: PackView,
    people: Vec<PersonView>,
    /// Talking photos are turned on.
    photo: bool,
    fake: bool,
}

fn state_of(app: &AppHandle) -> Result<PresenterState, String> {
    let lay = layout(app)?;
    let st = install::status(&lay);
    let fit = fit(app);
    let models = qassa_clone::models::missing_bytes(&install::MODELS, &lay.models());
    let (plan, problem) = match install::plan(&fit, std::env::consts::OS, std::env::consts::ARCH, models) {
        Ok(p) => (Some(p), None),
        Err(PlanError::NotHere(r)) => (None, Some(r)),
        Err(PlanError::System) => (None, Some("system")),
        Err(PlanError::NotReady) => (None, Some("notReady")),
    };
    let people = people(app)?.list().iter().map(|p| PersonView { id: p.id.clone(), name: p.name.clone(), created: p.created }).collect();
    Ok(PresenterState {
        pack: PackView { installed: st.installed, outdated: st.outdated, accel: st.accel, bytes: st.bytes, plan, problem, fit },
        people,
        photo: settings(app).photo,
        fake: fake(),
    })
}

#[tauri::command]
pub async fn presenter_state(app: AppHandle) -> Result<PresenterState, String> {
    tauri::async_runtime::spawn_blocking(move || state_of(&app)).await.map_err(|e| e.to_string())?
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// Setting up: "uv", "python", "packages", "torch", "models", "finish".
    /// A job: "voice", "faces", "start", "lips" (with the helper's own
    /// stage in `detail`), "place".
    stage: String,
    progress: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    error: Option<String>,
    cancelled: bool,
}

fn done_from(r: Result<(), String>, running: &AtomicBool) -> Done {
    match r {
        Ok(()) => Done { error: None, cancelled: false },
        Err(e) if e == PresenterError::Cancelled.to_string() || e == code("cancelled") || !running.load(Ordering::SeqCst) => {
            Done { error: None, cancelled: true }
        }
        Err(e) => Done { error: Some(e), cancelled: false },
    }
}

fn emit(app: &AppHandle, stage: &str, progress: f32) {
    let _ = app.emit("presenter-progress", Progress { stage: stage.to_owned(), progress });
}

fn step_name(k: StepKind) -> &'static str {
    match k {
        StepKind::Uv => "uv",
        StepKind::Python => "python",
        StepKind::Packages => "packages",
        StepKind::Torch => "torch",
        StepKind::Models => "models",
        StepKind::Finish => "finish",
    }
}

/// Words for an error from the presenter crate: its code, for the panel.
fn crate_err(e: PresenterError) -> String {
    match e {
        PresenterError::Cancelled => PresenterError::Cancelled.to_string(),
        PresenterError::Helper { code: c, message } => {
            let known = ["outOfMemory", "noModel", "noTorch", "noGpu", "photoNotInPack", "noStart", "noHelper", "stopped", "version"];
            if known.contains(&c.as_str()) {
                code(&c)
            } else {
                format!("{}: {message}", code("helper"))
            }
        }
        PresenterError::Network(m) => format!("{}: {m}", code("network")),
        PresenterError::Install(m) => format!("{}: {m}", code("install")),
        e => e.to_string(),
    }
}

/// Sets up the Presenter pack in the background ("presenter-progress",
/// then "presenter-installed"). The person saw the size first.
#[tauri::command]
pub fn presenter_install(app: AppHandle, state: State<Presenting>) -> Result<(), String> {
    let lay = layout(&app)?;
    let fit = fit(&app);
    let models = qassa_clone::models::missing_bytes(&install::MODELS, &lay.models());
    let plan = install::plan(&fit, std::env::consts::OS, std::env::consts::ARCH, models).map_err(|e| match e {
        PlanError::NotHere(_) => code("notHere"),
        PlanError::System => code("system"),
        PlanError::NotReady => code("notReady"),
    })?;
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(code("busy"));
    }
    let flag = state.running.clone();
    std::thread::spawn(move || {
        let go = || flag.load(Ordering::SeqCst);
        let mut last = (StepKind::Uv, -1.0f32);
        let mut progress = |k: StepKind, p: f32| {
            if k != last.0 || p - last.1 >= 0.005 || p >= 1.0 {
                last = (k, p);
                emit(&app, step_name(k), p);
            }
            go()
        };
        let r = if fake() {
            let mut runner = FakeRunner { pause: Duration::from_millis(60), ..FakeRunner::default() };
            install::install(&plan, &lay, &mut runner, now_secs(), &go, &mut progress)
        } else {
            install::install(&plan, &lay, &mut SystemRunner, now_secs(), &go, &mut progress)
        };
        let done = done_from(r.map_err(crate_err), &flag);
        flag.store(false, Ordering::SeqCst);
        let _ = app.emit("presenter-installed", done);
    });
    Ok(())
}

/// Stops what runs (a setup or a job) and throws away a consent in progress.
#[tauri::command]
pub fn presenter_cancel(state: State<Presenting>) {
    state.running.store(false, Ordering::SeqCst);
    state.pending.lock().unwrap_or_else(PoisonError::into_inner).take();
}

/// Removes the Presenter pack (the people who agreed are kept).
#[tauri::command]
pub fn presenter_remove(app: AppHandle, state: State<Presenting>) -> Result<PresenterState, String> {
    if state.running.load(Ordering::SeqCst) {
        return Err(code("busy"));
    }
    state.helper.lock().unwrap_or_else(PoisonError::into_inner).take();
    install::remove(&layout(&app)?).map_err(|e| e.to_string())?;
    state_of(&app)
}

/// Turns talking photos on or off. On only where the card can run it.
#[tauri::command]
pub fn presenter_photo_save(app: AppHandle, on: bool) -> Result<PresenterState, String> {
    if on && !fit(&app).photo {
        return Err(code("photoCard"));
    }
    save_settings(&app, &Settings { photo: on })?;
    state_of(&app)
}

#[tauri::command]
pub fn presenter_delete(app: AppHandle, id: String) -> Result<PresenterState, String> {
    people(&app)?.delete(&id).map_err(|e| e.to_string())?;
    state_of(&app)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsentAsk {
    code: String,
    spaced: String,
    sentence: String,
}

/// Starts a consent: a new code and the sentence to read on camera.
/// `owner` is set when someone else will use the face (the person on
/// camera is `speaker`): the sentence names them.
#[tauri::command]
pub fn presenter_consent_start(state: State<Presenting>, speaker: String, owner: Option<String>, lang: String) -> Result<ConsentAsk, String> {
    here()?;
    let speaker = crate::consenting::name(&speaker).ok_or_else(|| code("noName"))?;
    let owner = owner.as_deref().and_then(crate::consenting::name);
    let lang = if lang == "ar" { "ar" } else { "en" }.to_owned();
    let c = crate::consenting::new_code();
    let sentence = qassa_presenter::person::sentence(&lang, &speaker, owner.as_deref(), &c);
    *state.pending.lock().unwrap_or_else(PoisonError::into_inner) =
        Some(Pending { speaker, owner, lang, code: c.clone(), sentence: sentence.clone(), asked: Instant::now() });
    Ok(ConsentAsk { spaced: consent::spaced(&c), code: c, sentence })
}

/// Starts saving the camera's take (pieces come with `recording_append`).
#[tauri::command(async)]
pub fn presenter_take_start(app: AppHandle, ext: String) -> Result<String, String> {
    crate::recording::start_in(&root(&app)?.join("takes"), &ext)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsentResult {
    ok: bool,
    heard: String,
    code_heard: bool,
    /// Words that must be said and were not heard (names, "agree", ...).
    missing: Vec<String>,
    /// What was wrong with the picture: "noFace", "many", "unsteady",
    /// "still" (the mouth hardly moved), "notInSync" (not with the voice).
    face: Option<&'static str>,
    person: Option<String>,
}

/// The stand-in face's box (the middle of the picture), as the stand-in finder gives it.
const FAKE_FACE: [f32; 4] = [0.25, 0.2, 0.5, 0.5];

/// How loud the stand-in speaker is at second `t`, 0..1: syllables about
/// three times a second.
fn fake_syllables(t: f32) -> f32 {
    0.1 + 0.9 * (0.5 + 0.5 * (t * 3.0 * std::f32::consts::TAU).sin())
}

/// A stand-in consent take: three seconds of a coloured picture (the
/// "face") with a drawn mouth, and a hum. The mouth opens as the hum gets
/// louder, like a person speaking; `still` keeps it as it is (a photo).
fn fake_take(path: &Path, rgb: [u8; 3], still: bool) -> Result<(), String> {
    let (w, h) = (240u32, 320u32);
    let quality = qassa_media::VideoQuality { hardware: false, ..qassa_media::VideoQuality::default() };
    let mut out = qassa_media::Mp4Writer::create(path, w, h, (30, 1), 48_000, quality).map_err(|e| e.to_string())?;
    let face: Vec<u8> = (0..w * h).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect();
    // Sound goes in with each picture, a frame's worth at a time, so the
    // encoders never back up.
    for i in 0..90i64 {
        let t = i as f32 / 30.0;
        let mut frame = qassa_media::RgbaFrame { width: w, height: h, data: face.clone(), time: Time::ZERO };
        qassa_presenter::backend::draw_mouth(&mut frame, FAKE_FACE, if still { 0.5 } else { fake_syllables(t) });
        out.write_video(&frame, i).map_err(|e| e.to_string())?;
        let hum: Vec<f32> = (0..1600)
            .flat_map(|n| {
                let k = (i * 1600 + n) as f32;
                let s = 0.3 * fake_syllables(k / 48_000.0) * (k * 220.0 * std::f32::consts::TAU / 48_000.0).sin();
                [s, s]
            })
            .collect();
        out.write_audio(&hum).map_err(|e| e.to_string())?;
    }
    out.finish().map_err(|e| e.to_string())
}

/// The stand-in take's face colour (`QASSA_FAKE_FACE`: red, blue or green)
/// and whether its mouth stays still (`QASSA_FAKE_TAKE=still`).
fn fake_take_switches() -> ([u8; 3], bool) {
    let rgb = match crate::testing::var("QASSA_FAKE_FACE").as_deref() {
        Some("blue") => [30, 30, 220],
        Some("green") => [30, 200, 60],
        _ => [220, 30, 30],
    };
    (rgb, crate::testing::var("QASSA_FAKE_TAKE").as_deref() == Some("still"))
}

/// Mono sound of a whole file at `rate`.
fn decode_all(path: &Path, rate: u32) -> Result<(Vec<f32>, f64), String> {
    let asset = qassa_media::asset_from_file("x", path).map_err(|e| e.to_string())?;
    let seconds = asset.duration.as_seconds();
    if !asset.has_audio {
        return Ok((vec![], seconds));
    }
    let pcm = crate::myvoice::decode_range(&path.display().to_string(), asset.audio, Time::ZERO, asset.duration, rate)?;
    Ok((pcm, seconds))
}

/// The face model: SFace from the pack, or the stand-in.
fn embedder(app: &AppHandle) -> Result<Box<dyn Embedder>, String> {
    if fake() {
        return Ok(Box::new(FakeEmbedder));
    }
    let lay = layout(app)?;
    if !install::status(&lay).installed {
        return Err(code("noPack"));
    }
    Ok(Box::new(SFace::load(&faces::SFACE.path_in(&lay.models())).map_err(crate_err)?))
}

/// Finds faces, biggest first: the engine's face finder, or (stand-in) the
/// middle of the picture.
fn finder() -> Box<dyn FnMut(&qassa_media::RgbaFrame) -> Vec<[f32; 4]>> {
    if fake() {
        return Box::new(|_| vec![FAKE_FACE]);
    }
    let mut f = qassa_engine::faces::FaceFinder::new();
    Box::new(move |frame| f.face_boxes(frame))
}

fn take_problem(p: TakeProblem) -> &'static str {
    match p {
        TakeProblem::NoFace => "noFace",
        TakeProblem::Many => "many",
        TakeProblem::Unsteady => "unsteady",
        TakeProblem::Still => "still",
        TakeProblem::NotInSync => "notInSync",
    }
}

/// What a consent take is checked against.
struct Asked {
    speaker: String,
    owner: Option<String>,
    lang: String,
    code: String,
    sentence: String,
}

/// Ends the camera take (`take` is the recording's id; none in the stand-in
/// mode) and checks it: the code, the names and most of the sentence heard,
/// one steady face, and that face speaking the words (its mouth moving with
/// the voice). Then the person is kept, with their face's fingerprints.
#[tauri::command(async)]
pub fn presenter_consent_check(app: AppHandle, state: State<'_, Presenting>, take: Option<String>) -> Result<ConsentResult, String> {
    let asked = {
        let p = state.pending.lock().unwrap_or_else(PoisonError::into_inner);
        p.as_ref().filter(|p| p.asked.elapsed() < CONSENT_LASTS).map(|p| Asked {
            speaker: p.speaker.clone(),
            owner: p.owner.clone(),
            lang: p.lang.clone(),
            code: p.code.clone(),
            sentence: p.sentence.clone(),
        })
    };
    let Some(asked) = asked else {
        // No consent (or it ran out): the take is not kept, not even in part.
        if let Some(id) = &take {
            crate::recording::cancel_rec(id);
        }
        return Err(code("noConsent"));
    };
    let file = match take {
        Some(id) => crate::recording::finish_rec(&id)?,
        None if fake() => {
            let dir = root(&app)?.join("takes");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let f = dir.join(format!("take-{}.mp4", stamp()));
            let (rgb, still) = fake_take_switches();
            fake_take(&f, rgb, still)?;
            f
        }
        None => return Err(code("noTake")),
    };
    let r = check_take(&app, &file, &asked);
    if !matches!(r, Ok(ConsentResult { ok: true, .. })) {
        let _ = std::fs::remove_file(&file);
    }
    if matches!(r, Ok(ConsentResult { ok: true, .. })) {
        state.pending.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
    r
}

fn check_take(app: &AppHandle, file: &Path, asked: &Asked) -> Result<ConsentResult, String> {
    let (pcm, seconds) = decode_all(file, qassa_speech::SAMPLE_RATE)?;
    if seconds < 2.0 || pcm.len() < qassa_speech::SAMPLE_RATE as usize * 2 {
        return Err(code("tooShort"));
    }
    let running = AtomicBool::new(true);
    let heard = crate::consenting::hear(app, &pcm, &asked.sentence, &asked.lang, &running)?;
    let must = consent::must_hear(&asked.lang, &asked.speaker, asked.owner.as_deref(), consent::Use::Lips);
    let check = consent::check(&heard, &asked.sentence, &asked.code, &must);
    if !check.ok() {
        return Ok(ConsentResult { ok: false, heard, code_heard: check.code, missing: check.missing, face: None, person: None });
    }
    let refused =
        |heard: String, p: TakeProblem| ConsentResult { ok: false, heard, code_heard: true, missing: vec![], face: Some(take_problem(p)), person: None };
    let mut emb = embedder(app)?;
    let mut find = finder();
    let span = Time::from_seconds(seconds);
    let seen = faces::look(file, Time::ZERO, span, CHECK_SAMPLES, &mut *find, &mut *emb, &mut |_| true).map_err(crate_err)?;
    let prints = match faces::take_prints(&seen) {
        Ok(p) => p,
        Err(p) => return Ok(refused(heard, p)),
    };
    // A live face saying the words: its mouth opens and closes with the voice.
    let mouth = faces::watch_mouth(file, Time::ZERO, span, &mut *find, &mut |_| true).map_err(crate_err)?;
    if let Err(p) = faces::judge_live(faces::live(&mouth, &pcm, qassa_speech::SAMPLE_RATE)) {
        return Ok(refused(heard, p));
    }
    let ppl = people(app)?;
    std::fs::create_dir_all(&ppl.dir).map_err(|e| e.to_string())?;
    let id = ppl.new_id(stamp());
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("webm");
    let person = Person {
        id: id.clone(),
        name: asked.speaker.clone(),
        created: now_secs(),
        consent: Consent {
            speaker: asked.speaker.clone(),
            owner: asked.owner.clone(),
            code: asked.code.clone(),
            sentence: asked.sentence.clone(),
            heard: heard.clone(),
            at: now_secs(),
            language: asked.lang.clone(),
        },
        embedder: emb.name().to_owned(),
        faces: prints,
        take: format!("consent.{ext}"),
    };
    ppl.save(&person, file).map_err(|e| e.to_string())?;
    Ok(ConsentResult { ok: true, heard, code_heard: true, missing: vec![], face: None, person: Some(id) })
}

// ---- Matching lips to new words ----

/// Where the new words come from.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Source {
    /// A copied voice reads `text` (word notes applied).
    Voice { profile: String, text: String },
    /// What the microphone just recorded (started with `voice_start`).
    Recorded,
    /// The sound already on other tracks under the clip (a voice-over, a
    /// changed voice, fixed words).
    Under,
}

/// The new words, ready for the job.
enum Words {
    Voice { profile: String, text: String },
    Recorded(Vec<f32>, u32),
    Under,
}

/// Matches the lips of a talking clip (or a photo, when talking photos are
/// on) to new words, in the background: "presenter-progress", then
/// "presenter-done". The person in it must be `person`, who agreed.
#[tauri::command]
pub fn presenter_lip_sync(
    app: AppHandle,
    state: State<Presenting>,
    recorder: State<Recorder>,
    clip: Id,
    person: String,
    source: Source,
    tag: Option<String>,
) -> Result<(), String> {
    here()?;
    let words = match source {
        Source::Voice { profile, text } if !text.trim().is_empty() => Words::Voice { profile, text },
        Source::Voice { .. } => return Err(code("noText")),
        Source::Recorded => {
            let (samples, rate, error) = finish(&recorder).ok_or_else(|| code("notRecording"))?;
            if let Some(e) = error {
                return Err(e);
            }
            if rate == 0 || samples.len() < rate as usize / 2 {
                return Err(code("tooShort"));
            }
            Words::Recorded(samples, rate)
        }
        Source::Under => Words::Under,
    };
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(code("busy"));
    }
    let flag = state.running.clone();
    std::thread::spawn(move || {
        let r = lip_sync(&app, &flag, &clip, &person, words, tag);
        let done = done_from(r, &flag);
        flag.store(false, Ordering::SeqCst);
        let _ = app.emit("presenter-done", done);
    });
    Ok(())
}

/// The clip, its file and what kind it is, read with the project locked.
fn read_clip(app: &AppHandle, clip_id: &Id) -> Result<(Clip, qassa_timeline::Asset), String> {
    let engine = app.state::<Mutex<Engine>>();
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let tl = engine.timeline();
    let track = tl.tracks.iter().find(|t| t.clips.iter().any(|c| &c.id == clip_id)).ok_or_else(|| code("noClip"))?;
    if track.kind != TrackKind::Video {
        return Err(code("notPicture"));
    }
    let clip = track.clips.iter().find(|c| &c.id == clip_id).cloned().ok_or_else(|| code("noClip"))?;
    let asset = tl.assets.get(&clip.asset).cloned().ok_or_else(|| code("noClip"))?;
    if !matches!(asset.kind, AssetKind::Video | AssetKind::Image) {
        return Err(code("notPicture"));
    }
    if clip.speed != 1.0 {
        return Err(code("speed"));
    }
    Ok((clip, asset))
}

/// The sound on the other tracks under `clip`, mixed, at `rate`.
fn sound_under(app: &AppHandle, clip: &Clip, rate: u32) -> Result<Vec<f32>, String> {
    let parts: Vec<(Time, Time, Time, String, qassa_timeline::AudioSetup, f32)> = {
        let engine = app.state::<Mutex<Engine>>();
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        let tl = engine.timeline();
        tl.tracks
            .iter()
            .filter(|t| !t.muted && !t.clips.iter().any(|c| c.id == clip.id))
            .flat_map(|t| t.clips.iter())
            .filter(|c| c.speed == 1.0 && c.volume > 0.0 && c.start < clip.end() && c.end() > clip.start)
            .filter_map(|c| tl.assets.get(&c.asset).filter(|a| a.has_audio).map(|a| (c, a)))
            .map(|(c, a)| {
                let from = c.start.max(clip.start);
                let to = c.end().min(clip.end());
                (from - clip.start, c.source_in + (from - c.start), c.source_in + (to - c.start), a.path.clone(), a.audio, c.volume)
            })
            .collect()
    };
    let total = (clip.duration.as_seconds() * rate as f64).round() as usize;
    let mut mix = vec![0.0f32; total];
    for (offset, a, b, path, setup, volume) in parts {
        let pcm = crate::myvoice::decode_range(&path, setup, a, b, rate)?;
        let at = (offset.as_seconds() * rate as f64).round() as usize;
        for (i, s) in pcm.iter().enumerate() {
            if let Some(m) = mix.get_mut(at + i) {
                *m += s * volume;
            }
        }
    }
    Ok(mix)
}

/// `pcm` made exactly `len` samples long (cut, or quiet added).
pub fn fit_to(mut pcm: Vec<f32>, len: usize) -> Vec<f32> {
    pcm.resize(len, 0.0);
    pcm
}

/// Faces in the clip's stretch every half second, for the helper.
fn faces_for(path: &Path, from: Time, to: Time, still: bool, find: &mut dyn FnMut(&qassa_media::RgbaFrame) -> Vec<[f32; 4]>) -> Result<Vec<FaceAt>, String> {
    let mut dec = qassa_media::VideoDecoder::open(path).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut t = from;
    loop {
        let frame = dec.frame_at(t, 640, 640).map_err(|e| e.to_string())?;
        out.push(FaceAt { t: (t - from).as_seconds(), rect: find(&frame).first().copied() });
        t = t + qassa_engine::faces::FACE_STEP;
        if still || t >= to {
            break;
        }
    }
    Ok(out)
}

fn face_answer(m: FaceMatch) -> Result<(), String> {
    match m {
        FaceMatch::Same => Ok(()),
        FaceMatch::Different => Err(code("notThisPerson")),
        FaceMatch::Unsure => Err(code("unsure")),
        FaceMatch::NoFace => Err(code("noFace")),
    }
}

/// The helper, started if needed (kept for the next job).
fn helper(app: &AppHandle) -> Result<Helper, String> {
    if let Some(h) = app.state::<Presenting>().helper.lock().unwrap_or_else(PoisonError::into_inner).take() {
        return Ok(h);
    }
    let lay = layout(app)?;
    let st = install::status(&lay);
    if !st.installed {
        return Err(code(if st.outdated { "packOld" } else { "noPack" }));
    }
    let args = vec!["--models".to_owned(), lay.models().display().to_string()];
    let h = Helper::start(&lay.python(), &lay.helper(), &args, &lay.log(), qassa_presenter::backend::START_TIMEOUT).map_err(crate_err)?;
    if h.device == "cpu" {
        return Err(code("noGpu"));
    }
    Ok(h)
}

fn lip_sync(app: &AppHandle, running: &AtomicBool, clip_id: &Id, person_id: &str, words: Words, tag: Option<String>) -> Result<(), String> {
    let go = || running.load(Ordering::SeqCst);
    let (clip, asset) = read_clip(app, clip_id)?;
    let photo = asset.kind == AssetKind::Image;
    if photo && !(settings(app).photo && fit(app).photo) {
        return Err(code("photoOff"));
    }
    if !fake() && !install::status(&layout(app)?).installed {
        return Err(code("noPack"));
    }
    let person = people(app)?.load(person_id).map_err(|_| code("noPerson"))?;
    let path = PathBuf::from(&asset.path);
    let (from, to) = if photo { (Time::ZERO, Time::from_seconds(0.04)) } else { placement::stretch(&clip) };

    // 1. Whose face is it? Only the person who agreed.
    emit(app, "faces", 0.0);
    let mut emb = embedder(app)?;
    if emb.name() != person.embedder {
        return Err(code("oldPrints"));
    }
    let mut find = finder();
    let samples = if photo { 1 } else { CHECK_SAMPLES };
    let seen = faces::look(&path, from, to, samples, &mut *find, &mut *emb, &mut |p| {
        emit(app, "faces", p * 0.5);
        go()
    })
    .map_err(crate_err)?;
    face_answer(faces::face_match(&person.faces, &seen))?;
    let face_track = faces_for(&path, from, to, photo, &mut *find)?;
    emit(app, "faces", 1.0);

    // 2. The new words, as a 16 kHz WAV for the helper (as long as the
    //    clip), and the file that goes under the picture. Files made for a
    //    job that does not end on the timeline are removed.
    let rate = qassa_speech::SAMPLE_RATE;
    let work = root(app)?.join("work");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let n = stamp();
    let mut made = Tidy::default();
    let (pcm, new_words): (Vec<f32>, Option<NewWords>) = match words {
        Words::Under => (sound_under(app, &clip, rate)?, None),
        Words::Recorded(samples, r) => {
            let file = made_dir(app, "voice-overs")?.join(format!("presenter-{n}.wav"));
            made.0.push(file.clone());
            audio::write_wav(&file, &samples, r).map_err(|e| e.to_string())?;
            let a = qassa_media::asset_from_file("x", &file).map_err(|e| e.to_string())?;
            (audio::resample(&samples, r, rate), Some(NewWords { asset: a, mark: None }))
        }
        Words::Voice { profile, text } => {
            let file = made_dir(app, "voice-overs")?.join(format!("presenter-{n}.wav"));
            made.0.push(file.clone());
            let said = notes::apply(&text, &crate::myvoice::word_notes(app));
            let mark = crate::myvoice::speak_with_profile(app, running, &profile, &said, &file, &|_: &'static str, p: f32| emit(app, "voice", p))?;
            let (samples, r) = audio::read_wav(&file).map_err(|e| e.to_string())?;
            let a = qassa_media::asset_from_file("x", &file).map_err(|e| e.to_string())?;
            (audio::resample(&samples, r, rate), Some(NewWords { asset: a, mark: Some(mark) }))
        }
    };
    if !go() {
        return Err(code("cancelled"));
    }
    let loud = pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len().max(1) as f32;
    if loud < 1e-7 {
        return Err(code("noWords"));
    }
    let length =
        if photo { pcm.len().min((clip.duration.as_seconds() * rate as f64) as usize) } else { (clip.duration.as_seconds() * rate as f64).round() as usize };
    let wav = work.join(format!("words-{n}.wav"));
    made.0.push(wav.clone());
    audio::write_wav(&wav, &fit_to(pcm, length), rate).map_err(|e| e.to_string())?;

    // 3. The picture.
    let out = made_dir(app, "presenter-videos")?.join(format!("{}-{n}.mp4", if photo { "photo" } else { "lips" }));
    made.0.push(out.clone());
    let mut presenter: Box<dyn PresenterBox> = if fake() {
        Box::new(Stand(FakePresenter))
    } else {
        emit(app, "start", 0.0);
        Box::new(Real(helper(app)?))
    };
    let mut progress = |stage: &str, p: f32| {
        if p >= 0.0 {
            let _ = app.emit("presenter-progress", Progress { stage: format!("lips:{stage}"), progress: p });
        }
        go()
    };
    let id = format!("q{n}");
    let r = if photo {
        presenter.get().photo(
            &PhotoJob {
                id,
                image: asset.path.clone(),
                audio: wav.display().to_string(),
                out: out.display().to_string(),
                fps: 25,
                width: asset.width,
                height: asset.height,
                face: face_track.first().and_then(|f| f.rect),
            },
            &mut progress,
        )
    } else {
        presenter.get().lip_sync(
            &LipSyncJob {
                id,
                video: asset.path.clone(),
                from: from.as_seconds(),
                to: to.as_seconds(),
                audio: wav.display().to_string(),
                out: out.display().to_string(),
                width: asset.width,
                height: asset.height,
                faces: face_track,
            },
            &mut progress,
        )
    };
    let _ = std::fs::remove_file(&wav);
    // Only a helper that finished its job well is kept for the next one: one
    // that failed, hung or was stopped starts afresh.
    if r.is_ok() {
        presenter.keep(app);
    }
    r.map_err(crate_err)?;

    // 4. On the timeline, one undo step.
    emit(app, "place", 0.0);
    let mut video = qassa_media::asset_from_file("x", &out).map_err(|e| e.to_string())?;
    let engine = app.state::<Mutex<Engine>>();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let still = engine.timeline().tracks.iter().flat_map(|t| t.clips.iter()).find(|c| &c.id == clip_id).is_some_and(|c| *c == clip);
    if !still {
        return Err(code("changed"));
    }
    video.id = engine.new_id("asset");
    let words = new_words.map(|mut w| {
        w.asset.id = engine.new_id("asset");
        w
    });
    let kind = if photo { AiKind::TalkingPhoto } else { AiKind::LipSync };
    let ops = placement::place_ops(&mut engine, &clip, video, kind, &person.name, words, tag.as_deref());
    engine.apply_ops(if photo { placement::PHOTO_LABEL } else { placement::LABEL }, ops).map_err(|e| e.to_string())?;
    made.0.clear();
    Ok(())
}

/// Files a job made, removed when it stops before they are on the timeline.
#[derive(Default)]
struct Tidy(Vec<PathBuf>);

impl Drop for Tidy {
    fn drop(&mut self) {
        for f in &self.0 {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// The stand-in or the helper, so the helper can be put back for next time.
trait PresenterBox {
    fn get(&mut self) -> &mut dyn Presenter;
    fn keep(self: Box<Self>, app: &AppHandle);
}

struct Stand(FakePresenter);
struct Real(Helper);

impl PresenterBox for Stand {
    fn get(&mut self) -> &mut dyn Presenter {
        &mut self.0
    }
    fn keep(self: Box<Self>, _: &AppHandle) {}
}

impl PresenterBox for Real {
    fn get(&mut self) -> &mut dyn Presenter {
        &mut self.0
    }
    fn keep(self: Box<Self>, app: &AppHandle) {
        let mut h = self.0;
        if h.alive() {
            *app.state::<Presenting>().helper.lock().unwrap_or_else(PoisonError::into_inner) = Some(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_words_are_made_as_long_as_the_clip() {
        assert_eq!(fit_to(vec![1.0; 5], 3), vec![1.0; 3]);
        assert_eq!(fit_to(vec![1.0; 2], 4), vec![1.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn only_the_same_face_goes_on() {
        assert!(face_answer(FaceMatch::Same).is_ok());
        assert_eq!(face_answer(FaceMatch::Different), Err("presenter:notThisPerson".into()));
        assert_eq!(face_answer(FaceMatch::Unsure), Err("presenter:unsure".into()));
        assert_eq!(face_answer(FaceMatch::NoFace), Err("presenter:noFace".into()));
        assert_eq!(take_problem(TakeProblem::Many), "many");
        assert_eq!(take_problem(TakeProblem::Still), "still");
        assert_eq!(take_problem(TakeProblem::NotInSync), "notInSync");
    }

    #[test]
    fn helper_errors_become_codes_the_panel_words() {
        assert_eq!(crate_err(PresenterError::Helper { code: "outOfMemory".into(), message: "x".into() }), "presenter:outOfMemory");
        assert!(crate_err(PresenterError::Helper { code: "failed".into(), message: "boom".into() }).ends_with("boom"));
        assert_eq!(crate_err(PresenterError::Cancelled), "cancelled");
        let running = AtomicBool::new(true);
        assert!(done_from(Err("cancelled".into()), &running).cancelled);
        assert!(done_from(Err("presenter:noFace".into()), &running).error.is_some());
        assert!(done_from(Ok(()), &running).error.is_none());
        assert_eq!(step_name(StepKind::Torch), "torch");
    }

    #[test]
    fn the_stand_in_take_is_a_coloured_clip_with_sound() {
        let p = std::env::temp_dir().join(format!("qassa-fake-take-{}.mp4", std::process::id()));
        fake_take(&p, [220, 30, 30], false).unwrap();
        let (pcm, seconds) = decode_all(&p, 16_000).unwrap();
        assert!((seconds - 3.0).abs() < 0.2, "{seconds}");
        assert!(pcm.len() > 16_000 * 2);
        let frame = qassa_media::VideoDecoder::open(&p).unwrap().frame_at(Time::from_seconds(1.0), 64, 64).unwrap();
        assert!(frame.data[0] > 150 && frame.data[2] < 90, "red");
        let _ = std::fs::remove_file(p);
    }

    /// The liveness check on a stand-in take, as the consent check runs it.
    fn judge(still: bool) -> Result<(), TakeProblem> {
        let p = std::env::temp_dir().join(format!("qassa-fake-live-{still}-{}.mp4", std::process::id()));
        fake_take(&p, [220, 30, 30], still).unwrap();
        let (pcm, seconds) = decode_all(&p, 16_000).unwrap();
        let mouth = faces::watch_mouth(&p, Time::ZERO, Time::from_seconds(seconds), &mut |_| vec![FAKE_FACE], &mut |_| true).unwrap();
        let _ = std::fs::remove_file(p);
        faces::judge_live(faces::live(&mouth, &pcm, 16_000))
    }

    #[test]
    fn a_take_whose_mouth_moves_with_the_voice_passes_and_a_still_one_does_not() {
        assert_eq!(judge(false), Ok(()));
        assert_eq!(judge(true), Err(TakeProblem::Still));
    }
}
