//! Files with more than one sound track (OBS) and sound on one side only.

use qassa_media::{asset_from_file, AudioDecoder};
use qassa_timeline::{AudioSetup, Ears, Id};
use std::path::PathBuf;
use std::process::Command;

/// A 3 s mkv with two sound tracks: track 1 is a 440 Hz tone on the left
/// side only (the right is silent); track 2 is a quieter tone in both ears.
fn obs_like() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-media-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("two-tracks-left-v1.mkv");
    if !path.exists() {
        let tmp = path.with_file_name(format!("part-{}-{:?}.mkv", std::process::id(), std::thread::current().id()));
        let ok = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error"])
            .args(["-f", "lavfi", "-i", "testsrc2=size=160x90:rate=10:duration=3"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=3:sample_rate=48000"])
            .args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=mono:d=3"])
            .args(["-f", "lavfi", "-i", "sine=frequency=880:duration=3:sample_rate=48000"])
            .args(["-filter_complex", "[1:a][2:a]join=inputs=2:channel_layout=stereo[l];[3:a]volume=0.25,aformat=channel_layouts=stereo[b]"])
            .args(["-map", "0:v", "-map", "[l]", "-map", "[b]", "-c:v", "libx264", "-c:a", "flac", "-shortest"])
            .arg(&tmp)
            .status()
            .expect("ffmpeg must be installed")
            .success();
        assert!(ok);
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

/// Loudness of each side over the first second.
fn sides(dec: &mut AudioDecoder) -> (f32, f32) {
    let mut buf = vec![0.0f32; 48_000 * 2];
    dec.read(0, &mut buf).unwrap();
    let rms = |side: usize| (buf.as_chunks::<2>().0.iter().map(|p| p[side] * p[side]).sum::<f32>() / 48_000.0).sqrt();
    (rms(0), rms(1))
}

#[test]
fn import_finds_the_tracks_and_the_lonely_side() {
    let asset = asset_from_file(Id::new("obs"), obs_like()).unwrap();
    assert_eq!(asset.audio.tracks, 2);
    assert_eq!(asset.audio.track, 0);
    assert_eq!(asset.audio.ears, Ears::Left, "the right side is silent, so the left plays in both ears");
}

#[test]
fn the_left_side_plays_in_both_ears() {
    let path = obs_like();
    let (l, r) = sides(&mut AudioDecoder::open(&path, 48_000).unwrap());
    assert!(l > 0.05 && r < 0.001, "as recorded: left {l}, right {r}");
    let mut fixed = AudioDecoder::open_with(&path, 48_000, AudioSetup { tracks: 2, track: 0, ears: Ears::Left }).unwrap();
    let (l2, r2) = sides(&mut fixed);
    assert!((l2 - l).abs() < 0.01 && (r2 - l).abs() < 0.01, "both ears: {l2} {r2}");
}

#[test]
fn the_second_track_can_be_picked() {
    let path = obs_like();
    let mut second = AudioDecoder::open_with(&path, 48_000, AudioSetup { tracks: 2, track: 1, ears: Ears::Both }).unwrap();
    let (l, r) = sides(&mut second);
    // The quieter tone, the same in both ears: not the first track.
    let (first, _) = sides(&mut AudioDecoder::open(&path, 48_000).unwrap());
    assert!(l > 0.005 && (l - r).abs() < 0.001 && l < first * 0.5, "second track: {l} {r}, first {first}");
    assert!(AudioDecoder::open_with(&path, 48_000, AudioSetup { tracks: 2, track: 2, ears: Ears::Both }).is_err());
}
