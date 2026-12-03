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
