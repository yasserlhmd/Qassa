//! Choosing the H.264 encoder: graphics card first, x264 as the safe fallback.

use qassa_media::*;
use qassa_timeline::Time;
use std::path::PathBuf;

fn out(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-media-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// Writes `seconds` of a moving test picture and returns the file size.
fn write(path: &PathBuf, seconds: i64, quality: VideoQuality) -> (u64, VideoEncoder) {
    let (w, h) = (640u32, 360u32);
    let mut writer = Mp4Writer::create(path, w, h, (30, 1), 0, quality).unwrap();
    let used = writer.encoder();
    let mut data = vec![0u8; (w * h * 4) as usize];
    for i in 0..seconds * 30 {
        // Noise-like moving texture so the bit rate matters.
        for (p, px) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = ((p as i64 * 2_654_435_761 + i * 97) >> 7) as u8;
            px.copy_from_slice(&[v, v.wrapping_mul(3), v.wrapping_add(i as u8), 255]);
        }
        writer.write_video(&RgbaFrame { width: w, height: h, data: data.clone(), time: Time::ZERO }, i).unwrap();
    }
    writer.finish().unwrap();
    (std::fs::metadata(path).unwrap().len(), used)
}

#[test]
fn x264_always_passes_the_test_encode() {
    assert!(test_encode(VideoEncoder::X264));
}

#[test]
fn the_chosen_encoder_writes_a_playable_file() {
    let report = encoder_report();
    // Every hardware candidate tried either worked or the choice fell back.
    if report.tried.iter().all(|(_, ok)| !ok) && std::env::var("QASSA_ENCODER").is_err() {
        assert_eq!(report.chosen, VideoEncoder::X264);
    }
    let path = out("chosen.mp4");
    let (size, used) = write(&path, 1, VideoQuality::default());
    assert!(size > 1000);
    // Whatever wrote it, it decodes back to 30 pictures at the right size.
    let info = probe(&path).unwrap();
    assert_eq!((info.width, info.height), (640, 360));
    assert!((info.duration.as_seconds() - 1.0).abs() < 0.1, "{:?}", info.duration);
    assert!(used == report.chosen || used == VideoEncoder::X264);
}

#[test]
fn a_missing_graphics_encoder_is_not_used() {
    // No hardware encoder opens without its device; the test says so
    // instead of failing later in the middle of an export.
    for e in VideoEncoder::candidates() {
        if !test_encode(*e) {
            assert!(!encoder_report().tried.contains(&(*e, true)));
        }
    }
}

#[test]
fn a_bit_rate_gives_a_file_of_about_that_size() {
    let path = out("bitrate.mp4");
    let quality = VideoQuality { bitrate: Some(600_000), hardware: false, ..VideoQuality::default() };
    let (size, used) = write(&path, 3, quality);
    assert_eq!(used, VideoEncoder::X264);
    let expected = 600_000.0 * 3.0 / 8.0;
    assert!((size as f64) < expected * 1.5 && (size as f64) > expected * 0.5, "{size} bytes for {expected}");
}

#[test]
fn encoder_names_and_bit_rates() {
    assert_eq!(VideoEncoder::from_id("NVENC"), Some(VideoEncoder::Nvenc));
    assert_eq!(VideoEncoder::from_id("software"), Some(VideoEncoder::X264));
    assert_eq!(VideoEncoder::from_id("nope"), None);
    let q = VideoQuality::default();
    let hd = q.bits_per_second(1920, 1080, 30.0);
    assert!((7_000_000..9_000_000).contains(&hd), "{hd}");
    // Six CRF steps better is about twice the bits.
    let better = VideoQuality { crf: 14, ..q }.bits_per_second(1920, 1080, 30.0);
    assert!((better as f64 / hd as f64 - 2.0).abs() < 0.01);
}
