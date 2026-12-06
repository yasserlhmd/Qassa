//! What this device can do. The front end gathers the facts (memory, graphics
//! cards, battery) once, this module adds a short speed test, places the
//! device in one of five tiers and says, per feature, how well it runs here
//! and which model size to use. The profile stays on the device.

use qassa_media::{encoder_report, Mp4Writer, RgbaFrame, VideoDecoder, VideoQuality};
use qassa_timeline::Time;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Bumped when the profile's meaning changes, so old ones are made again.
pub const PROFILE_VERSION: u32 = 1;

/// How strong the device is, from Basic to Workstation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tier {
    Basic,
    Light,
    Standard,
    Strong,
    Workstation,
}

impl Tier {
    fn down(self) -> Tier {
        match self {
            Tier::Workstation => Tier::Strong,
            Tier::Strong => Tier::Standard,
            Tier::Standard => Tier::Light,
            _ => Tier::Basic,
        }
    }
}

/// One graphics card as the system reports it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Gpu {
    pub name: String,
    /// "nvidia", "amd", "intel", "apple" or "other".
    pub vendor: String,
    /// Its own memory (not shared with the processor).
    pub discrete: bool,
    pub memory_gb: Option<f32>,
}

/// Facts the front end reads from the system.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Facts {
    /// "linux", "windows", "macos", "android" or "ios".
    pub os: String,
    pub cpu: String,
    pub cores: u32,
    /// Apple silicon, ARM laptops: memory is shared with the graphics.
    pub arm: bool,
    pub memory_gb: f32,
    pub free_disk_gb: Option<f32>,
    /// None on a desktop computer.
    pub on_battery: Option<bool>,
    pub gpus: Vec<Gpu>,
    /// NVIDIA card on the open "nouveau" driver: no NVENC or CUDA.
    pub nouveau: bool,
}

impl Facts {
    /// Changes when the hardware or drivers do, so the profile is made again.
    pub fn fingerprint(&self) -> String {
        let gpus: Vec<&str> = self.gpus.iter().map(|g| g.name.as_str()).collect();
        format!("{}|{}|{}|{:.0}|{}|{}", self.os, self.cpu, self.cores, self.memory_gb, gpus.join(","), self.nouveau)
    }

    fn best_gpu_memory(&self) -> f32 {
        self.gpus.iter().filter(|g| g.discrete).filter_map(|g| g.memory_gb).fold(0.0, f32::max)
    }

    /// A phone or tablet: Android or iOS.
    pub fn phone(&self) -> bool {
        matches!(self.os.as_str(), "android" | "ios")
    }

    fn intel_mac(&self) -> bool {
        self.os == "macos" && !self.arm
    }

    /// Memory an AI model may use: a discrete card's own memory, or most of
    /// the shared memory on Apple silicon, else part of the system's.
    pub fn ai_memory_gb(&self) -> f32 {
        let card = self.best_gpu_memory();
        let shared = if self.arm { self.memory_gb * 0.6 } else { self.memory_gb * 0.4 };
        card.max(shared)
    }
}

/// Results of the speed test.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Speed {
    /// 1080p pictures per second the export encoder writes.
    pub encode_fps: f32,
    /// 1080p pictures per second decoded and scaled.
    pub decode_fps: f32,
}

/// The saved profile.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub version: u32,
    /// Seconds since 1970.
    pub made_at: u64,
    pub fingerprint: String,
    pub facts: Facts,
    pub speed: Speed,
    pub tier: Option<Tier>,
    /// Export encoder: "nvenc", "vaapi", … or "x264".
    pub encoder: String,
    /// Graphics encoders tried and whether they worked.
    pub encoders_tried: Vec<(String, bool)>,
    /// Things that failed on this device and are not tried again until the
    /// drivers change ("hw-decode", "gpu-ai").
    pub failed: Vec<String>,
    /// "Use this instead" choices by feature.
    pub overrides: BTreeMap<String, String>,
}

impl Profile {
    /// Whether it should be made again for these facts.
    pub fn stale(&self, facts: &Facts) -> bool {
        self.version != PROFILE_VERSION || self.fingerprint != facts.fingerprint()
    }

    pub fn tier(&self) -> Tier {
        self.tier.unwrap_or(Tier::Standard)
    }
}

