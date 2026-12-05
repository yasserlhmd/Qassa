//! v1.5: smooth preview copies for heavy footage.

use qassa_engine::{proxy, Engine};
use qassa_timeline::Time;
use std::path::PathBuf;
use std::process::Command as Proc;

fn clip(name: &str, size: &str, codec: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    if !path.exists() {
        let tmp = dir.join(format!("part-{}-{name}", std::process::id()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size={size}:rate=30:duration=2"))
            .args(["-pix_fmt", "yuv420p", "-c:v", codec, "-preset", "ultrafast"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

#[test]
fn a_big_video_gets_a_small_copy_that_the_preview_plays() {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    proxy::set_cache_dir(dir.join("proxies"));
    let path = clip("big-1440p.mp4", "2560x1440", "libx264");
    let mut engine = Engine::default();
    let ids = engine.import(&[&path]).unwrap();
    let asset = engine.timeline().assets.values().next().unwrap().clone();
    assert!(proxy::wanted(&asset));
    let _ = std::fs::remove_file(proxy::path(&asset));
    let before = engine.render_frame(Time::from_seconds(1.2), 320, 320).unwrap();

    let mut last = 0.0;
    let made = proxy::make(&asset, |p| {
        assert!(p >= last);
        last = p;
        true
    })
    .unwrap();
    assert_eq!(last, 1.0);
    let info = qassa_media::probe(&made).unwrap();
    assert_eq!((info.width, info.height), (1280, 720));
    assert!((info.duration.as_seconds() - 2.0).abs() < 0.1);
    assert!(!info.has_audio);
    assert_eq!(proxy::ready(&asset), Some(made));

    // The preview switches to the copy and looks the same.
    engine.proxy_made(&asset.id);
    let after = engine.render_frame(Time::from_seconds(1.2), 320, 320).unwrap();
    let diff = before.data.iter().zip(&after.data).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum::<i32>() as f64 / before.data.len() as f64;
    assert!(diff < 6.0, "mean difference {diff}");
    let _ = ids;
}

#[test]
fn small_h264_needs_no_copy_and_a_cancel_leaves_nothing() {
    let small = clip("small-360p.mp4", "640x360", "libx264");
    let engine = {
        let mut e = Engine::default();
        e.import(&[&small]).unwrap();
        e
    };
    let asset = engine.timeline().assets.values().next().unwrap().clone();
    assert!(!proxy::wanted(&asset));

    let big = clip("big-1440p-cancel.mp4", "2560x1440", "libx264");
    let mut e = Engine::default();
    e.import(&[&big]).unwrap();
    let asset = e.timeline().assets.values().next().unwrap().clone();
    let _ = std::fs::remove_file(proxy::path(&asset));
    assert!(matches!(proxy::make(&asset, |p| p < 0.2), Err(qassa_engine::EngineError::Cancelled)));
    assert!(proxy::ready(&asset).is_none());
}
