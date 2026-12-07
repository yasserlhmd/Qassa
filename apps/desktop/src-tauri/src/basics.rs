//! Everyday tools that make files of their own: freeze frames (a PNG of the
//! held picture) and voice-overs (a WAV recorded from the microphone).

use crate::{snapshot, Shared, Snapshot};
use qassa_timeline::Time;
use std::path::PathBuf;
use std::sync::PoisonError;
use tauri::{AppHandle, Manager};

/// Where made files live: `QASSA_PROJECTS_DIR/.<name>` in tests, else the app's data folder.
pub fn made_dir(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    let dir = match std::env::var_os("QASSA_PROJECTS_DIR") {
        Some(d) => PathBuf::from(d).join(format!(".{name}")),
        None => app.path().app_data_dir().map_err(|e| e.to_string())?.join(name),
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    Ok(dir)
}

pub(crate) fn stamp() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Holds the picture at `at` for `seconds` (2 by default).
#[tauri::command(async)]
pub fn freeze_frame(app: AppHandle, engine: Shared, at: i64, seconds: Option<f64>) -> Result<Snapshot, String> {
    let path = made_dir(&app, "stills")?.join(format!("freeze-{}.png", stamp()));
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let length = Time::from_seconds(seconds.unwrap_or(2.0).clamp(0.5, 10.0));
    engine.freeze_frame(Time(at), length, &path).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

/// Puts a copy of `clip` that plays backwards in its place.
#[tauri::command(async)]
pub fn reverse_clip(app: AppHandle, engine: Shared, clip: String) -> Result<Snapshot, String> {
    let path = made_dir(&app, "backwards")?.join(format!("backwards-{}.mp4", stamp()));
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.reverse_clip(&qassa_timeline::Id(clip), &path, &mut |_| true).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

/// Checks a .cube colour grade and copies it in with Qassa's files (so the
/// project keeps working if the original moves); the copy's path.
#[tauri::command(async)]
pub fn import_lut(app: AppHandle, path: String) -> Result<String, String> {
    let text = std::fs::read(&path).map_err(|e| format!("could not open the .cube file: {e}"))?;
    qassa_engine::lut::Lut3d::parse(&String::from_utf8_lossy(&text))?;
    let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "grade.cube".into());
    let to = made_dir(&app, "luts")?.join(format!("{}-{name}", stamp()));
    std::fs::write(&to, &text).map_err(|e| e.to_string())?;
    Ok(to.to_string_lossy().into_owned())
}

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// The microphone while a voice-over is being recorded.
#[derive(Default)]
pub struct Recorder {
    inner: Mutex<Option<Recording>>,
}

struct Recording {
    stop: Arc<AtomicBool>,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: Arc<AtomicU32>,
    /// Loudest sample since the last look, as f32 bits.
    peak: Arc<AtomicU32>,
    thread: Option<std::thread::JoinHandle<()>>,
    error: Arc<Mutex<Option<String>>>,
}

/// `QASSA_FAKE_MIC=1` (tests) records a soft hum instead of a microphone.
fn fake_mic() -> bool {
    crate::testing::on("QASSA_FAKE_MIC")
}

/// The stand-in microphone's pitch: 220 Hz, or `QASSA_FAKE_MIC_HZ` (read
/// when it starts), so a test can be "another person" reading.
fn fake_mic_hz() -> f32 {
    crate::testing::var("QASSA_FAKE_MIC_HZ").and_then(|v| v.parse().ok()).filter(|hz: &f32| (50.0..2000.0).contains(hz)).unwrap_or(220.0)
}

fn listen(stop: Arc<AtomicBool>, samples: Arc<Mutex<Vec<f32>>>, rate: Arc<AtomicU32>, peak: Arc<AtomicU32>) -> Result<(), String> {
    let push = {
        let (samples, peak) = (samples.clone(), peak.clone());
        move |mono: &[f32]| {
            let loud = mono.iter().fold(0f32, |m, s| m.max(s.abs()));
            let old = f32::from_bits(peak.load(Ordering::Relaxed));
            peak.store(old.max(loud).to_bits(), Ordering::Relaxed);
            samples.lock().unwrap_or_else(PoisonError::into_inner).extend_from_slice(mono);
        }
    };
    if fake_mic() {
        rate.store(48_000, Ordering::Relaxed);
        let hz = fake_mic_hz();
        let mut n = 0u64;
        while !stop.load(Ordering::Acquire) {
            let block: Vec<f32> = (0..4800).map(|i| ((n + i) as f32 * hz * std::f32::consts::TAU / 48_000.0).sin() * 0.3).collect();
            n += 4800;
            push(&block);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        return Ok(());
    }
    let device = cpal::default_host().default_input_device().ok_or("No microphone was found. Plug one in or check your sound settings.")?;
    let supported = device.default_input_config().map_err(|e| format!("The microphone could not be opened: {e}"))?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    rate.store(config.sample_rate, Ordering::Relaxed);
    let channels = config.channels as usize;
    fn build<T: cpal::SizedSample>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        channels: usize,
        push: impl Fn(&[f32]) + Send + 'static,
    ) -> Result<cpal::Stream, String>
    where
        f32: cpal::FromSample<T>,
    {
        device
            .build_input_stream(
                *config,
                move |data: &[T], _: &cpal::InputCallbackInfo| {
                    let mono: Vec<f32> = data.chunks(channels).map(|f| f.iter().map(|s| f32::from_sample_(*s)).sum::<f32>() / channels as f32).collect();
                    push(&mono);
                },
                |e| eprintln!("microphone: {e}"),
                None,
            )
            .map_err(|e| format!("The microphone could not be opened: {e}"))
    }
    use cpal::FromSample;
    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, channels, push),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, channels, push),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, channels, push),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, channels, push),
        other => return Err(format!("unsupported microphone format {other}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    while !stop.load(Ordering::Acquire) {
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    drop(stream);
    Ok(())
}

/// Async: on Android it may first wait for the person to answer "Allow
/// Qassa to record audio?", which must not hold up the app's main thread.
#[tauri::command(async)]
pub fn voice_start(app: tauri::AppHandle, recorder: tauri::State<Recorder>) -> Result<(), String> {
    if !crate::phone::microphone_allowed(&app) {
        return Err("phone:micRefused".into());
    }
    start_mic(&recorder)
}

/// Starts listening to the microphone (a hum with `QASSA_FAKE_MIC=1`), if
/// it is not already; [`finish`] takes what was heard.
pub(crate) fn start_mic(recorder: &Recorder) -> Result<(), String> {
    let mut inner = recorder.inner.lock().unwrap_or_else(PoisonError::into_inner);
    if inner.is_some() {
        return Ok(());
    }
    let r = Recording {
        stop: Arc::new(AtomicBool::new(false)),
        samples: Arc::new(Mutex::new(Vec::new())),
        rate: Arc::new(AtomicU32::new(0)),
        peak: Arc::new(AtomicU32::new(0)),
        thread: None,
        error: Arc::new(Mutex::new(None)),
    };
    let (stop, samples, rate, peak, error) = (r.stop.clone(), r.samples.clone(), r.rate.clone(), r.peak.clone(), r.error.clone());
    let thread = std::thread::spawn(move || {
        if let Err(e) = listen(stop, samples, rate, peak) {
            *error.lock().unwrap_or_else(PoisonError::into_inner) = Some(e);
        }
    });
    *inner = Some(Recording { thread: Some(thread), ..r });
    Ok(())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Level {
    /// Loudest since the last look, 0 to 1.
    peak: f32,
    seconds: f64,
    error: Option<String>,
}

#[tauri::command]
pub fn voice_level(recorder: tauri::State<Recorder>) -> Level {
    let inner = recorder.inner.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(r) = inner.as_ref() else { return Level { peak: 0.0, seconds: 0.0, error: None } };
    let peak = f32::from_bits(r.peak.swap(0, Ordering::Relaxed));
    let rate = r.rate.load(Ordering::Relaxed).max(1);
    let len = r.samples.lock().unwrap_or_else(PoisonError::into_inner).len();
    let error = r.error.lock().unwrap_or_else(PoisonError::into_inner).clone();
    Level { peak: peak.min(1.0), seconds: len as f64 / rate as f64, error }
}

/// Stops the microphone and gives what it heard: the sound, its rate, and
/// an error if the microphone failed.
pub(crate) fn finish(recorder: &Recorder) -> Option<(Vec<f32>, u32, Option<String>)> {
    let mut r = recorder.inner.lock().unwrap_or_else(PoisonError::into_inner).take()?;
    r.stop.store(true, Ordering::Release);
    if let Some(t) = r.thread.take() {
        let _ = t.join();
    }
    let samples = std::mem::take(&mut *r.samples.lock().unwrap_or_else(PoisonError::into_inner));
    let error = r.error.lock().unwrap_or_else(PoisonError::into_inner).clone();
    Some((samples, r.rate.load(Ordering::Relaxed), error))
}

/// 16-bit mono WAV.
pub(crate) fn mono_wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Stops recording and puts the voice-over on its own track at `at`.
#[tauri::command]
pub fn voice_stop(app: AppHandle, engine: Shared, recorder: tauri::State<Recorder>, at: i64) -> Result<Snapshot, String> {
    let (samples, rate, error) = finish(&recorder).ok_or("Nothing is being recorded.")?;
    if let Some(e) = error {
        return Err(e);
    }
    if rate == 0 || samples.len() < rate as usize / 2 {
        return Err("That was too short to keep. Hold the button a little longer.".into());
    }
    let path = made_dir(&app, "voice-overs")?.join(format!("voice-over-{}.wav", stamp()));
    std::fs::write(&path, mono_wav(&samples, rate)).map_err(|e| format!("could not save the recording: {e}"))?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.add_voice_over(&path, Time(at)).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

#[tauri::command]
pub fn voice_cancel(recorder: tauri::State<Recorder>) {
    finish(&recorder);
}

#[derive(serde::Serialize)]
pub struct BeatCut {
    snap: Snapshot,
    bpm: f64,
    clips: usize,
}

/// Lays the main track's clips end to end with every cut on a beat of the
/// music. One undo step.
#[tauri::command(async)]
pub fn cut_to_beats(engine: Shared) -> Result<BeatCut, String> {
    // Listening to the music takes a few seconds: on a copy, so the preview
    // and other buttons keep working meanwhile.
    let (timeline, revision) = {
        let e = engine.lock().unwrap_or_else(PoisonError::into_inner);
        (e.timeline().clone(), e.editor().revision())
    };
    let beats = qassa_engine::beats::music_beats(&timeline).map_err(|e| e.to_string())?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let beats = if engine.editor().revision() == revision { beats } else { qassa_engine::beats::music_beats(engine.timeline()).map_err(|e| e.to_string())? };
    let done = engine.cut_on_beats(&beats).map_err(|e| e.to_string())?;
    Ok(BeatCut { snap: snapshot(&engine), bpm: done.bpm, clips: done.clips })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraCut {
    snap: Snapshot,
    #[serde(flatten)]
    done: qassa_engine::cameras::CameraCut,
}

/// Lines up the cameras of a podcast by their sound and cuts to whoever is
/// talking. `wide` is the track of a camera that films everyone. One undo step.
#[tauri::command(async)]
pub fn switch_cameras(engine: Shared, wide: Option<qassa_timeline::Id>) -> Result<CameraCut, String> {
    // Reading every camera's sound takes a while: on a copy.
    let (timeline, revision) = {
        let e = engine.lock().unwrap_or_else(PoisonError::into_inner);
        (e.timeline().clone(), e.editor().revision())
    };
    let plan = crate::crash::guard(|| qassa_engine::cameras::plan_cameras(&timeline, revision, wide.as_ref()).map_err(|e| e.to_string()))?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let done = crate::crash::guard(|| engine.switch_cameras(&plan).map_err(|e| e.to_string()))?;
    Ok(CameraCut { snap: snapshot(&engine), done })
}

/// Turns the given pictures into a slideshow, `seconds` each.
#[tauri::command(async)]
pub fn make_slideshow(engine: Shared, clips: Vec<qassa_timeline::Id>, seconds: f64) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine.make_slideshow(&clips, Time::from_seconds(seconds.clamp(1.0, 20.0))).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

/// Puts a video or picture over the main video at the playhead, small in a
/// corner (picture in picture). One undo step.
#[tauri::command(async)]
pub fn add_on_top(engine: Shared, path: String, at: i64) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    crate::crash::guard(|| engine.add_on_top(&path, Time(at.max(0))).map_err(|e| e.to_string()))?;
    Ok(snapshot(&engine))
}
