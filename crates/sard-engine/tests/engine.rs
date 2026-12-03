use sard_engine::Engine;
use sard_timeline::{Command, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn clip(name: &str, color: &str, seconds: u32) -> PathBuf {
    let dir = std::env::temp_dir().join("sard-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.mp4"));
    if !path.exists() {
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("color=c={color}:size=1080x1920:rate=30:duration={seconds}"))
            .args(["-f", "lavfi", "-i", &format!("sine=duration={seconds}"), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&path)
            .status()
            .unwrap()
            .success());
    }
    path
}

fn pixel(f: &sard_media::RgbaFrame, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * f.width + x) * 4) as usize;
    f.data[i..i + 4].try_into().unwrap()
}

#[test]
fn import_appends_and_preview_shows_the_right_clip() {
    let mut engine = Engine::default();
    let ids = engine.import(&[clip("red", "red", 2), clip("blue", "blue", 2)]).unwrap();
    assert_eq!(ids.len(), 2);
    let tl = engine.timeline();
    assert_eq!(tl.tracks.len(), 1, "videos carry their own audio; got {:?}", tl.tracks.iter().map(|t| &t.name).collect::<Vec<_>>());
    assert!((tl.duration().as_seconds() - 4.0).abs() < 0.1);

    let red = engine.render_frame(Time::from_seconds(1.0), 270, 480).unwrap();
    assert_eq!((red.width, red.height), (270, 480));
    let p = pixel(&red, 135, 240);
    assert!(p[0] > 200 && p[2] < 60, "expected red, got {p:?}");
    let blue = engine.render_frame(Time::from_seconds(3.0), 270, 480).unwrap();
    let p = pixel(&blue, 135, 240);
    assert!(p[2] > 200 && p[0] < 60, "expected blue, got {p:?}");

    // Ripple-delete the red clip: blue now starts at 0.
    engine.execute(&Command::Delete { clips: vec![ids[0].clone()], ripple: true }).unwrap();
    let p = pixel(&engine.render_frame(Time::from_seconds(0.5), 270, 480).unwrap(), 135, 240);
    assert!(p[2] > 200, "expected blue after ripple delete, got {p:?}");
    assert!(engine.undo());
    let p = pixel(&engine.render_frame(Time::from_seconds(0.5), 270, 480).unwrap(), 135, 240);
    assert!(p[0] > 200, "expected red after undo, got {p:?}");
}

fn peak(buf: &[f32]) -> f32 {
    buf.iter().map(|s| s.abs()).fold(0.0, f32::max)
}

#[test]
fn audio_mix_follows_the_timeline() {
    let mut engine = Engine::default();
    let ids = engine.import(&[clip("red", "red", 2), clip("blue", "blue", 2)]).unwrap();
    let rate = 48_000;
    let mut mixer = sard_engine::AudioMixer::new(engine.timeline().clone(), rate);
    let mut buf = vec![0.0f32; 4800 * 2];
    mixer.mix(rate as i64, &mut buf); // 1.0 s: inside the first clip
    assert!(peak(&buf) > 0.05, "tone expected");
    mixer.mix(5 * rate as i64, &mut buf); // past the end
    assert_eq!(peak(&buf), 0.0);

    // Mid-buffer clip boundary at 2.0 s, then nothing after the first clip is deleted (no ripple).
    engine.execute(&Command::Delete { clips: vec![ids[1].clone()], ripple: false }).unwrap();
    mixer.set_timeline(engine.timeline().clone());
    mixer.mix(2 * rate as i64 - 2400, &mut buf);
    assert!(peak(&buf[..4000]) > 0.05, "first clip still sounds");
    assert_eq!(peak(&buf[5000..]), 0.0, "deleted clip is silent");
}
