//! Whether each part of the pack can run on this device, how well, with
//! which build, and about how long one thing takes. A part that can't run
//! is not offered at all; the screen says why in plain words ("needs a
//! stronger graphics card").

use crate::catalog::Engine;
use crate::Kind;
use qassa_engine::device::{Facts, Level};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fit {
    pub level: Level,
    /// What runs it here.
    pub engine: Engine,
    /// About how many seconds one thing takes (a picture, a clip of a few
    /// seconds, a moving photo, a minute of music); 0 when it can't run.
    pub seconds_each: f32,
    /// Why not: "card" (needs a stronger graphics card), "memory", "phone".
    pub reason: Option<&'static str>,
    /// Work is moved to the processor to fit the card (slower, smaller).
    pub offload: bool,
}

fn no(reason: &'static str) -> Fit {
    Fit { level: Level::NotHere, engine: Engine::Cpu, seconds_each: 0.0, reason: Some(reason), offload: false }
}

fn card_memory(f: &Facts) -> f32 {
    f.gpus.iter().filter(|g| g.discrete && g.vendor != "intel").filter_map(|g| g.memory_gb).fold(0.0, f32::max)
}

fn apple(f: &Facts) -> bool {
    f.os == "macos" && f.arm
}

/// How each part runs on a device with these facts.
pub fn fit(kind: Kind, f: &Facts) -> Fit {
    if f.phone() {
        // Depth runs in Qassa itself, so a phone can do it, slowly; the
        // others need programs and memory a phone does not have.
        return if kind == Kind::Depth && f.memory_gb >= 5.5 {
            Fit { level: Level::Slower, engine: Engine::Cpu, seconds_each: 40.0, reason: None, offload: false }
        } else {
            no("phone")
        };
    }
    let card = card_memory(f);
    let ram = f.memory_gb;
    let nouveau = f.nouveau;
    let gpu = |need: f32| card >= need && !nouveau;
    match kind {
        Kind::Picture => {
            if ram < 11.5 {
                no("memory")
            } else if gpu(7.5) {
                Fit { level: Level::Fast, engine: Engine::Vulkan, seconds_each: if card >= 11.5 { 15.0 } else { 30.0 }, reason: None, offload: card < 11.5 }
            } else if gpu(5.5) {
                Fit { level: Level::Slower, engine: Engine::Vulkan, seconds_each: 70.0, reason: None, offload: true }
            } else if apple(f) && ram >= 15.5 {
                Fit { level: Level::Slower, engine: Engine::Metal, seconds_each: 60.0, reason: None, offload: false }
            } else if ram >= 15.5 && f.cores >= 6 && !(f.os == "macos" && !f.arm) {
                // The processor alone: minutes per picture, made smaller.
                Fit { level: Level::Slower, engine: Engine::Cpu, seconds_each: 420.0, reason: None, offload: false }
            } else {
                no("card")
            }
        }
        Kind::Clip => {
            if ram < 15.5 {
                no("memory")
            } else if gpu(11.5) {
                Fit { level: Level::Slower, engine: Engine::Vulkan, seconds_each: 150.0, reason: None, offload: false }
            } else if gpu(7.5) {
                Fit { level: Level::Slower, engine: Engine::Vulkan, seconds_each: 360.0, reason: None, offload: true }
            } else if apple(f) && ram >= 23.5 {
                Fit { level: Level::Slower, engine: Engine::Metal, seconds_each: 600.0, reason: None, offload: false }
            } else {
                // Heavy: graphics cards only.
                no("card")
            }
        }
        Kind::Depth => {
            if ram < 3.5 {
                no("memory")
            } else if ram >= 11.5 && f.cores >= 6 {
                Fit { level: Level::Fast, engine: Engine::Cpu, seconds_each: 12.0, reason: None, offload: false }
            } else {
                Fit { level: Level::Slower, engine: Engine::Cpu, seconds_each: 30.0, reason: None, offload: false }
            }
        }
        Kind::Music => {
            if ram < 7.5 {
                no("memory")
            } else if gpu(5.5) {
                Fit { level: Level::Fast, engine: Engine::Vulkan, seconds_each: 30.0, reason: None, offload: false }
            } else if apple(f) {
                Fit { level: Level::Fast, engine: Engine::Metal, seconds_each: 40.0, reason: None, offload: false }
            } else {
                Fit { level: Level::Slower, engine: Engine::Cpu, seconds_each: 180.0, reason: None, offload: false }
            }
        }
    }
}

/// The picture size for a frame shape: the long side 1024 on a graphics
/// card (768 on the processor), both sides multiples of 64.
pub fn picture_size(frame_w: u32, frame_h: u32, engine: Engine) -> (u32, u32) {
    let long = if engine == Engine::Cpu { 768.0 } else { 1024.0 };
    let (w, h) = (frame_w.max(1) as f32, frame_h.max(1) as f32);
    let scale = long / w.max(h);
    let r = |v: f32| (((v * scale) / 64.0).round() as u32).clamp(4, 32) * 64;
    (r(w), r(h))
}

