use sard_media::*;
use sard_timeline::{AssetKind, Time};
use std::path::PathBuf;
use std::process::Command;

/// Generates a 4 s 1080x1920 30 fps test clip with a frame counter and a tone.
fn test_clip() -> PathBuf {
    let dir = std::env::temp_dir().join("sard-media-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("count.mp4");
    if !path.exists() {
        let ok = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error",
                "-f", "lavfi", "-i", "testsrc2=size=1080x1920:rate=30:duration=4",
                "-f", "lavfi", "-i", "sine=frequency=440:duration=4",
                "-c:v", "libx264", "-g", "30", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&path)
            .status()
            .expect("ffmpeg must be installed to run media tests")
            .success();
        assert!(ok);
    }
    path
}

#[test]
fn probe_reads_a_phone_style_clip() {
    let info = probe(test_clip()).unwrap();
    assert_eq!(info.kind, AssetKind::Video);
    assert_eq!((info.width, info.height), (1080, 1920));
    assert!(info.has_audio);
    assert!((info.duration.as_seconds() - 4.0).abs() < 0.1, "{}", info.duration);
    assert_eq!(info.fps.unwrap().as_f64().round(), 30.0);
}

#[test]
fn frames_land_on_the_right_time_forward_and_after_seeking() {
    let mut dec = VideoDecoder::open(test_clip()).unwrap();
    let frame_len = 1.0 / 30.0;
    // Sequential playback.
    for i in 0..10 {
        let t = Time::from_seconds(i as f64 * frame_len + 0.001);
        let f = dec.frame_at(t, 540, 960).unwrap();
        assert!((f.time.as_seconds() - i as f64 * frame_len).abs() < 0.002, "frame {i} at {}", f.time);
        assert_eq!((f.width, f.height), (540, 960));
        assert_eq!(f.data.len(), 540 * 960 * 4);
    }
    // Jump far ahead, then back: both need a seek.
    for secs in [3.5, 0.5, 2.0] {
        let f = dec.frame_at(Time::from_seconds(secs + 0.001), 270, 480).unwrap();
        assert!((f.time.as_seconds() - secs).abs() < 0.04, "wanted {secs}, got {}", f.time);
    }
    // Past the end keeps the last frame.
    let f = dec.frame_at(Time::from_seconds(10.0), 270, 480).unwrap();
    assert!(f.time.as_seconds() > 3.9, "got {}", f.time);
}

#[test]
fn fit_keeps_aspect_and_even_sizes() {
    assert_eq!(fit(1080, 1920, 640, 640), (360, 640));
    assert_eq!(fit(1920, 1080, 640, 640), (640, 360));
    assert_eq!(fit(100, 100, 640, 640), (100, 100));
}

#[test]
fn decode_speed_report() {
    let mut dec = VideoDecoder::open(test_clip()).unwrap();
    let start = std::time::Instant::now();
    for i in 0..90 {
        dec.frame_at(Time::from_seconds(i as f64 / 30.0 + 0.001), 540, 960).unwrap();
    }
    let fps = 90.0 / start.elapsed().as_secs_f64();
    eprintln!("decode+scale 1080x1920 -> 540x960: {fps:.0} fps");
}
