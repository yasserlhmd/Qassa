use qassa_media::*;
use qassa_timeline::{AssetKind, Time};
use std::path::PathBuf;
use std::process::Command;

/// Generates a 4 s 1080x1920 30 fps test clip with a frame counter and a tone.
fn test_clip() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-media-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("count.mp4");
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        let ok = Command::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1080x1920:rate=30:duration=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=4",
                "-c:v",
                "libx264",
                "-g",
                "30",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&tmp)
            .status()
            .expect("ffmpeg must be installed to run media tests")
            .success();
        assert!(ok);
        std::fs::rename(&tmp, &path).unwrap();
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

/// Estimates the frequency of a stereo buffer's left channel from zero crossings.
fn frequency(samples: &[f32], rate: u32) -> f64 {
    let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
    let crossings = left.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    crossings as f64 * rate as f64 / left.len() as f64
}

#[test]
fn audio_decodes_in_sequence_and_after_seeking() {
    let rate = 48_000;
    let mut dec = AudioDecoder::open(test_clip(), rate).unwrap();
    let mut buf = vec![0.0f32; 4800 * 2]; // 100 ms
    let mut pos = 0;
    for _ in 0..10 {
        dec.read(pos, &mut buf).unwrap();
        pos += 4800;
    }
    // A 440 Hz tone, at the right pitch, from both channels.
    assert!((frequency(&buf, rate) - 440.0).abs() < 15.0, "{}", frequency(&buf, rate));
    assert!(buf.iter().map(|s| s.abs()).fold(0.0, f32::max) > 0.05);
    assert_eq!(buf[100], buf[101], "mono source is copied to both channels");
    // Jump back and forward.
    for secs in [0.5, 3.0, 1.0] {
        dec.read((secs * rate as f64) as i64, &mut buf).unwrap();
        assert!((frequency(&buf, rate) - 440.0).abs() < 15.0);
    }
    // Past the end is silence.
    dec.read(10 * rate as i64, &mut buf).unwrap();
    assert!(buf.iter().all(|s| *s == 0.0));
}

#[test]
fn mp4_writer_round_trips() {
    let path = std::env::temp_dir().join("qassa-media-tests").join("written.mp4");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let (w, h, rate) = (360u32, 640u32, 48_000u32);
    let mut out = Mp4Writer::create(&path, w, h, (30, 1), rate, VideoQuality::default()).unwrap();
    for i in 0..60 {
        // Red first second, green second.
        let px: [u8; 4] = if i < 30 { [255, 0, 0, 255] } else { [0, 255, 0, 255] };
        let frame = RgbaFrame { width: w, height: h, data: px.repeat((w * h) as usize), time: Time::ZERO };
        out.write_video(&frame, i).unwrap();
        let samples: Vec<f32> = (0..1600)
            .flat_map(|n| {
                let t = (i * 1600 + n) as f32 / rate as f32;
                let s = (t * 440.0 * std::f32::consts::TAU).sin() * 0.5;
                [s, s]
            })
            .collect();
        out.write_audio(&samples).unwrap();
    }
    out.finish().unwrap();

    // Tagged as HD colour, with the index up front for quick starts online.
    let tags = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=color_space,color_primaries,color_transfer,color_range",
            "-of",
            "default=nw=1",
        ])
        .arg(&path)
        .output()
        .unwrap();
    let tags = String::from_utf8_lossy(&tags.stdout);
    for want in ["color_space=bt709", "color_primaries=bt709", "color_transfer=bt709", "color_range=tv"] {
        assert!(tags.contains(want), "{want} in {tags}");
    }
    let bytes = std::fs::read(&path).unwrap();
    let at = |tag: &[u8]| bytes.windows(4).position(|w| w == tag).unwrap();
    assert!(at(b"moov") < at(b"mdat"), "moov before mdat");

    let info = probe(&path).unwrap();
    assert_eq!((info.width, info.height), (w, h));
    assert!(info.has_audio);
    assert!((info.duration.as_seconds() - 2.0).abs() < 0.1, "{}", info.duration);
    let mut dec = VideoDecoder::open(&path).unwrap();
    let f = dec.frame_at(Time::from_seconds(1.5), w, h).unwrap();
    let p = &f.data[(320 * w as usize + 180) * 4..][..3];
    assert!(p[1] > 200 && p[0] < 60, "expected green, got {p:?}");
    let mut a = AudioDecoder::open(&path, rate).unwrap();
    let mut buf = vec![0.0; 9600];
    a.read(48_000, &mut buf).unwrap();
    assert!((frequency(&buf, rate) - 440.0).abs() < 15.0);
}

#[test]
fn thumbnails_and_waveform() {
    let times: Vec<Time> = (0..4).map(|i| Time::from_seconds(i as f64)).collect();
    let thumbs = thumbnails(test_clip(), &times, 64).unwrap();
    assert_eq!(thumbs.len(), 4);
    assert_eq!((thumbs[0].width, thumbs[0].height), (36, 64));
    assert!((thumbs[3].time.as_seconds() - 3.0).abs() < 0.05);

    let wave = waveform(test_clip(), 50).unwrap();
    assert!((wave.len() as i64 - 200).abs() <= 3, "4 s at 50 per second, got {}", wave.len());
    // The test tone is steady, so the outline is flat and not silent.
    let mid = &wave[20..180];
    assert!(mid.iter().all(|&p| p > 10), "{mid:?}");
    assert!(mid.iter().max().unwrap() - mid.iter().min().unwrap() < 20);
}

#[test]
fn graphics_card_decode_gives_the_same_pictures_or_falls_back() {
    // On a machine without a usable card this decodes in software; with one
    // the pictures must match what software decoding gives.
    let mut hw = VideoDecoder::open_with(test_clip(), true).unwrap();
    let mut sw = VideoDecoder::open_with(test_clip(), false).unwrap();
    assert_eq!(sw.hardware(), None);
    for secs in [0.0, 1.5, 3.2, 0.4] {
        let t = Time::from_seconds(secs);
        let a = hw.frame_at(t, 270, 480).unwrap();
        let b = sw.frame_at(t, 270, 480).unwrap();
        assert_eq!(a.time, b.time, "{secs}");
        let diff = a.data.iter().zip(&b.data).map(|(x, y)| (*x as i32 - *y as i32).abs()).sum::<i32>() as f64 / a.data.len() as f64;
        assert!(diff < 3.0, "mean difference {diff} at {secs}s with {:?}", hw.hardware());
    }
}

/// A browser recording (MediaRecorder WebM, written as a stream) has no
/// length in its header and no sound: its length comes from its packets.
#[test]
fn a_silent_recording_without_a_length_in_its_header_still_has_one() {
    let dir = std::env::temp_dir().join("qassa-media-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("streamed-{}.webm", std::process::id()));
    let out = Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x240:rate=30:duration=3",
            "-c:v",
            "libvpx",
            "-deadline",
            "realtime",
            "-f",
            "webm",
            "pipe:1",
        ])
        .output()
        .expect("ffmpeg must be installed to run media tests");
    assert!(out.status.success());
    std::fs::write(&path, out.stdout).unwrap();
    let info = probe(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(info.kind, AssetKind::Video);
    assert!(!info.has_audio);
    assert_eq!((info.width, info.height), (320, 240));
    assert!((info.duration.as_seconds() - 3.0).abs() < 0.1, "{}", info.duration);
}