/// Wan 2.1 1.3B makes 832 x 480 (or 480 x 832 standing up; a square frame
/// gets 624 x 624).
pub fn clip_size(frame_w: u32, frame_h: u32) -> (u32, u32) {
    if frame_w > frame_h {
        (832, 480)
    } else if frame_h > frame_w {
        (480, 832)
    } else {
        (624, 624)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_engine::device::Gpu;

    fn pc(ram: f32, cores: u32, card: Option<(&str, f32)>) -> Facts {
        let gpus = card.map(|(v, gb)| vec![Gpu { name: v.into(), vendor: v.into(), discrete: true, memory_gb: Some(gb) }]).unwrap_or_default();
        Facts { os: "linux".into(), cores, memory_gb: ram, gpus, ..Facts::default() }
    }

    #[test]
    fn heavy_parts_need_a_graphics_card_and_say_so() {
        let laptop = pc(16.0, 4, None);
        assert_eq!(fit(Kind::Clip, &laptop).reason, Some("card"));
        assert_eq!(fit(Kind::Picture, &laptop).reason, Some("card"), "4 cores: too slow to offer");
        let small = pc(8.0, 8, None);
        assert_eq!(fit(Kind::Picture, &small).reason, Some("memory"));
        let gamer = pc(32.0, 8, Some(("nvidia", 12.0)));
        assert_eq!(fit(Kind::Picture, &gamer).level, Level::Fast);
        assert!(!fit(Kind::Picture, &gamer).offload);
        assert_eq!(fit(Kind::Clip, &gamer).engine, Engine::Vulkan);
        let eight = pc(16.0, 8, Some(("amd", 8.0)));
        assert!(fit(Kind::Picture, &eight).offload, "8 GB: work moved to the processor");
        assert_eq!(fit(Kind::Clip, &eight).level, Level::Slower);
        let six = pc(16.0, 8, Some(("nvidia", 6.0)));
        assert_eq!(fit(Kind::Clip, &six).reason, Some("card"));
        assert_eq!(fit(Kind::Picture, &six).level, Level::Slower);
        // NVIDIA on the open driver can't use the card.
        let nouveau = Facts { nouveau: true, ..gamer.clone() };
        assert_eq!(fit(Kind::Clip, &nouveau).reason, Some("card"));
    }

    #[test]
    fn depth_motion_runs_on_any_computer() {
        for f in [pc(8.0, 4, None), pc(4.0, 2, None), pc(32.0, 16, Some(("nvidia", 24.0)))] {
            assert_ne!(fit(Kind::Depth, &f).level, Level::NotHere, "{f:?}");
            assert_eq!(fit(Kind::Depth, &f).engine, Engine::Cpu);
        }
        let processor_pc = pc(16.0, 8, None);
        assert_eq!(fit(Kind::Picture, &processor_pc).engine, Engine::Cpu, "pictures on a processor, slowly");
        assert!(fit(Kind::Picture, &processor_pc).seconds_each > 120.0);
    }

    #[test]
    fn macs_and_phones() {
        let mac = Facts { os: "macos".into(), arm: true, cores: 8, memory_gb: 16.0, ..Facts::default() };
        assert_eq!(fit(Kind::Picture, &mac).engine, Engine::Metal);
        assert_eq!(fit(Kind::Clip, &mac).reason, Some("card"), "16 GB Mac: too little for clips");
        let big_mac = Facts { memory_gb: 32.0, ..mac.clone() };
        assert_eq!(fit(Kind::Clip, &big_mac).engine, Engine::Metal);
        let intel_mac = Facts { os: "macos".into(), arm: false, cores: 8, memory_gb: 16.0, ..Facts::default() };
        assert_eq!(fit(Kind::Picture, &intel_mac).reason, Some("card"));
        let phone = Facts { os: "android".into(), cores: 8, memory_gb: 8.0, ..Facts::default() };
        for k in [Kind::Picture, Kind::Clip, Kind::Music] {
            assert_eq!(fit(k, &phone).reason, Some("phone"));
        }
        assert_eq!(fit(Kind::Depth, &phone).level, Level::Slower);
    }

    #[test]
    fn sizes_fit_the_frame() {
        assert_eq!(picture_size(1080, 1920, Engine::Vulkan), (576, 1024));
        assert_eq!(picture_size(1920, 1080, Engine::Cpu), (768, 448));
        assert_eq!(picture_size(1080, 1080, Engine::Metal), (1024, 1024));
        for (w, h) in [picture_size(1080, 1920, Engine::Vulkan), picture_size(1, 5000, Engine::Cpu)] {
            assert!(w % 64 == 0 && h % 64 == 0 && w >= 256 && h >= 256);
        }
        assert_eq!(clip_size(1080, 1920), (480, 832));
        assert_eq!(clip_size(1920, 1080), (832, 480));
    }
}
