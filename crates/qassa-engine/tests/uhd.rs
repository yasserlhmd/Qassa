//! 4K: a phone's 4K HEVC recording opens, previews at screen size quickly,
//! carries words and library items, and exports at 4K.

use qassa_engine::{export, Engine, ExportOptions};
use qassa_timeline::{Command, Overlay, Time};
use std::path::PathBuf;
use std::process::Command as Proc;
use std::time::Instant;

fn uhd_clip() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("uhd-hevc.mp4");
    if !path.exists() {
        let tmp = path.with_file_name(format!("part-{}-{:?}-uhd.mp4", std::process::id(), std::thread::current().id()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=3840x2160:rate=30:duration=1"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=1"])
            .args([
                "-c:v",
                "libx265",
                "-preset",
                "ultrafast",
                "-x265-params",
                "log-level=error",
                "-tag:v",
                "hvc1",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest"
            ])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn probe(path: &PathBuf, entry: &str) -> String {
    let o =
        Proc::new("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", entry, "-of", "default=nw=1:nk=1"]).arg(path).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

#[test]
fn a_4k_phone_video_previews_and_exports_at_4k() {
    let settings = qassa_timeline::Settings { width: 3840, height: 2160, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[uhd_clip()]).unwrap();
    let a = e.timeline().assets.values().next().unwrap().clone();
    assert_eq!((a.width, a.height), (3840, 2160));
    e.execute(&Command::AddOverlay {
        overlay: Overlay {
            id: "o".into(),
            item: "cta-follow".into(),
            file: "ctas/follow.svg".into(),
            x: 0.5,
            y: 0.8,
            size: 0.4,
            start: Time::ZERO,
            duration: Time::from_seconds(1.0),
            texts: Default::default(),
            full: false,
            fixed_colours: false,
            fields: vec![],
            animate: None,
        },
    })
    .unwrap();
    // The preview draws at screen size, not 4K.
    let first = e.render_frame(Time::from_seconds(0.1), 960, 540).unwrap();
    assert_eq!((first.width, first.height), (960, 540));
    let started = Instant::now();
    for i in 0..10 {
        e.render_frame(Time::from_seconds(0.2 + i as f64 / 30.0), 960, 540).unwrap();
    }
    let per_frame = started.elapsed().as_secs_f64() / 10.0;
    assert!(per_frame < 0.5, "a 4K preview frame took {per_frame:.2} s");
    // And the export is real 4K.
    let out = std::env::temp_dir().join("qassa-engine-tests").join("uhd-out.mp4");
    let _ = std::fs::remove_file(&out);
    export(e.timeline(), &out, ExportOptions::default(), |_| true).unwrap();
    assert_eq!(probe(&out, "stream=width,height"), "3840\n2160");
    assert_eq!(probe(&out, "stream=codec_name"), "h264");
}
