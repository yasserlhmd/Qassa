//! A long recording is cleaned a second at a time: memory stays flat.
use qassa_engine::{voice, Engine};
use std::process::Command as Proc;

fn peak_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()))
        .unwrap_or(0)
}

#[test]
fn a_long_recording_is_cleaned_without_holding_it_all_in_memory() {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("long-talk.m4a");
    if !path.exists() {
        let tmp = dir.join(format!("part-{}-long-talk.m4a", std::process::id()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "anoisesrc=d=180:c=pink:a=0.05", "-c:a", "aac"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    voice::set_cache_dir(dir.join("voice-cache-long"));
    let mut engine = Engine::default();
    engine.import(&[&path]).unwrap();
    let asset = engine.timeline().assets.values().next().unwrap().clone();
    let preset = qassa_timeline::VoicePreset::Studio;
    let _ = std::fs::remove_file(voice::cleaned_path(&asset, preset));
    let before = peak_kb();
    let made = voice::prepare(&asset, preset, &mut |_| true).unwrap();
    let grew_mb = (peak_kb().saturating_sub(before)) / 1024;
    // Three minutes in memory, as it used to be, is well over 100 MB.
    if before > 0 {
        assert!(grew_mb < 60, "memory grew by {grew_mb} MB");
    }
    // As long as the original, to the sample.
    let len = std::fs::metadata(&made).unwrap().len() as usize;
    let samples = (len - 44) / 2;
    let want = (asset.duration.as_seconds() * voice::VOICE_RATE as f64).round() as usize;
    assert!(samples.abs_diff(want) <= 2, "{samples} vs {want}");
}
