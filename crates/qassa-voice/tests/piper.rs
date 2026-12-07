//! Downloads the real Piper program and an English voice from GitHub, then
//! reads text aloud. Needs the network: runs when QASSA_PIPER_TEST=1.

use qassa_voice::{fetch, Voice, Voices};
use std::path::Path;
use std::process::Command;

#[test]
fn piper_is_fetched_once_and_reads_text_aloud() {
    if std::env::var_os("QASSA_PIPER_TEST").is_none_or(|v| v != "1") {
        eprintln!("skipped: set QASSA_PIPER_TEST=1 to download Piper");
        return;
    }
    let root = std::env::temp_dir().join(format!("qassa-piper-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let voices = Voices::new(&root);
    // A small test voice from Piper's own GitHub releases, put in place by hand.
    let tgz = root.join("lessac.tar.gz");
    std::fs::create_dir_all(&voices.dir).unwrap();
    fetch("https://github.com/rhasspy/piper/releases/download/v0.0.2/voice-en-us-lessac-low.tar.gz", &tgz, 58_287_602, None, &mut |_, _| true).unwrap();
    let ok = Command::new("tar").arg("-xzf").arg(&tgz).arg("-C").arg(&voices.dir).status().unwrap();
    assert!(ok.success());
    let model = voices.dir.join("en-us-lessac-low.onnx");
    let voice = Voice {
        id: "test-lessac",
        name: "Test",
        language: "en",
        female: true,
        url: "https://example.invalid/unused.onnx",
        bytes: std::fs::metadata(&model).unwrap().len(),
        licence: "",
        free: false,
    };
    std::fs::rename(&model, voice.path_in(&voices.dir)).unwrap();
    std::fs::rename(voices.dir.join("en-us-lessac-low.onnx.json"), voice.config_in(&voices.dir)).unwrap();

    assert!(voices.program().is_none());
    let mut seen = 0;
    let program = voices
        .prepare(&voice, &mut |d, _| {
            seen = d;
            true
        })
        .unwrap();
    assert!(program.is_file() && seen > 20_000_000, "Piper downloaded ({seen} bytes)");

    let out = root.join("hello.wav");
    voices.speak(&voice, "Hello from Qassa.\nThis voice was made on your computer", 1.0, &out).unwrap();
    let slow = root.join("slow.wav");
    voices.speak(&voice, "Hello from Qassa.\nThis voice was made on your computer", 0.7, &slow).unwrap();
    let (normal, slower) = (seconds(&out), seconds(&slow));
    assert!(normal > 2.0 && normal < 8.0, "{normal} s");
    // Piper varies each sound's length at random (noise_w), so two reads of
    // the same text differ; 0.7 speed stretches by ~1.43, but a 1.19 has been
    // seen on CI. Check the direction with room for that randomness.
    assert!(slower > normal * 1.1, "slower speed reads longer: {slower} vs {normal}");
    assert!(voices.speak(&voice, "  \n ", 1.0, &out).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

fn seconds(wav: &Path) -> f64 {
    let b = std::fs::read(wav).unwrap();
    let rate = u32::from_le_bytes(b[24..28].try_into().unwrap()) as f64;
    let ch = u16::from_le_bytes(b[22..24].try_into().unwrap()) as f64;
    let bits = u16::from_le_bytes(b[34..36].try_into().unwrap()) as f64;
    (b.len() as f64 - 44.0) / (rate * ch * bits / 8.0)
}
