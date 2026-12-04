//! Runs the real model. It is downloaded once into the system's temporary
//! folder (or taken from QASSA_MATTE_MODEL); without a network the test says
//! so and passes.
use qassa_matte::{download_model, mask_path, prepare, set_cache_dir, MaskTrack, Matter, RVM_MOBILENET};
use std::path::PathBuf;
use std::process::Command;

fn model() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("QASSA_MATTE_MODEL") {
        return Some(p.into());
    }
    let dir = std::env::temp_dir().join("qassa-matte-model");
    match download_model(&RVM_MOBILENET, RVM_MOBILENET.url, &dir, &mut |_, _| true) {
        Ok(p) => Some(p),
        Err(e) => {
            eprintln!("skipping: no model ({e})");
            None
        }
    }
}

/// A football photo (OpenCV's samples): one player in front of grass and a crowd.
fn player_video() -> Option<PathBuf> {
    let dir = std::env::temp_dir().join("qassa-matte-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let jpg = dir.join("messi5.jpg");
    if !jpg.exists() {
        let ok = Command::new("curl")
            .args(["-sSfL", "-o"])
            .arg(&jpg)
            .arg("https://raw.githubusercontent.com/opencv/opencv/4.x/samples/data/messi5.jpg")
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            eprintln!("skipping: no test photo");
            return None;
        }
    }
    let mp4 = dir.join("player.mp4");
    if !mp4.exists() {
        assert!(Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-loop", "1", "-i"])
            .arg(&jpg)
            .args(["-t", "1", "-r", "10", "-vf", "scale=548:342,format=yuv420p", "-c:v", "libx264"])
            .arg(&mp4)
            .status()
            .unwrap()
            .success());
    }
    Some(mp4)
}

#[test]
fn model_sizes_are_multiples_of_16_with_the_long_side_256() {
    assert_eq!(Matter::size_for(1920, 1080), (256, 144));
    assert_eq!(Matter::size_for(1080, 1920), (144, 256));
    assert_eq!(Matter::size_for(100, 100), (96, 96));
}

#[test]
fn the_player_is_found_and_the_grass_is_not() {
    let (Some(model), Some(video)) = (model(), player_video()) else { return };
    set_cache_dir(std::env::temp_dir().join("qassa-matte-tests").join("cache"));
    let asset = qassa_media::asset_from_file("a", &video).unwrap();
    let _ = std::fs::remove_file(mask_path(&asset));
    let mut seen = Vec::new();
    let path = prepare(&asset, &model, &mut |p| {
        seen.push(p);
        true
    })
    .unwrap();
    assert!(seen.last().is_some_and(|p| (*p - 1.0).abs() < 1e-3), "progress reaches the end");
    let mut track = MaskTrack::open(&path).unwrap();
    assert!(track.len() >= 9 && track.len() <= 11, "{} frames", track.len());
    let mask = track.mask_at(qassa_timeline::Time::from_seconds(0.55)).unwrap().clone();
    if let Ok(dir) = std::env::var("QASSA_SHOTS") {
        let raw = std::env::temp_dir().join("mask.gray");
        std::fs::write(&raw, &mask.alpha).unwrap();
        Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "gray", "-s"])
            .arg(format!("{}x{}", mask.width, mask.height))
            .arg("-i")
            .arg(&raw)
            .arg(PathBuf::from(dir).join("mask-player.png"))
            .status()
            .unwrap();
    }
    let torso = mask.sample(0.44, 0.45);
    let shorts = mask.sample(0.53, 0.7);
    let grass = mask.sample(0.08, 0.92);
    let sky = mask.sample(0.9, 0.08);
    assert!(torso > 0.8 && shorts > 0.8, "player: torso {torso}, shorts {shorts}");
    assert!(grass < 0.2 && sky < 0.3, "background: grass {grass}, top corner {sky}");
    // Asking again does not run the model again.
    let again = prepare(&asset, &model, &mut |_| panic!("already made")).unwrap();
    assert_eq!(again, path);
}