/// The tier from memory and graphics card, one step down when the speed
/// test is slow. Intel Macs are Light at most. Phones are Basic or Light:
/// even a fast phone gets hot and slows down on long AI jobs, and it runs on
/// battery, so it is never placed with desktop computers.
pub fn tier_of(facts: &Facts, speed: &Speed) -> Tier {
    let ram = facts.memory_gb;
    if facts.phone() {
        let slow = speed.encode_fps > 0.0 && speed.encode_fps < 10.0;
        return if ram < 5.5 || slow { Tier::Basic } else { Tier::Light };
    }
    let card = facts.best_gpu_memory();
    let mut tier = if ram < 6.0 {
        Tier::Basic
    } else if ram < 11.5 {
        Tier::Light
    } else if card >= 12.0 && ram >= 31.0 {
        Tier::Workstation
    } else if card >= 6.0 || (facts.arm && facts.os == "macos" && ram >= 15.0) {
        Tier::Strong
    } else {
        Tier::Standard
    };
    if speed.encode_fps > 0.0 && speed.encode_fps < 15.0 {
        tier = tier.down();
    }
    if facts.intel_mac() {
        tier = tier.min(Tier::Light);
    }
    tier
}

/// Captions model size for a tier: "base", "small" or "turbo".
pub fn whisper_for(tier: Tier) -> &'static str {
    match tier {
        Tier::Basic => "base",
        Tier::Light => "small",
        _ => "turbo",
    }
}

/// Shorts and hooks model size for a tier: "0.6b", "1.7b" or "4b".
pub fn llm_for(tier: Tier) -> &'static str {
    match tier {
        Tier::Basic => "0.6b",
        Tier::Light => "1.7b",
        _ => "4b",
    }
}

/// How a feature runs on this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Fast,
    Slower,
    /// Runs with a smaller model.
    Lighter,
    NotHere,
}

/// One row of the "What this device can do" screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    /// "export", "preview4k", "captions", "shorts", "background", "voice",
    /// "steady", "translate", "readAloud", "yourVoice", "presenter".
    pub feature: String,
    pub level: Level,
    /// Model size picked, where the feature has a choice.
    pub model: Option<String>,
    /// About how many minutes it takes for a 10-minute video.
    pub minutes_per_10: Option<f32>,
}

/// What runs the presenter's models (PyTorch) on this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Accel {
    /// An NVIDIA card with NVIDIA's own driver.
    Cuda,
    /// An AMD card on Linux (ROCm): best effort.
    Rocm,
    /// Apple silicon: best effort, slow.
    Mps,
    /// Nothing that can run it in a sensible time (the processor alone
    /// would take hours for a minute of video, so it is not offered).
    None,
}

/// How "Your presenter" (lips moved to new words, a talking photo) runs here.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenterFit {
    pub accel: Accel,
    pub level: Level,
    /// About how many seconds of work one second of video takes (0 when it
    /// can't run here).
    pub seconds_per_second: f32,
    /// A talking photo can run (it needs a strong card, 12 GB or more).
    pub photo: bool,
    /// Why not, when it can't: "memory", "card", "cardMemory", "driver".
    pub reason: Option<&'static str>,
}

/// Lip sync (MuseTalk) needs about 6 GB on the card; a talking photo
/// (EchoMimicV3) about 12 GB; and the computer itself 12 GB or more.
pub fn presenter_fit(f: &Facts) -> PresenterFit {
    let no = |reason| PresenterFit { accel: Accel::None, level: Level::NotHere, seconds_per_second: 0.0, photo: false, reason: Some(reason) };
    if f.memory_gb < 11.5 {
        return no("memory");
    }
    let best = |vendor: &str| f.gpus.iter().filter(|g| g.vendor == vendor && g.discrete).filter_map(|g| g.memory_gb).fold(0.0f32, f32::max);
    let nvidia = best("nvidia");
    let amd = best("amd");
    let has_nvidia = f.gpus.iter().any(|g| g.vendor == "nvidia");
    if nvidia >= 5.5 && f.nouveau {
        return no("driver");
    }
    if nvidia >= 5.5 {
        let sps = if nvidia >= 11.5 {
            1.0
        } else if nvidia >= 7.5 {
            2.0
        } else {
            4.0
        };
        let level = if nvidia >= 7.5 { Level::Fast } else { Level::Slower };
        return PresenterFit { accel: Accel::Cuda, level, seconds_per_second: sps, photo: nvidia >= 11.5 && f.memory_gb >= 15.5, reason: None };
    }
    if amd >= 7.5 && f.os == "linux" {
        return PresenterFit { accel: Accel::Rocm, level: Level::Slower, seconds_per_second: 4.0, photo: false, reason: None };
    }
    if f.os == "macos" && f.arm && f.memory_gb >= 15.5 {
        return PresenterFit { accel: Accel::Mps, level: Level::Slower, seconds_per_second: 8.0, photo: false, reason: None };
    }
    if has_nvidia || amd > 0.0 {
        return no("cardMemory");
    }
    no("card")
}

