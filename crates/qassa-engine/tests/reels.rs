//! v0.4: vertical reframing that follows a face.

use qassa_engine::faces::FaceFinder;
use qassa_engine::Engine;
use qassa_timeline::{Command, Framing, Settings, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn dir() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A wide 1280x720 green video where a face sits on the left for 2 s, then on the right.
pub fn moving_face() -> PathBuf {
    let path = dir().join("moving-face.mp4");
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        let face = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/face.png");
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=0x00a000:size=1280x720:rate=10:duration=4"])
            .args(["-loop", "1", "-i", face])
            .args(["-filter_complex", "[0][1]overlay=x='if(lt(t,2),100,850)':y=160:shortest=1"])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-t", "4"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn seconds(x: f64) -> Time {
    Time::from_seconds(x)
}

fn is_green(p: &[u8]) -> bool {
    p[1] > 120 && p[0] < 60 && p[2] < 60
}

fn centre_is_green(f: &qassa_media::RgbaFrame) -> bool {
    let i = (((f.height / 2) * f.width + f.width / 2) * 4) as usize;
    is_green(&f.data[i..i + 4])
}

#[test]
fn faces_are_found_and_followed() {
    let path = moving_face();
    let mut finder = FaceFinder::new();
    let samples = finder.track(&path, Time::ZERO, seconds(4.0), &mut |_| true).unwrap();
    assert_eq!(samples.len(), 8);
    let xs: Vec<Option<f32>> = samples.iter().map(|(_, p)| p.map(|p| p.0)).collect();
    // The face's middle is at about (100 + 165) / 1280 = 0.21, then (850 + 165) / 1280 = 0.79.
    for (i, x) in xs.iter().enumerate() {
        let x = x.unwrap_or_else(|| panic!("no face at sample {i}: {xs:?}"));
        let want = if i < 4 { 0.21 } else { 0.79 };
        assert!((x - want).abs() < 0.06, "sample {i}: {x} not near {want}");
    }
    let framing = qassa_timeline::steady_framing(&samples);
    assert!(framing.focus_at(seconds(1.0)).0 < 0.3);
    assert!(framing.focus_at(seconds(3.0)).0 > 0.7);
}

#[test]
fn vertical_framing_keeps_the_face_in_the_picture() {
    let path = moving_face();
    let mut engine = Engine::default();
    let ids = engine.import(&[&path]).unwrap();
    let clip = engine.timeline().tracks[0].clips[0].id.clone();
    assert_eq!(ids.len(), 1);
    let vertical = Settings { width: 1080, height: 1920, ..engine.timeline().settings.clone() };

    // Filled but looking at the middle: the face is cut off both times.
    engine.execute(&Command::Reframe { settings: vertical.clone(), framing: vec![(clip.clone(), Some(Framing::centre()))] }).unwrap();
    let f = engine.render_frame(seconds(1.0), 270, 480).unwrap();
    assert_eq!((f.width, f.height), (270, 480));
    assert!(centre_is_green(&f));
    // Every pixel is picture: no black bars.
    assert!(f.data.as_chunks::<4>().0.iter().all(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30));

    // Following the face: it's in the middle both before and after it moves.
    let framing = FaceFinder::new().framing(&path, Time::ZERO, seconds(4.0), &mut |_| true).unwrap();
    engine.execute(&Command::Reframe { settings: vertical, framing: vec![(clip, Some(framing))] }).unwrap();
    assert!(!centre_is_green(&engine.render_frame(seconds(1.0), 270, 480).unwrap()));
    assert!(!centre_is_green(&engine.render_frame(seconds(3.5), 270, 480).unwrap()));
    save_shot(&engine.render_frame(seconds(1.0), 540, 960).unwrap(), "vertical-face-left");
    save_shot(&engine.render_frame(seconds(3.5), 540, 960).unwrap(), "vertical-face-right");
    engine.undo();
    engine.undo();
    save_shot(&engine.render_frame(seconds(3.5), 960, 540).unwrap(), "vertical-before");
}

fn save_shot(f: &qassa_media::RgbaFrame, name: &str) {
    let Ok(dir) = std::env::var("QASSA_SHOTS") else { return };
    let raw = std::env::temp_dir().join(format!("{name}.rgba"));
    std::fs::write(&raw, &f.data).unwrap();
    assert!(Proc::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
        .arg(format!("{}x{}", f.width, f.height))
        .arg("-i")
        .arg(&raw)
        .arg(PathBuf::from(dir).join(format!("{name}.png")))
        .status()
        .unwrap()
        .success());
}
