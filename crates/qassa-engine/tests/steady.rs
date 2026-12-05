//! v1.5: steadying a shaky video.

use qassa_engine::steady::{measure, shake_path, MARGIN};
use qassa_engine::Engine;
use qassa_timeline::{Command, Time};
use std::process::Command as Proc;

#[test]
fn shake_is_measured_and_taken_out() {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    qassa_engine::steady::set_cache_dir(dir.join("steady"));
    // A still, detailed picture whose window jumps 10 px right and back
    // every frame, as a hand-held camera would.
    let path = dir.join("shaky-still.mp4");
    if !path.exists() {
        let png = dir.join("shaky-still.png");
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=360x280", "-frames:v", "1"])
            .arg(&png)
            .status()
            .unwrap()
            .success());
        let tmp = dir.join(format!("part-{}-shaky.mp4", std::process::id()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-loop", "1", "-framerate", "30", "-t", "2", "-i"])
            .arg(&png)
            .args(["-vf", "crop=320:240:20+10*mod(n\\,2):20", "-pix_fmt", "yuv420p", "-c:v", "libx264", "-qp", "0"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    let mut engine = Engine::default();
    let ids = engine.import(&[&path]).unwrap();
    let asset = engine.timeline().assets.values().next().unwrap().clone();
    let _ = std::fs::remove_file(shake_path(&asset));

    let shake = measure(&asset, |_| true).unwrap();
    // The window moving right shows the picture moving left: the fix moves
    // it back right on those frames, by about 10 px of 320.
    let step = 10.0 / 320.0;
    let mid = &shake.dx[10..50];
    for w in mid.windows(2) {
        assert!(((w[0] - w[1]).abs() - step).abs() < 0.004, "every frame swings back by one step: {mid:?}");
    }
    assert!(shake.dy[10..50].iter().all(|d| d.abs() < 0.004), "no up-down shake: {:?}", &shake.dy[10..50]);
    assert!(shake.dx.iter().all(|d| d.abs() <= MARGIN));
    shake.save(&shake_path(&asset)).unwrap();

    // Steady on: frames side by side now look alike; off: they jump.
    let jump = |engine: &mut Engine| {
        let a = engine.render_frame(Time::from_seconds(1.0), 320, 240).unwrap();
        let b = engine.render_frame(Time::from_seconds(1.0 + 1.0 / 30.0), 320, 240).unwrap();
        a.data.iter().zip(&b.data).map(|(x, y)| (*x as i32 - *y as i32).unsigned_abs() as u64).sum::<u64>() as f64 / a.data.len() as f64
    };
    let shaky = jump(&mut engine);
    engine.execute(&Command::SetSteady { clips: ids.clone(), steady: true }).unwrap();
    assert_eq!(engine.editor().undo_label(), Some("Steady"));
    let steady = jump(&mut engine);
    assert!(steady < shaky * 0.6, "steady {steady} vs shaky {shaky}");
    assert!(engine.undo());
    assert!(!engine.timeline().tracks[0].clips[0].steady);
}

#[test]
fn things_moving_in_the_picture_are_not_shake() {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    // A room-like detailed background with a big box (like a person)
    // moving across it, filmed on a tripod: the measured fix stays small.
    let path = dir.join("busy-room.mp4");
    if !path.exists() {
        let png = dir.join("busy-room.png");
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "cellauto=s=320x240:rule=110:random_fill_ratio=0.5,scale=320:240", "-frames:v", "1"])
            .arg(&png)
            .status()
            .unwrap()
            .success());
        let tmp = dir.join(format!("part-{}-busy.mp4", std::process::id()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-loop", "1", "-framerate", "30", "-t", "2", "-i"])
            .arg(&png)
            .args(["-f", "lavfi", "-i", "mandelbrot=size=100x140:rate=30"])
            .args(["-filter_complex", "[0][1]overlay=x=30+t*60:y=50+10*sin(t*6):shortest=1", "-pix_fmt", "yuv420p", "-c:v", "libx264", "-qp", "0"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    let asset = qassa_media::asset_from_file(qassa_timeline::Id::new("busy"), &path).unwrap();
    let shake = measure(&asset, |_| true).unwrap();
    let most = shake.dx.iter().chain(&shake.dy).fold(0.0f32, |m, d| m.max(d.abs()));
    assert!(most < 0.01, "a still camera needs no fix: {most}");
}