fn verdict(feature: &str, level: Level, model: Option<&str>, minutes: Option<f32>) -> Verdict {
    Verdict { feature: feature.into(), level, model: model.map(Into::into), minutes_per_10: minutes.map(|m| (m * 2.0).round().max(1.0) / 2.0) }
}

/// Every feature's row for this profile.
pub fn verdicts(p: &Profile) -> Vec<Verdict> {
    if p.facts.phone() {
        return phone_verdicts(p);
    }
    let tier = p.tier();
    let hw = p.encoder != "x264" && !p.encoder.is_empty();
    // Export renders, mixes and encodes: about half the encoder's raw speed.
    let render_fps = if p.speed.encode_fps > 0.0 { (p.speed.encode_fps.min(p.speed.decode_fps.max(1.0)) * 0.5).max(1.0) } else { 15.0 };
    let export_min = 10.0 * 30.0 / render_fps;
    let level_by = |fast: Tier, works: Tier| {
        if tier >= fast {
            Level::Fast
        } else if tier >= works {
            Level::Slower
        } else {
            Level::NotHere
        }
    };
    let whisper = p.overrides.get("captions").map(String::as_str).unwrap_or(whisper_for(tier));
    let llm = p.overrides.get("shorts").map(String::as_str).unwrap_or(llm_for(tier));
    let lighter = |m: &str, full: &str| if m == full { Level::Fast } else { Level::Lighter };
    let caption_min: f32 = match whisper {
        "base" => 2.0,
        "small" => 3.0,
        _ if tier >= Tier::Strong => 1.0,
        _ => 4.0,
    };
    vec![
        verdict("export", if hw || export_min <= 10.0 { Level::Fast } else { Level::Slower }, None, Some(export_min)),
        verdict("preview4k", if tier >= Tier::Standard { Level::Fast } else { Level::Slower }, None, None),
        verdict("captions", lighter(whisper, "turbo"), Some(whisper), Some(caption_min)),
        verdict("shorts", if llm == "own" { Level::Fast } else { lighter(llm, "4b") }, Some(llm), Some(if tier >= Tier::Strong { 1.0 } else { 3.0 })),
        verdict("background", level_by(Tier::Standard, Tier::Basic), None, Some(if tier >= Tier::Strong { 3.0 } else { 10.0 })),
        verdict("voice", level_by(Tier::Light, Tier::Basic), None, Some(1.0)),
        verdict("steady", Level::Fast, None, Some(1.0)),
        verdict("translate", lighter(llm, "4b"), Some(llm), Some(1.0)),
        verdict("readAloud", Level::Fast, None, Some(1.0)),
        verdict("yourVoice", level_by(Tier::Strong, Tier::Standard), None, None),
        {
            let fit = presenter_fit(&p.facts);
            verdict("presenter", fit.level, None, (fit.seconds_per_second > 0.0).then_some(fit.seconds_per_second * 10.0))
        },
    ]
}

