//! Export choices: another size, the sound alone, a GIF and a cover picture.
use qassa_engine::{export, export_audio, export_gif, export_still, Engine, ExportOptions};
use qassa_timeline::Time;
use std::path::PathBuf;
use std::process::Command as Proc;

fn clip_with_sound() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tone-red.mp4");
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=red:size=320x240:rate=30:duration=2"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn engine() -> Engine {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[clip_with_sound()]).unwrap();
    e
}

fn out(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests").join("outputs");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    let _ = std::fs::remove_file(&p);
    p
}

fn probe(path: &PathBuf, entry: &str) -> String {
    let o = Proc::new("ffprobe")
        .args(["-v", "error", "-show_entries", entry, "-of", "default=nw=1:nk=1"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

#[test]
fn video_at_another_size() {
    let e = engine();
    let path = out("big.mp4");
    export(e.timeline(), &path, ExportOptions { size: Some((640, 480)), ..Default::default() }, |_| true).unwrap();
    assert_eq!(probe(&path, "stream=width,height").lines().take(2).collect::<Vec<_>>(), ["640", "480"]);
}

#[test]
fn sound_alone() {
    let e = engine();
    let path = export_audio(e.timeline(), out("sound.mp3"), |_| true).unwrap();
    assert!(path.extension().unwrap() == "mp3" || path.extension().unwrap() == "m4a");
    let secs: f64 = probe(&path, "format=duration").parse().unwrap();
    assert!((secs - 2.0).abs() < 0.2, "{secs}");
    assert_eq!(probe(&path, "stream=codec_type"), "audio");
}

#[test]
fn a_short_gif_and_a_cover() {
    let e = engine();
    let gif = out("loop.gif");
    export_gif(e.timeline(), &gif, Time::from_seconds(0.5), 1.0, 160, 10, |_| true).unwrap();
    let bytes = std::fs::read(&gif).unwrap();
    assert_eq!(&bytes[..6], b"GIF89a");
    assert_eq!(u16::from_le_bytes([bytes[6], bytes[7]]), 160);
    let png = out("cover.png");
    export_still(e.timeline(), &png, Time::from_seconds(1.0)).unwrap();
    let bytes = std::fs::read(&png).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 320);
}

#[test]
fn a_cover_from_a_good_frame_with_big_words() {
    use qassa_engine::cover::CoverShape;
    let mut e = engine();
    let moments = e.cover_moments(3, &mut |_| true).unwrap();
    assert!(!moments.is_empty() && moments.len() <= 3);
    assert!(moments.windows(2).all(|w| w[0].score >= w[1].score));
    let tall = e.cover(moments[0].at, "3 tips", CoverShape::Tall, false, 0.25).unwrap();
    assert_eq!((tall.width, tall.height), (270, 480));
    let plain = e.cover(moments[0].at, "", CoverShape::Tall, false, 0.25).unwrap();
    assert_ne!(tall.data, plain.data, "the words are drawn");
    let png = out("cover-wide.png");
    e.save_cover(moments[0].at, "Bread at home", CoverShape::Wide, true, &png).unwrap();
    let bytes = std::fs::read(&png).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 1280);
    assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), 720);
}
