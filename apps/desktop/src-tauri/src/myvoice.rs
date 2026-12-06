//! "Your voice" (v1.9): a copy of the person's own voice, made from a
//! reading they record live after a consent check; another person's voice
//! the same way, with that person's own consent; word notes; reading text
//! in a copied voice; changing a reading into another consented voice; and
//! fixing one word that was said wrong.
//!
//! Voices are kept in the app's data folder ("voices/profiles"), never in a
//! project, and are only shared with the person's other devices when they
//! turn that on. There is no command that makes a voice from a file: the
//! sound only ever comes from the microphone, after the consent code was
//! heard in the same session, and the reading must be the same voice as the
//! consent (their tones are compared before a voice is made).
//!
//! Phones can't make or use copied voices (their model runs in the AI
//! helper program, which phones don't have): the commands say "notHere".
//!
//! Errors the panels word themselves are codes, "voice:<code>".
//!
//! Test switches (debug builds only, see `crate::testing`):
//! `QASSA_FAKE_CLONE=1` uses the stand-in voice maker and changer (no
//! downloads). With `QASSA_FAKE_SPEECH=1` the consent is "heard" as read,
//! or as `QASSA_FAKE_HEARD` when that is set (to test a wrong code).

use crate::basics::{finish, made_dir, stamp, start_mic, Recorder};
use crate::consenting::{now_secs, CONSENT_LASTS};
use crate::{snapshot, Shared, Snapshot};
use qassa_clone::backend::{same_voice, Cloner, Converter, FakeCloner, FakeConverter, Reference};
use qassa_clone::notes::WordNote;
use qassa_clone::profile::{Consent, Profile, Store, CONSENT_AUDIO, READING_AUDIO, REFERENCE_AUDIO};
use qassa_clone::{audar, audio, consent, models, notes, openvoice, CloneError};
use qassa_engine::Engine;
use qassa_presenter::placement::free_audio_track;
use qassa_timeline::{AiKind, AiMade, AudioSetup, Clip, Id, Op, Time, Transcript, Word};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, State};

pub const FIX_LABEL: &str = "Fix a word";
pub const CHANGE_LABEL: &str = "Change voice";
/// A voice id that means a copied voice: "profile:<id>".
pub const PROFILE_PREFIX: &str = "profile:";

fn code(c: &str) -> String {
    format!("voice:{c}")
}

/// Copied voices can't be made or used on a phone.
fn here() -> Result<(), String> {
    if cfg!(mobile) {
        Err(code("notHere"))
    } else {
        Ok(())
    }
}

pub(crate) fn fake() -> bool {
    crate::testing::on("QASSA_FAKE_CLONE")
}

/// The profile id in a voice id like "profile:v1a2", if it is one.
pub fn profile_id(voice: &str) -> Option<&str> {
    voice.strip_prefix(PROFILE_PREFIX)
}

/// Where voices and their settings live (`QASSA_PROJECTS_DIR/.voices` in tests).
pub(crate) fn root(app: &AppHandle) -> Result<PathBuf, String> {
    made_dir(app, "voices")
}

pub(crate) fn profiles_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(root(app)?.join("profiles"))
}

fn store(app: &AppHandle) -> Result<Store, String> {
    Ok(Store::new(profiles_dir(app)?))
}

fn model_dir(app: &AppHandle) -> Option<PathBuf> {
    crate::captions::models_dir(app).map(|d| d.join("voice-maker"))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    notes: Vec<WordNote>,
    /// Share voices with the person's other devices (off unless turned on).
    sync: bool,
}