/// The rows on a phone. Editing, captions (with a smaller model), voice
/// clean-up and export run on the phone. The language model, Piper's read
/// aloud, copied voices (their model runs in the AI helper program) and the
/// presenter need programs or memory a phone does not have: there the way
/// out is your own AI key, or doing that step on a paired computer.
fn phone_verdicts(p: &Profile) -> Vec<Verdict> {
    let tier = p.tier();
    let light = tier >= Tier::Light;
    let render_fps = if p.speed.encode_fps > 0.0 { (p.speed.encode_fps.min(p.speed.decode_fps.max(1.0)) * 0.5).max(1.0) } else { 8.0 };
    let export_min = 10.0 * 30.0 / render_fps;
    let whisper = p.overrides.get("captions").map(String::as_str).unwrap_or(whisper_for(tier));
    let own = p.overrides.get("shorts").is_some_and(|m| m == "own");
    // Shorts and translating need the language model: only through your own key here.
    let thinking = |feature: &str| if own { verdict(feature, Level::Fast, Some("own"), Some(1.0)) } else { verdict(feature, Level::NotHere, None, None) };
    vec![
        verdict("export", if export_min <= 10.0 { Level::Fast } else { Level::Slower }, None, Some(export_min)),
        verdict("preview4k", Level::Slower, None, None),
        verdict("captions", Level::Lighter, Some(whisper), Some(if light { 4.0 } else { 6.0 })),
        thinking("shorts"),
        verdict("background", if light { Level::Slower } else { Level::NotHere }, None, Some(15.0)),
        verdict("voice", if light { Level::Fast } else { Level::Slower }, None, Some(2.0)),
        verdict("steady", Level::Slower, None, Some(3.0)),
        thinking("translate"),
        verdict("readAloud", Level::NotHere, None, None),
        verdict("yourVoice", Level::NotHere, None, None),
        verdict("presenter", Level::NotHere, None, None),
    ]
}

/// Short tips that are true for this device, as keys the front end words:
/// "plugIn", "nvidiaDriver", "freeMemory", "lowDisk".
pub fn tips(p: &Profile) -> Vec<&'static str> {
    let f = &p.facts;
    let mut out = Vec::new();
    if f.on_battery == Some(true) {
        out.push("plugIn");
    }
    if f.nouveau {
        out.push("nvidiaDriver");
    }
    // Phones manage their own memory: closing other apps is not the person's job.
    if f.memory_gb < 11.5 && !f.phone() {
        out.push("freeMemory");
    }
    if f.free_disk_gb.is_some_and(|d| d < 10.0) {
        out.push("lowDisk");
    }
    out
}

/// A one-second speed test: encodes 30 pictures at 1080p with the export
/// encoder, then decodes them back. Writes a scratch file in `dir`.
pub fn measure_speed(dir: &Path) -> crate::EngineResult<Speed> {
    let path = dir.join("qassa-speed-test.mp4");
    let (w, h) = (1920u32, 1080u32);
    let frames = 30i64;
    let mut data = vec![0u8; (w * h * 4) as usize];
    let start = std::time::Instant::now();
    let mut writer = Mp4Writer::create(&path, w, h, (30, 1), 0, VideoQuality::default())?;
    for i in 0..frames {
        for (p, px) in data.as_chunks_mut::<4>().0.iter_mut().enumerate().step_by(7) {
            px.copy_from_slice(&[(p as i64 + i * 13) as u8, (p / 1920) as u8, (i * 8) as u8, 255]);
        }
        writer.write_video(&RgbaFrame { width: w, height: h, data: data.clone(), time: Time::ZERO }, i)?;
    }
    writer.finish()?;
    let encode_fps = frames as f32 / start.elapsed().as_secs_f32().max(0.001);
    let start = std::time::Instant::now();
    let mut decoder = VideoDecoder::open(&path)?;
    for i in 0..frames {
        decoder.frame_at(Time::from_seconds(i as f64 / 30.0), 960, 540)?;
    }
    let decode_fps = frames as f32 / start.elapsed().as_secs_f32().max(0.001);
    let _ = std::fs::remove_file(&path);
    Ok(Speed { encode_fps, decode_fps })
}

/// Makes a profile from the facts: speed test, encoder probe, tier.
pub fn build(facts: Facts, dir: &Path, made_at: u64) -> crate::EngineResult<Profile> {
    let speed = measure_speed(dir)?;
    let report = encoder_report();
    let tier = tier_of(&facts, &speed);
    Ok(Profile {
        version: PROFILE_VERSION,
        made_at,
        fingerprint: facts.fingerprint(),
        facts,
        speed,
        tier: Some(tier),
        encoder: report.chosen.id().into(),
        encoders_tried: report.tried.iter().map(|(e, ok)| (e.id().to_string(), *ok)).collect(),
        failed: Vec::new(),
        overrides: BTreeMap::new(),
    })
}
