//! Keyframes: a clip shrinks into a box, fades, and the motion is undone.
use qassa_engine::Engine;
use qassa_timeline::{Command, Motion, MotionKey, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn blue() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("blue-still.mp4");
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=blue:size=320x240:rate=30:duration=4"])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn at(f: &qassa_media::RgbaFrame, x: f32, y: f32) -> [u8; 3] {
    let i = (((y * f.height as f32) as u32 * f.width + (x * f.width as f32) as u32) * 4) as usize;
    [f.data[i], f.data[i + 1], f.data[i + 2]]
}

#[test]
fn keyframes_shrink_move_and_fade_the_picture_between_keys() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    engine.import(&[blue()]).unwrap();
    let clip = engine.timeline().tracks[0].clips[0].id.clone();
    let s = Time::from_seconds;
    // Full size at 1 s, half size and moved right at 3 s.
    let motion = Motion { keys: vec![MotionKey::at(s(1.0)), MotionKey { scale: 0.5, x: 0.25, opacity: 0.5, ..MotionKey::at(s(3.0)) }] };
    engine.execute(&Command::SetMotion { clip: clip.clone(), motion: Some(motion) }).unwrap();
    let frame = |e: &mut Engine, t: f64| e.render_frame(s(t), 320, 240).unwrap();
    let start = frame(&mut engine, 0.5);
    assert!(at(&start, 0.05, 0.05)[2] > 180, "untouched before the first key");
    let end = frame(&mut engine, 3.5);
    assert!(at(&end, 0.05, 0.05)[2] < 20, "corner is empty once small: {:?}", at(&end, 0.05, 0.05));
    let inside = at(&end, 0.75, 0.5)[2];
    assert!((90..=150).contains(&inside), "half see-through blue where it moved: {inside}");
    assert!(at(&end, 0.2, 0.5)[2] < 20, "left side empty after the move");
    let mid = frame(&mut engine, 2.0);
    let m = at(&mid, 0.05, 0.5)[2];
    assert!(m > 20 && m < 200 || at(&mid, 0.02, 0.02)[2] < 20, "in between at 2 s");
    assert!(engine.undo());
    assert!(engine.timeline().tracks[0].clips[0].motion.is_none());
    assert!(at(&frame(&mut engine, 3.5), 0.05, 0.05)[2] > 180);
}