fn settings(app: &AppHandle) -> Settings {
    root(app).ok().and_then(|d| std::fs::read(d.join("settings.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_settings(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let path = root(app)?.join("settings.json");
    std::fs::write(&path, serde_json::to_vec_pretty(s).unwrap_or_default()).map_err(|e| e.to_string())
}

/// The person's word notes (for read-aloud and captions).
pub fn word_notes(app: &AppHandle) -> Vec<WordNote> {
    settings(app).notes
}

/// Whether voices are shared with the person's other devices.
pub fn sync_on(app: &AppHandle) -> bool {
    settings(app).sync
}

/// A consent being given: what was asked, and (once heard) what was heard.
/// It stays until the voice is saved, so a reading that failed can be tried
/// again without a new consent (while it lasts).
#[derive(Clone)]
struct Pending {
    speaker: String,
    owner: Option<String>,
    lang: String,
    code: String,
    sentence: String,
    asked: Instant,
    heard: Option<String>,
    /// The consent recording, until the voice is saved.
    audio: Option<PathBuf>,
}

#[derive(Default)]
pub struct YourVoice {
    pending: Mutex<Option<Pending>>,
    running: Arc<AtomicBool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    id: String,
    name: String,
    own: bool,
    language: String,
    created: u64,
    /// It can read text (the voice maker's codes are there).
    can_read: bool,
    /// Readings can be changed into it.
    can_change: bool,
}

impl From<&Profile> for ProfileView {
    fn from(p: &Profile) -> ProfileView {
        ProfileView {
            id: p.id.clone(),
            name: p.name.clone(),
            own: p.own,
            language: p.language.clone(),
            created: p.created,
            can_read: !p.codes.is_empty(),
            can_change: !p.tone.is_empty(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceState {
    profiles: Vec<ProfileView>,
    notes: Vec<WordNote>,
    sync: bool,
    /// Bytes to download before a voice can be made and read with (0: ready).
    make_bytes: u64,
    /// Bytes to download before a reading can be changed into another voice.
    change_bytes: u64,
}

fn state_of(app: &AppHandle) -> VoiceState {
    let s = settings(app);
    let dir = model_dir(app);
    let missing = |files: &[models::ModelFile]| {
        if fake() {
            0
        } else {
            dir.as_ref().map_or_else(|| files.iter().map(|f| f.approx_bytes).sum(), |d| models::missing_bytes(files, d))
        }
    };
    VoiceState {
        profiles: store(app).map(|st| st.list().iter().map(ProfileView::from).collect()).unwrap_or_default(),
        notes: s.notes,
        sync: s.sync,
        make_bytes: missing(&[&audar::FILES[..], &openvoice::FILES[..]].concat()),
        change_bytes: missing(&openvoice::FILES),
    }
}

#[tauri::command]
pub fn voice_profiles(app: AppHandle) -> VoiceState {
    state_of(&app)
}

#[tauri::command]
pub fn voice_delete(app: AppHandle, id: String) -> Result<VoiceState, String> {
    store(&app)?.delete(&id).map_err(|e| e.to_string())?;
    Ok(state_of(&app))
}

#[tauri::command]
pub fn voice_notes_save(app: AppHandle, notes: Vec<WordNote>) -> Result<VoiceState, String> {
    let mut s = settings(&app);
    s.notes = notes::tidy(notes);
    save_settings(&app, &s)?;
    Ok(state_of(&app))
}

/// How `text` will be read with the notes applied.
#[tauri::command]
pub fn voice_notes_try(app: AppHandle, text: String) -> String {
    notes::apply(&text, &word_notes(&app))
}

/// Turns sharing voices with the person's other devices on or off. Takes
/// effect the next time Qassa starts.
#[tauri::command]
pub fn voice_sync_save(app: AppHandle, on: bool) -> Result<VoiceState, String> {
    let mut s = settings(&app);
    s.sync = on;
    save_settings(&app, &s)?;
    Ok(state_of(&app))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsentAsk {
    code: String,
    /// The code with spaces, as shown.
    spaced: String,
    sentence: String,
}

/// Starts a consent: makes a new code and the sentence to read, and starts
/// the microphone. `owner` is set when the voice is someone else's (the
/// person reading is `speaker`; `owner` is who may use it).
#[tauri::command]
pub fn voice_consent_start(
    state: State<YourVoice>,
    recorder: State<Recorder>,
    speaker: String,
    owner: Option<String>,
    lang: String,
) -> Result<ConsentAsk, String> {
    here()?;
    let speaker = crate::consenting::name(&speaker).ok_or_else(|| code("noName"))?;
    let owner = owner.as_deref().and_then(crate::consenting::name);
    // A voice being made still needs its consent.
    if state.running.load(Ordering::SeqCst) {
        return Err(code("busy"));
    }
    let lang = if lang == "ar" { "ar" } else { "en" }.to_owned();
    let c = crate::consenting::new_code();
    let sentence = consent::sentence(&lang, &speaker, owner.as_deref(), &c);
    finish(&recorder);
    start_mic(&recorder)?;
    let new = Pending { speaker, owner, lang, code: c.clone(), sentence: sentence.clone(), asked: Instant::now(), heard: None, audio: None };
    // The consent it replaces is not needed any more: nor is its recording.
    if let Some(old) = state.pending.lock().unwrap_or_else(PoisonError::into_inner).replace(new) {
        forget(old);
    }
    Ok(ConsentAsk { spaced: consent::spaced(&c), code: c, sentence })
}

/// Throws away a consent's recording.
fn forget(p: Pending) {
    if let Some(a) = p.audio {
        let _ = std::fs::remove_file(a);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsentResult {
    ok: bool,
    heard: String,
    /// The code was heard (if not, the sentence may still have been).
    code_heard: bool,
    /// Words that must be said and were not heard (names, "agree", ...).
    missing: Vec<String>,
}

/// Mono sound at 16 kHz from the microphone's take.
fn to_16k(samples: &[f32], rate: u32) -> Vec<f32> {
    audio::resample(samples, rate, qassa_speech::SAMPLE_RATE)
}

/// What the speech model hears in 16 kHz sound, as timed words.
pub(crate) fn listen(app: &AppHandle, pcm: &[f32], lang: &str, running: &AtomicBool) -> Result<Vec<Word>, String> {
    let mut t: Box<dyn qassa_speech::Transcriber> = if crate::captions::fake() { Box::new(qassa_speech::FakeTranscriber) } else { whisper(app, running)? };
    let (_, words) = t.transcribe(pcm, Some(lang), &mut |_| running.load(Ordering::SeqCst)).map_err(|e| e.to_string())?;
    Ok(qassa_speech::tidy(words))
}

#[cfg(feature = "whisper")]
fn whisper(app: &AppHandle, running: &AtomicBool) -> Result<Box<dyn qassa_speech::Transcriber>, String> {
    let dir = crate::captions::models_dir(app).ok_or("no folder for the speech model")?;
    let model = crate::models::speech_model(app);
    if !model.is_ready_in(&dir) {
        qassa_speech::download_model(&model, model.url, &dir, &mut |done, total| {
            let _ = app.emit("voice-progress", Progress { stage: "download", progress: done as f32 / total.max(1) as f32 });
            running.load(Ordering::SeqCst)
        })
        .map_err(|e| e.to_string())?;
    }
    Ok(Box::new(qassa_speech::WhisperTranscriber::load(model.path_in(&dir)).map_err(|e| e.to_string())?))
}

#[cfg(not(feature = "whisper"))]
fn whisper(_: &AppHandle, _: &AtomicBool) -> Result<Box<dyn qassa_speech::Transcriber>, String> {
    Err("This build of Qassa has no speech recognition.".into())
}

/// Stops the microphone and checks the consent was read with its code.
#[tauri::command(async)]
pub fn voice_consent_check(app: AppHandle, state: State<'_, YourVoice>, recorder: State<'_, Recorder>) -> Result<ConsentResult, String> {
    let (samples, rate, error) = finish(&recorder).ok_or_else(|| code("notRecording"))?;
    if let Some(e) = error {
        return Err(e);
    }
    let p = state.pending.lock().unwrap_or_else(PoisonError::into_inner).clone().ok_or_else(|| code("noConsent"))?;
    if rate == 0 || samples.len() < rate as usize * 2 {
        return Err(code("tooShort"));
    }
    let pcm = to_16k(&samples, rate);
    let running = AtomicBool::new(true);
    let heard = crate::consenting::hear(&app, &pcm, &p.sentence, &p.lang, &running)?;
    // Another person's consent must name them, who may use the voice, and
    // what they agree to, whatever else was missed.
    let must = consent::must_hear(&p.lang, &p.speaker, p.owner.as_deref(), consent::Use::Voice);
    let check = consent::check(&heard, &p.sentence, &p.code, &must);
    let ok = check.ok();
    if ok {
        let staged = root(&app)?.join(format!("consent-{}.wav", stamp()));
        audio::write_wav(&staged, &samples, rate).map_err(|e| e.to_string())?;
        let mut pending = state.pending.lock().unwrap_or_else(PoisonError::into_inner);
        match pending.as_mut() {
            Some(now) if now.code == p.code => {
                now.heard = Some(heard.clone());
                // Read again: the earlier recording is not needed.
                if let Some(old) = now.audio.replace(staged) {
                    let _ = std::fs::remove_file(old);
                }
            }
            _ => {
                let _ = std::fs::remove_file(&staged);
                return Err(code("noConsent"));
            }
        }
    }
    Ok(ConsentResult { ok, heard, code_heard: check.code, missing: check.missing })
}

/// Starts recording the reading, once the consent was heard.
#[tauri::command]
pub fn voice_reading_start(state: State<YourVoice>, recorder: State<Recorder>) -> Result<(), String> {
    {
        let p = state.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let ok = p.as_ref().is_some_and(|p| p.heard.is_some() && p.asked.elapsed() < CONSENT_LASTS);
        if !ok {
            return Err(code("noConsent"));
        }
    }
    finish(&recorder);
    start_mic(&recorder)
}

/// Throws away a consent or reading in progress, and stops whatever runs.
#[tauri::command]
pub fn voice_maker_cancel(state: State<YourVoice>, recorder: State<Recorder>) {
    state.running.store(false, Ordering::SeqCst);
    finish(&recorder);
    if let Some(p) = state.pending.lock().unwrap_or_else(PoisonError::into_inner).take() {
        forget(p);
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "download", "listen", "make", "speak" or "change".
    stage: &'static str,
    progress: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    error: Option<String>,
    cancelled: bool,
    /// The new voice's id, when one was made.
    profile: Option<String>,
}

fn done_from(r: Result<Option<String>, String>, running: &AtomicBool) -> Done {
    match r {
        Ok(profile) => Done { error: None, cancelled: false, profile },
        Err(e) if e == CloneError::Cancelled.to_string() || !running.load(Ordering::SeqCst) => Done { error: None, cancelled: true, profile: None },
        Err(e) => Done { error: Some(e), cancelled: false, profile: None },
    }
}

/// Shortest reading that makes a voice (seconds); a second in tests.
fn min_reading() -> f32 {
    if fake() {
        1.0
    } else {
        30.0
    }
}

/// Share of the reading script that must be heard, so the voice is made
/// from the person reading it now.
pub const SCRIPT_SHARE: f32 = 0.4;

/// How much of `script` was heard in `words`, 0..1.
pub fn script_heard(script: &str, words: &[Word]) -> f32 {
    use qassa_speech::align::{align, script_words, Pair, CLOSE};
    let (_, sw) = script_words(script);
    if sw.is_empty() {
        return 0.0;
    }
    let said = align(&sw, words).iter().filter(|p| matches!(p, Pair::Said { close, .. } if *close >= CLOSE)).count();
    said as f32 / sw.len() as f32
}

/// Stops the reading and makes the voice in the background. Progress comes
/// as "voice-progress", the end as "voice-made".
#[tauri::command]
pub fn voice_make(app: AppHandle, state: State<YourVoice>, recorder: State<Recorder>, script: String) -> Result<(), String> {
    let (samples, rate, error) = finish(&recorder).ok_or_else(|| code("notRecording"))?;
    if let Some(e) = error {
        return Err(e);
    }
    if rate == 0 || (samples.len() as f32 / rate as f32) < min_reading() {
        return Err(code("readingShort"));
    }
    // Kept until the voice is saved: if making it fails, the person can read again.
    let pending = state.pending.lock().unwrap_or_else(PoisonError::into_inner).clone().ok_or_else(|| code("noConsent"))?;
    if pending.heard.is_none() || pending.asked.elapsed() >= CONSENT_LASTS {
        return Err(code("noConsent"));
    }
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(code("busy"));
    }
    let flag = state.running.clone();
    std::thread::spawn(move || {
        let made = make(&app, &flag, &pending, &samples, rate, &script);
        if made.is_ok() {
            // The consent recording now lives with the voice.
            let yours = app.state::<YourVoice>();
            let mut p = yours.pending.lock().unwrap_or_else(PoisonError::into_inner);
            if p.as_ref().is_some_and(|p| p.code == pending.code) {
                p.take();
            }
        }
        let r = made.map(Some);
        let done = done_from(r, &flag);
        flag.store(false, Ordering::SeqCst);
        let _ = app.emit("voice-made", done);
    });
    Ok(())
}

fn make(app: &AppHandle, running: &AtomicBool, pending: &Pending, samples: &[f32], rate: u32, script: &str) -> Result<String, String> {
    let emit = |stage, progress: f32| {
        let _ = app.emit("voice-progress", Progress { stage, progress });
    };
    let go = || running.load(Ordering::SeqCst);
    let pcm = to_16k(samples, rate);
    emit("listen", 0.0);
    let words = listen(app, &pcm, &pending.lang, running)?;
    if !go() {
        return Err(CloneError::Cancelled.to_string());
    }
    if !crate::captions::fake() && script_heard(script, &words) < SCRIPT_SHARE {
        return Err(code("notTheScript"));
    }
    let total = pcm.len() as f64 / qassa_speech::SAMPLE_RATE as f64;
    let (from, to, ref_text) = audio::pick_reference(&words, 6.0, 12.0).unwrap_or_else(|| {
        // Too few words heard to choose (only with the stand-in listener).
        let end = total.min(10.0);
        (Time::ZERO, Time::from_seconds(end), script.split_whitespace().take(25).collect::<Vec<_>>().join(" "))
    });
    let sr = qassa_speech::SAMPLE_RATE as f64;
    let a = ((from.as_seconds() * sr) as usize).min(pcm.len());
    let b = ((to.as_seconds() * sr) as usize).clamp(a, pcm.len());
    let reference = Reference { pcm16k: pcm[a..b].to_vec(), text: ref_text.clone() };

    let (mut cloner, mut converter) = makers(app, running, &emit)?;
    emit("make", 0.0);
    // The voice's tone from up to a minute of the reading (for changing
    // readings into it), and the consent's: the same person must have said
    // both, or someone else's voice could be copied after one consent.
    let tone = converter.tone(&samples[..samples.len().min(rate as usize * 60)], rate).map_err(|e| e.to_string())?;
    let consent_file = pending.audio.clone().ok_or_else(|| code("noConsent"))?;
    let (consent_pcm, consent_rate) = audio::read_wav(&consent_file).map_err(|e| e.to_string())?;
    let consent_tone = converter.tone(&consent_pcm, consent_rate).map_err(|e| e.to_string())?;
    if !same_voice(&consent_tone, &tone) {
        return Err(code("notSameVoice"));
    }
    if !go() {
        return Err(CloneError::Cancelled.to_string());
    }
    let codes = cloner
        .build(&reference, &mut |p| {
            emit("make", p * 0.9);
            go()
        })
        .map_err(|e| e.to_string())?;
    emit("make", 1.0);

    let st = store(app)?;
    std::fs::create_dir_all(&st.dir).map_err(|e| e.to_string())?;
    let id = st.new_id(stamp());
    let staged = root(app)?;
    let reading = staged.join(format!("reading-{id}.wav"));
    let reference_file = staged.join(format!("reference-{id}.wav"));
    let tidy = || {
        let _ = std::fs::remove_file(&reading);
        let _ = std::fs::remove_file(&reference_file);
    };
    audio::write_wav(&reading, samples, rate).map_err(|e| e.to_string()).inspect_err(|_| tidy())?;
    audio::write_wav(&reference_file, &reference.pcm16k, qassa_speech::SAMPLE_RATE).map_err(|e| e.to_string()).inspect_err(|_| tidy())?;
    let own = pending.owner.is_none();
    let profile = Profile {
        id: id.clone(),
        name: pending.speaker.clone(),
        own,
        language: pending.lang.clone(),
        created: now_secs(),
        consent: Consent {
            speaker: pending.speaker.clone(),
            owner: pending.owner.clone(),
            code: pending.code.clone(),
            sentence: pending.sentence.clone(),
            heard: pending.heard.clone().unwrap_or_default(),
            at: now_secs(),
            language: pending.lang.clone(),
        },
        ref_text,
        ref_seconds: reference.pcm16k.len() as f32 / qassa_speech::SAMPLE_RATE as f32,
        engine: cloner.engine().to_owned(),
        codes,
        tone,
    };
    let saved = st.save(&profile, &[(CONSENT_AUDIO, &consent_file), (READING_AUDIO, &reading), (REFERENCE_AUDIO, &reference_file)]);
    tidy();
    saved.map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&consent_file);
    Ok(id)
}

/// The voice maker and changer: the stand-ins in tests, else the real
/// models (downloaded first if needed, with progress).
fn makers(app: &AppHandle, running: &AtomicBool, emit: &dyn Fn(&'static str, f32)) -> Result<(Box<dyn Cloner>, Box<dyn Converter>), String> {
    if fake() {
        return Ok((Box::new(FakeCloner), Box::new(FakeConverter)));
    }
    let dir = model_dir(app).ok_or("no folder for the voice models")?;
    // The helper program first: no point downloading models it can't run.
    let think = ThinkGen::new(&dir)?;
    let files = [&audar::FILES[..], &openvoice::FILES[..]].concat();
    download(&files, &dir, running, emit)?;
    Ok((Box::new(audar::Audar::new(&dir, think)), Box::new(openvoice::OpenVoice::new(&dir))))
}

fn download(files: &[models::ModelFile], dir: &Path, running: &AtomicBool, emit: &dyn Fn(&'static str, f32)) -> Result<(), String> {
    if models::missing_bytes(files, dir) == 0 {
        return Ok(());
    }
    let mut last = 0u64;
    models::prepare(files, dir, &mut |done, total| {
        if done.saturating_sub(last) > total / 200 || done >= total {
            last = done;
            emit("download", done as f32 / total.max(1) as f32);
        }
        running.load(Ordering::SeqCst)
    })
    .map_err(|e| e.to_string())
}

/// Audar's language model through the `qassa-think` helper program.
struct ThinkGen {
    thinker: qassa_director::Thinker,
}

impl ThinkGen {
    /// Fails (before any download) where the helper program is missing.
    fn new(dir: &Path) -> Result<ThinkGen, String> {
        here()?;
        let helper = crate::shorts::helper().ok_or("the AI helper program is missing")?;
        Ok(ThinkGen { thinker: qassa_director::Thinker::new(helper, audar::LM.path_in(dir)).with_gpu(crate::shorts::gpu_helper()) })
    }
}

impl audar::Generator for ThinkGen {
    fn generate(&mut self, prompt: &str, max_tokens: u32, progress: &mut dyn FnMut(f32) -> bool) -> qassa_clone::CloneResult<String> {
        let extra = serde_json::json!({
            "special": true,
            "stop": audar::STOP,
            "seed": stamp() as u32,
            "sampling": { "temperature": 0.7, "topK": 40, "topP": 0.9, "repeatPenalty": 1.1 },
        });
        self.thinker.run_raw(prompt, max_tokens, &extra, progress).map_err(|e| match e {
            qassa_director::ThinkError::Cancelled => CloneError::Cancelled,
            e => CloneError::Model(e.to_string()),
        })
    }
}

/// Reads `text` (word notes already applied) in a copied voice into `out`
/// (a WAV). Gives the AI mark for the file.
pub fn speak_with_profile(app: &AppHandle, running: &AtomicBool, id: &str, text: &str, out: &Path, emit: &dyn Fn(&'static str, f32)) -> Result<AiMade, String> {
    let profile = store(app)?.load(id).map_err(|_| code("noProfile"))?;
    let mut cloner: Box<dyn Cloner> = if fake() {
        Box::new(FakeCloner)
    } else {
        let dir = model_dir(app).ok_or("no folder for the voice models")?;
        let think = ThinkGen::new(&dir)?;
        download(&audar::FILES, &dir, running, emit)?;
        Box::new(audar::Audar::new(&dir, think))
    };
    emit("speak", 0.0);
    let (pcm, rate) = cloner
        .speak(&profile, text, &mut |p| {
            emit("speak", p);
            running.load(Ordering::SeqCst)
        })
        .map_err(|e| e.to_string())?;
    audio::write_wav(out, &pcm, rate).map_err(|e| e.to_string())?;
    Ok(AiMade { kind: AiKind::ClonedVoice, voice: profile.name })
}

/// Mono sound of `path` from `from` to `to` (its own time) at `rate`.
pub(crate) fn decode_range(path: &str, setup: AudioSetup, from: Time, to: Time, rate: u32) -> Result<Vec<f32>, String> {
    let mut dec = qassa_media::AudioDecoder::open_with(path, rate, setup).map_err(|e| e.to_string())?;
    let start = (from.as_seconds() * rate as f64).round() as i64;
    let frames = ((to - from).as_seconds() * rate as f64).round().max(0.0) as usize;
    let mut buf = vec![0.0f32; frames * 2];
    if frames > 0 {
        dec.read(start.max(0), &mut buf).map_err(|e| e.to_string())?;
    }
    Ok(buf.chunks(2).map(|p| (p[0] + p[1]) * 0.5).collect())
}

// ---- Changing a reading into another consented voice ----

/// Changes the voice of a clip's sound into a consented voice: the new
/// sound goes on a voice-over track under the clip and the clip's own
/// sound is turned off, one undo step, marked as AI. Runs in the
/// background: "voice-progress" then "voice-changed".
#[tauri::command]
pub fn voice_change_clip(app: AppHandle, state: State<YourVoice>, clip: Id, profile: String) -> Result<(), String> {
    here()?;
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(code("busy"));
    }
    let flag = state.running.clone();
    std::thread::spawn(move || {
        let r = change(&app, &flag, &clip, &profile).map(|_| None);
        let done = done_from(r, &flag);
        flag.store(false, Ordering::SeqCst);
        let _ = app.emit("voice-changed", done);
    });
    Ok(())
}

fn change(app: &AppHandle, running: &AtomicBool, clip_id: &Id, profile_id: &str) -> Result<(), String> {
    let emit = |stage, progress: f32| {
        let _ = app.emit("voice-progress", Progress { stage, progress });
    };
    let target = store(app)?.load(profile_id).map_err(|_| code("noProfile"))?;
    if target.tone.is_empty() {
        return Err(code("noTone"));
    }
    let (clip, path, setup) = {
        let engine = app.state::<Mutex<Engine>>();
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        let tl = engine.timeline();
        let clip = tl.tracks.iter().flat_map(|t| t.clips.iter()).find(|c| &c.id == clip_id).cloned().ok_or_else(|| code("noClip"))?;
        let asset = tl.assets.get(&clip.asset).filter(|a| a.has_audio).ok_or_else(|| code("noSound"))?;
        if clip.speed != 1.0 {
            return Err(code("speed"));
        }
        (clip.clone(), asset.path.clone(), asset.audio)
    };
    let mut converter: Box<dyn Converter> = if fake() {
        Box::new(FakeConverter)
    } else {
        let dir = model_dir(app).ok_or("no folder for the voice models")?;
        download(&openvoice::FILES, &dir, running, &emit)?;
        Box::new(openvoice::OpenVoice::new(&dir))
    };
    let rate = openvoice::RATE;
    let pcm = decode_range(&path, setup, clip.source_in, clip.source_out(), rate)?;
    let from = converter.tone(&pcm, rate).map_err(|e| e.to_string())?;
    emit("change", 0.0);
    let (out, out_rate) = converter
        .convert(&pcm, rate, &from, &target.tone, &mut |p| {
            emit("change", p);
            running.load(Ordering::SeqCst)
        })
        .map_err(|e| e.to_string())?;
    if !running.load(Ordering::SeqCst) {
        return Err(CloneError::Cancelled.to_string());
    }
    let file = made_dir(app, "voice-overs")?.join(format!("converted-{}.wav", stamp()));
    let placed = (|| {
        audio::write_wav(&file, &out, out_rate).map_err(|e| e.to_string())?;
        let mut asset = qassa_media::asset_from_file("x", &file).map_err(|e| e.to_string())?;
        let engine = app.state::<Mutex<Engine>>();
        let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        // Moved, cut or changed meanwhile: the new sound would no longer fit it.
        match engine.timeline().clip(clip_id) {
            None => return Err(code("noClip")),
            Some(now) if *now != clip => return Err(code("changed")),
            Some(_) => {}
        }
        asset.id = engine.new_id("asset");
        let mark = AiMade { kind: AiKind::ConvertedVoice, voice: target.name.clone() };
        let ops = change_ops(&mut engine, &clip, asset, mark);
        engine.apply_ops(CHANGE_LABEL, ops).map_err(|e| e.to_string())
    })();
    if placed.is_err() {
        let _ = std::fs::remove_file(&file);
    }
    placed
}

/// The ops that put a changed voice under `clip`: the new file on a free
/// voice-over track at the clip's place (no longer than the clip), with the
/// clip's own sound settings (volume, clean voice, voice preset), the clip's
/// own sound off, and the AI mark.
pub fn change_ops(engine: &mut Engine, clip: &Clip, asset: qassa_timeline::Asset, mark: AiMade) -> Vec<Op> {
    let length = asset.duration.min(clip.duration);
    let (track, add) = free_audio_track(engine, "Voice-over", clip.start, clip.start + length, 0);
    let mut ops = vec![Op::AddAsset { asset: asset.clone() }];
    ops.extend(add);
    let new = Clip::new(engine.new_id("clip"), asset.id.clone(), clip.start, Time::ZERO, length).with_sound_of(clip);
    ops.push(Op::InsertClip { track, clip: new });
    ops.push(Op::SetClipVolume { clip: clip.id.clone(), volume: 0.0 });
    ops.push(Op::SetAiMade { asset: asset.id, mark: Some(mark) });
    ops
}

// ---- Fixing one word ----

/// Margin of the original sound kept on each side of a fixed word, so it
/// crossfades in and out (seconds).
const FIX_MARGIN: f64 = 0.06;
const FIX_FADE: f64 = 0.015;
const FIX_RATE: u32 = 48_000;

/// Where a word to fix is: the clip showing it and the stretch of its
/// file (source time) the new word may take.
#[derive(Clone, Debug, PartialEq)]
pub struct FixPlace {
    pub clip: Clip,
    pub path: String,
    pub setup: AudioSetup,
    /// The word(s) said wrong, in the file's own time.
    pub from: Time,
    pub to: Time,
    /// The latest the new word may end (just before the next word).
    pub limit: Time,
}

/// Finds the clip that shows words `index..index+count` of `asset`.
pub fn fix_place(engine: &Engine, asset: &Id, index: usize, count: usize) -> Result<FixPlace, String> {
    let tl = engine.timeline();
    let a = tl.assets.get(asset).ok_or_else(|| code("noWord"))?;
    let words = &tl.transcripts.get(asset).ok_or_else(|| code("noWord"))?.words;
    let last = index + count.max(1) - 1;
    if last >= words.len() {
        return Err(code("noWord"));
    }
    let (from, to) = (words[index].start, words[last].end.max(words[index].start + Time::from_seconds(0.05)));
    let next = words.get(last + 1).map_or(a.duration, |w| w.start);
    let clip = tl
        .tracks
        .iter()
        .filter(|t| !t.muted)
        .flat_map(|t| t.clips.iter())
        .find(|c| c.asset == *asset && c.source_in <= from && to <= c.source_out())
        .ok_or_else(|| code("notOnTimeline"))?;
    if clip.speed != 1.0 {
        return Err(code("speed"));
    }
    let limit = (next - Time::from_seconds(0.02)).max(to).min(clip.source_out());
    Ok(FixPlace { clip: clip.clone(), path: a.path.clone(), setup: a.audio, from, to, limit })
}

/// The stretch of the file the patch covers: the word's place (grown into
/// the pause after it when the new word is longer, up to `limit`), with
/// the margin on each side, as far as the clip allows.
pub fn fix_span(place: &FixPlace, word_len: Time) -> (Time, Time, Time) {
    let end = (place.from + word_len).max(place.to).min(place.limit);
    let room = Time::from_seconds(FIX_MARGIN);
    let margin = room.min(place.from - place.clip.source_in).min(place.clip.source_out() - end).max(Time::ZERO);
    (place.from - margin, end + margin, margin)
}

/// The ops for a fixed word (words `index..index+count` of the clip's file):
/// the clip split around the patched stretch,
/// that stretch's own sound off, the patch on a "Word fixes" track over it,
/// the caption word changed to `text` (when given), and the AI mark when
/// the word was made by a copied voice. The patch keeps the clip's sound
/// settings (volume, clean voice, voice preset), so it sounds like the rest.
pub fn fix_ops(
    engine: &mut Engine,
    place: &FixPlace,
    span: (Time, Time),
    patch: qassa_timeline::Asset,
    (index, count): (usize, usize),
    text: &str,
    mark: Option<AiMade>,
) -> Vec<Op> {
    let clip = &place.clip;
    let (pa, pb) = span;
    let at = |src: Time| clip.start + (src - clip.source_in);
    let track = engine.timeline().tracks.iter().find(|t| t.clips.iter().any(|c| c.id == clip.id)).map(|t| t.id.clone()).unwrap_or_else(|| Id::new("?"));
    let mut pieces: Vec<Clip> = Vec::new();
    for (a, b, quiet) in [(clip.source_in, pa, false), (pa, pb, true), (pb, clip.source_out(), false)] {
        if b <= a {
            continue;
        }
        let mut c = clip.clone();
        if !pieces.is_empty() {
            c.id = engine.new_id("clip");
            c.transition = None;
        }
        c.start = at(a);
        c.source_in = a;
        c.duration = b - a;
        if quiet {
            c.volume = 0.0;
        }
        pieces.push(c);
    }
    let length = patch.duration.min(pb - pa);
    let (fix_track, add) = free_audio_track(engine, "Word fixes", at(pa), at(pa) + length, 0);
    let mut ops = vec![Op::AddAsset { asset: patch.clone() }, Op::RemoveClip { clip: clip.id.clone() }];
    ops.extend(pieces.into_iter().map(|c| Op::InsertClip { track: track.clone(), clip: c }));
    ops.extend(add);
    ops.push(Op::InsertClip { track: fix_track, clip: Clip::new(engine.new_id("clip"), patch.id.clone(), at(pa), Time::ZERO, length).with_sound_of(clip) });
    if let Some(t) = engine.timeline().transcripts.get(&clip.asset) {
        let text = text.trim();
        if !text.is_empty() && index < t.words.len() {
            let mut words = t.words.clone();
            let last = (index + count.max(1)).min(words.len());
            // The word now lasts as long as its new place (not into the next word).
            let next = words.get(last).map_or(pb, |w| w.start);
            let end = words[last - 1].end.max(pb.min(next));
            words[index].text = text.to_owned();
            words[index].end = end.max(words[index].start);
            words.drain(index + 1..last);
            ops.push(Op::SetTranscript { asset: clip.asset.clone(), transcript: Some(Transcript { language: t.language.clone(), words }) });
        }
    }
    if let Some(m) = mark {
        ops.push(Op::SetAiMade { asset: patch.id, mark: Some(m) });
    }
    ops
}

/// Puts `word` (mono sound at `rate`) in the place of words
/// `index..index+count` of `asset`, one undo step.
fn fix_word(app: &AppHandle, asset: &Id, (index, count): (usize, usize), text: &str, (word, rate): (&[f32], u32), mark: Option<AiMade>) -> Result<(), String> {
    let place = {
        let engine = app.state::<Mutex<Engine>>();
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        fix_place(&engine, asset, index, count)?
    };
    let word = audio::trim_silence(&audio::resample(word, rate, FIX_RATE), FIX_RATE);
    if word.is_empty() {
        return Err(code("silent"));
    }
    let word_len = Time::from_seconds(word.len() as f64 / FIX_RATE as f64);
    let (pa, pb, margin) = fix_span(&place, word_len);
    // Reading the file is slow: done with the project unlocked.
    let original = decode_range(&place.path, place.setup, pa, pb, FIX_RATE)?;
    let m = ((margin.as_seconds() * FIX_RATE as f64).round() as usize).min(original.len() / 2);
    let slot = original.len().saturating_sub(2 * m);
    if slot == 0 {
        return Err(code("noWord"));
    }
    let level = audio::speech_rms(&original[m..m + slot], FIX_RATE);
    let fitted = audio::fit_length(&audio::match_loudness(&word, FIX_RATE, level), slot, FIX_RATE);
    let patched = audio::patch(&original, &fitted, m, (FIX_FADE * FIX_RATE as f64) as usize);
    let name = if mark.is_some() { "fix-ai" } else { "fix" };
    let file = made_dir(app, "voice-overs")?.join(format!("{name}-{}.wav", stamp()));
    let placed = (|| {
        audio::write_wav(&file, &patched, FIX_RATE).map_err(|e| e.to_string())?;
        let mut patch = qassa_media::asset_from_file("x", &file).map_err(|e| e.to_string())?;
        let engine = app.state::<Mutex<Engine>>();
        let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        // Changed meanwhile? Then the place found earlier no longer holds.
        if fix_place(&engine, asset, index, count).ok().as_ref() != Some(&place) {
            return Err(code("changed"));
        }
        patch.id = engine.new_id("asset");
        let ops = fix_ops(&mut engine, &place, (pa, pb), patch, (index, count), text, mark);
        engine.apply_ops(FIX_LABEL, ops).map_err(|e| e.to_string())
    })();
    if placed.is_err() {
        let _ = std::fs::remove_file(&file);
    }
    placed
}

/// "Say it again": stops the microphone (started with `voice_start`) and
/// puts what was said in the word's place.
#[tauri::command(async)]
pub fn fix_word_record(
    app: AppHandle,
    engine: Shared<'_>,
    recorder: State<'_, Recorder>,
    asset: Id,
    index: usize,
    count: usize,
    text: String,
) -> Result<Snapshot, String> {
    let (samples, rate, error) = finish(&recorder).ok_or_else(|| code("notRecording"))?;
    if let Some(e) = error {
        return Err(e);
    }
    if rate == 0 || samples.len() < rate as usize / 5 {
        return Err(code("tooShort"));
    }
    fix_word(&app, &asset, (index, count), &text, (&samples, rate), None)?;
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(snapshot(&engine))
}

/// "Use my voice": reads `text` in a copied voice (notes applied) and puts
/// it in the word's place, in the background; ends with "voice-fixed".
#[tauri::command]
pub fn fix_word_voice(app: AppHandle, state: State<YourVoice>, asset: Id, index: usize, count: usize, text: String, profile: String) -> Result<(), String> {
    here()?;
    if text.trim().is_empty() {
        return Err(code("noText"));
    }
    if state.running.swap(true, Ordering::SeqCst) {
        return Err(code("busy"));
    }
    let flag = state.running.clone();
    std::thread::spawn(move || {
        let r = (|| {
            let file = root(&app)?.join(format!("word-{}.wav", stamp()));
            let emit = |stage, progress: f32| {
                let _ = app.emit("voice-progress", Progress { stage, progress });
            };
            let said = notes::apply(&text, &word_notes(&app));
            let spoken =
                speak_with_profile(&app, &flag, &profile, &said, &file, &emit).and_then(|mark| Ok((mark, audio::read_wav(&file).map_err(|e| e.to_string())?)));
            // Only needed until it is read back, whatever happened.
            let _ = std::fs::remove_file(&file);
            let (mark, (pcm, rate)) = spoken?;
            fix_word(&app, &asset, (index, count), &text, (&pcm, rate), Some(mark)).map(|_| None)
        })();
        let done = done_from(r, &flag);
        flag.store(false, Ordering::SeqCst);
        let _ = app.emit("voice-fixed", done);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::{Asset, AssetKind, Track, TrackKind};

    fn s(x: f64) -> Time {
        Time::from_seconds(x)
    }

    fn video(id: &str, seconds: f64) -> Asset {
        Asset {
            id: Id::new(id),
            kind: AssetKind::Video,
            path: format!("/t/{id}.mp4"),
            duration: s(seconds),
            width: 640,
            height: 360,
            has_audio: true,
            audio: Default::default(),
        }
    }

    fn wav(id: &str, seconds: f64) -> Asset {
        Asset {
            id: Id::new(id),
            kind: AssetKind::Audio,
            path: format!("/t/{id}.wav"),
            duration: s(seconds),
            width: 0,
            height: 0,
            has_audio: true,
            audio: Default::default(),
        }
    }

    /// A 6 s talk from 2 s on the timeline, words "one".."six" a second apart.
    fn engine() -> Engine {
        let mut e = Engine::default();
        let mut track = Track::new("v1", TrackKind::Video);
        track.clips.push(Clip::new("c1", "talk", s(2.0), Time::ZERO, s(6.0)));
        let words =
            ["one", "two", "three", "four", "five", "six"].iter().enumerate().map(|(i, w)| Word::new(*w, s(i as f64 + 0.1), s(i as f64 + 0.6))).collect();
        e.apply_ops(
            "setup",
            vec![
                Op::AddAsset { asset: video("talk", 6.0) },
                Op::AddTrack { index: 0, track },
                Op::SetTranscript { asset: Id::new("talk"), transcript: Some(Transcript { language: "en".into(), words }) },
            ],
        )
        .unwrap();
        e
    }

    #[test]
    fn profile_voice_ids_are_told_apart_from_piper_ids() {
        assert_eq!(profile_id("profile:v1a"), Some("v1a"));
        assert_eq!(profile_id("ar-kareem"), None);
    }

    #[test]
    fn the_place_of_a_word_and_the_room_after_it() {
        let e = engine();
        let place = fix_place(&e, &Id::new("talk"), 2, 1).unwrap();
        assert_eq!((place.from, place.to), (s(2.1), s(2.6)));
        assert_eq!(place.limit, s(3.08), "up to just before the next word");
        // A short new word keeps the old place; a long one grows into the pause.
        let (a, b, m) = fix_span(&place, s(0.3));
        assert_eq!((a, b, m), (s(2.04), s(2.66), s(0.06)));
        let (_, b, _) = fix_span(&place, s(2.0));
        assert_eq!(b, place.limit + s(0.06));
        assert!(fix_place(&e, &Id::new("talk"), 9, 1).is_err());
        assert!(fix_place(&e, &Id::new("nope"), 0, 1).is_err());
    }

    #[test]
    fn a_fixed_word_is_one_undo_step_with_the_sound_under_it_turned_off() {
        let mut e = engine();
        let place = fix_place(&e, &Id::new("talk"), 2, 1).unwrap();
        let (a, b, _) = fix_span(&place, s(0.3));
        let ops = fix_ops(&mut e, &place, (a, b), wav("asset9", 0.62), (2, 1), "three!", None);
        e.apply_ops(FIX_LABEL, ops).unwrap();
        let tl = e.timeline();
        let main: Vec<(f64, f64, f32)> = tl.tracks[0].clips.iter().map(|c| (c.start.as_seconds(), c.duration.as_seconds(), c.volume)).collect();
        let r = |x: f64| (x * 100.0).round() / 100.0;
        let main: Vec<(f64, f64, f32)> = main.into_iter().map(|(a, b, v)| (r(a), r(b), v)).collect();
        assert_eq!(main, vec![(2.0, 2.04, 1.0), (4.04, 0.62, 0.0), (4.66, 3.34, 1.0)]);
        assert_eq!(tl.tracks[0].clips[0].id, Id::new("c1"), "the first piece keeps the clip's id");
        let fixes = tl.tracks.iter().find(|t| t.name == "Word fixes").unwrap();
        assert_eq!(fixes.clips.len(), 1);
        assert_eq!(r(fixes.clips[0].start.as_seconds()), 4.04);
        assert_eq!(tl.transcripts[&Id::new("talk")].words[2].text, "three!");
        assert!(tl.ai_made.is_empty(), "said again by the person: not AI");
        assert_eq!(e.editor().undo_label(), Some(FIX_LABEL));
        assert!(e.undo());
        assert_eq!(e.timeline().tracks.len(), 1);
        assert_eq!(e.timeline().tracks[0].clips.len(), 1);
        assert_eq!(e.timeline().transcripts[&Id::new("talk")].words[2].text, "three");
    }

    #[test]
    fn a_word_made_by_a_copied_voice_is_marked_and_two_words_become_one() {
        let mut e = engine();
        let place = fix_place(&e, &Id::new("talk"), 1, 2).unwrap();
        let (a, b, _) = fix_span(&place, s(1.0));
        let mark = AiMade { kind: AiKind::ClonedVoice, voice: "Me".into() };
        let ops = fix_ops(&mut e, &place, (a, b), wav("asset9", 1.0), (1, 2), "twothree", Some(mark.clone()));
        e.apply_ops(FIX_LABEL, ops).unwrap();
        let words: Vec<&str> = e.timeline().transcripts[&Id::new("talk")].words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(words, vec!["one", "twothree", "four", "five", "six"]);
        assert_eq!(e.timeline().ai_made.get(&Id::new("asset9")), Some(&mark));
    }

    /// The talk's clip turned down to 0.8 with its voice cleaned up.
    fn set_sound(e: &mut Engine) {
        e.apply_ops("sound", vec![Op::SetClipVolume { clip: Id::new("c1"), volume: 0.8 }]).unwrap();
        let mut tl = e.timeline().clone();
        tl.tracks[0].clips[0].clean_voice = true;
        *e = Engine::new(tl);
    }

    #[test]
    fn a_fixed_word_and_a_changed_voice_keep_the_clips_sound_settings() {
        let mut e = engine();
        set_sound(&mut e);
        let place = fix_place(&e, &Id::new("talk"), 2, 1).unwrap();
        let (a, b, _) = fix_span(&place, s(0.3));
        let ops = fix_ops(&mut e, &place, (a, b), wav("asset9", 0.62), (2, 1), "three", None);
        e.apply_ops(FIX_LABEL, ops).unwrap();
        let fixes = e.timeline().tracks.iter().find(|t| t.name == "Word fixes").unwrap();
        assert_eq!((fixes.clips[0].volume, fixes.clips[0].clean_voice), (0.8, true));

        let mut e = engine();
        set_sound(&mut e);
        let clip = e.timeline().tracks[0].clips[0].clone();
        let ops = change_ops(&mut e, &clip, wav("asset7", 6.0), AiMade { kind: AiKind::ConvertedVoice, voice: "Mona".into() });
        e.apply_ops(CHANGE_LABEL, ops).unwrap();
        let vo = e.timeline().tracks.iter().find(|t| t.name == "Voice-over").unwrap();
        assert_eq!((vo.clips[0].volume, vo.clips[0].clean_voice), (0.8, true));
    }

    #[test]
    fn a_changed_voice_goes_under_the_clip_and_the_clip_goes_quiet() {
        let mut e = engine();
        let clip = e.timeline().tracks[0].clips[0].clone();
        let mark = AiMade { kind: AiKind::ConvertedVoice, voice: "Mona".into() };
        let ops = change_ops(&mut e, &clip, wav("asset7", 6.2), mark);
        e.apply_ops(CHANGE_LABEL, ops).unwrap();
        let tl = e.timeline();
        assert_eq!(tl.tracks[0].clips[0].volume, 0.0);
        let vo = tl.tracks.iter().find(|t| t.name == "Voice-over").unwrap();
        assert_eq!((vo.clips[0].start, vo.clips[0].duration), (s(2.0), s(6.0)), "no longer than the clip");
        assert_eq!(tl.ai_made[&Id::new("asset7")].kind, AiKind::ConvertedVoice);
        assert!(e.undo());
        assert_eq!(e.timeline().tracks[0].clips[0].volume, 1.0);
    }

    #[test]
    fn the_reading_must_be_the_script() {
        let w = |t: &str, i: usize| Word::new(t, s(i as f64), s(i as f64 + 0.5));
        let heard: Vec<Word> = ["the", "quick", "brown", "fox", "jumps"].iter().enumerate().map(|(i, t)| w(t, i)).collect();
        assert!(script_heard("The quick brown fox jumps.", &heard) > 0.9);
        assert!(script_heard("Completely different words are here now.", &heard) < SCRIPT_SHARE);
        assert_eq!(script_heard("", &heard), 0.0);
    }
}
