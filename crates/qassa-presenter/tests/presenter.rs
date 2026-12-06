//! The stand-in presenter, the helper program's protocol (with the helper's
//! own model-free mode), and the face check on real faces when the model is
//! at hand.

use qassa_presenter::backend::{FakePresenter, Helper, Presenter};
use qassa_presenter::faces::{self, Embedder, FaceMatch};
use qassa_presenter::protocol::{FaceAt, LipSyncJob, PhotoJob};
use qassa_presenter::PresenterError;
use qassa_timeline::Time;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn work(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("qassa-presenter-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn ffmpeg(args: &[&str]) {
    let ok = Command::new("ffmpeg").args(["-y", "-loglevel", "error"]).args(args).status().unwrap().success();
    assert!(ok, "ffmpeg {args:?}");
}

/// A 3 s grey clip and new words: quiet for 1 s, then a loud hum.
fn inputs(dir: &Path) -> (PathBuf, PathBuf) {
    let video = dir.join("talk.mp4");
    ffmpeg(&["-f", "lavfi", "-i", "color=c=gray:size=320x240:rate=30:duration=3", "-pix_fmt", "yuv420p", video.to_str().unwrap()]);
    let wav = dir.join("words.wav");
    let pcm: Vec<f32> = (0..32_000).map(|i| if i < 16_000 { 0.0 } else { 0.5 * (i as f32 * 0.2).sin() }).collect();
    qassa_clone::audio::write_wav(&wav, &pcm, 16_000).unwrap();
    (video, wav)
}

fn job(video: &Path, wav: &Path, out: &Path) -> LipSyncJob {
    LipSyncJob {
        id: "j1".into(),
        video: video.display().to_string(),
        from: 0.5,
        to: 2.5,
        audio: wav.display().to_string(),
        out: out.display().to_string(),
        width: 320,
        height: 240,
        faces: vec![FaceAt { t: 0.0, rect: Some([0.3, 0.2, 0.4, 0.5]) }],
    }
}

fn dark_pixels(path: &Path, t: f64) -> usize {
    let f = qassa_media::VideoDecoder::open(path).unwrap().frame_at(Time::from_seconds(t), 320, 240).unwrap();
    f.data.as_chunks::<4>().0.iter().filter(|p| p[0] < 120 && p[1] < 60).count()
}

#[test]
fn the_stand_in_draws_a_mouth_that_follows_the_new_words() {
    let dir = work("fake");
    let (video, wav) = inputs(&dir);
    let out = dir.join("lips.mp4");
    let mut stages = 0;
    FakePresenter
        .lip_sync(&job(&video, &wav, &out), &mut |_, _| {
            stages += 1;
            true
        })
        .unwrap();
    assert_eq!(stages, 60, "one step per picture");
    let a = qassa_media::asset_from_file("x", &out).unwrap();
    assert!((a.duration.as_seconds() - 2.0).abs() < 0.1, "{:?}", a.duration);
    assert_eq!((a.width, a.height, a.has_audio), (320, 240, false));
    assert!(dark_pixels(&out, 1.8) > dark_pixels(&out, 0.3) * 2, "open on the loud part");
    // The same every time.
    let again = dir.join("again.mp4");
    FakePresenter.lip_sync(&job(&video, &wav, &again), &mut |_, _| true).unwrap();
    assert_eq!(dark_pixels(&out, 1.8), dark_pixels(&again, 1.8));
    // Stopped: no file left.
    let stopped = dir.join("stopped.mp4");
    assert!(matches!(FakePresenter.lip_sync(&job(&video, &wav, &stopped), &mut |_, _| false), Err(PresenterError::Cancelled)));
    assert!(!stopped.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_stand_in_makes_a_photo_talk_as_long_as_the_words() {
    let dir = work("photo");
    let (_, wav) = inputs(&dir);
    let png = dir.join("me.png");
    ffmpeg(&["-f", "lavfi", "-i", "color=c=gray:size=320x240", "-frames:v", "1", png.to_str().unwrap()]);
    let out = dir.join("talking.mp4");
    let job = PhotoJob {
        id: "p1".into(),
        image: png.display().to_string(),
        audio: wav.display().to_string(),
        out: out.display().to_string(),
        fps: 30,
        width: 320,
        height: 240,
        face: None,
    };
    FakePresenter.photo(&job, &mut |_, _| true).unwrap();
    let a = qassa_media::asset_from_file("x", &out).unwrap();
    assert!((a.duration.as_seconds() - 2.0).abs() < 0.1, "{:?}", a.duration);
    let _ = std::fs::remove_dir_all(dir);
}

fn have(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok_and(|o| o.status.success())
}

/// The helper as the pack installs it, in its model-free mode: the real
/// protocol over a real process.
#[test]
fn the_helper_speaks_the_protocol() {
    if !have("python3") {
        eprintln!("no python3: skipped");
        return;
    }
    let dir = work("helper");
    let (video, wav) = inputs(&dir);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("helper/helper.py");
    let log = dir.join("helper.log");
    let mut h = Helper::start(Path::new("python3"), &script, &["--fake".into()], &log, Duration::from_secs(30)).unwrap();
    assert_eq!(h.device, "fake");
    assert!(h.modes.iter().any(|m| m == "lipSync"));
    let out = dir.join("lips.mp4");
    let mut seen = Vec::new();
    let mut j = job(&video, &wav, &out);
    j.id = "j1".into();
    h.lip_sync(&j, &mut |stage, p| {
        seen.push((stage.to_owned(), p));
        true
    })
    .unwrap();
    assert!(seen.iter().any(|(s, _)| s == "frames") && seen.iter().any(|(s, p)| s == "write" && *p == 1.0), "{seen:?}");
    let a = qassa_media::asset_from_file("x", &out).unwrap();
    assert!((a.duration.as_seconds() - 2.0).abs() < 0.15, "{:?}", a.duration);
    // Cancelled at the first step: the helper says so and stays ready.
    let mut j2 = job(&video, &wav, &dir.join("cancelled.mp4"));
    j2.id = "j2".into();
    assert!(matches!(h.lip_sync(&j2, &mut |_, _| false), Err(PresenterError::Cancelled)));
    // A broken job is an error with the helper's code, and the helper goes on.
    let mut j3 = job(Path::new("/nowhere.mp4"), &wav, &dir.join("x.mp4"));
    j3.id = "j3".into();
    let e = h.lip_sync(&j3, &mut |_, _| true).unwrap_err();
    assert_eq!(e.code(), "failed", "{e}");
    let png = dir.join("me.png");
    ffmpeg(&["-f", "lavfi", "-i", "color=c=gray:size=320x240", "-frames:v", "1", png.to_str().unwrap()]);
    let photo = PhotoJob {
        id: "j4".into(),
        image: png.display().to_string(),
        audio: wav.display().to_string(),
        out: dir.join("photo.mp4").display().to_string(),
        fps: 25,
        width: 320,
        height: 240,
        face: None,
    };
    h.photo(&photo, &mut |_, _| true).unwrap();
    assert!(dir.join("photo.mp4").is_file());
    drop(h);
    let _ = std::fs::remove_dir_all(dir);
}

/// A helper that is not there, or that stops, is an error, never a hang.
#[test]
fn a_missing_or_broken_helper_is_an_error() {
    let dir = work("broken");
    let log = dir.join("log");
    let e = Helper::start(Path::new("/no/such/python"), Path::new("x.py"), &[], &log, Duration::from_secs(2)).err().unwrap();
    assert_eq!(e.code(), "noHelper");
    if have("python3") {
        let script = dir.join("quiet.py");
        std::fs::write(&script, "import sys\nprint('loading...')\nsys.exit(1)\n").unwrap();
        let e = Helper::start(Path::new("python3"), &script, &[], &log, Duration::from_secs(10)).err().unwrap();
        assert_eq!(e.code(), "noStart");
        let old = dir.join("old.py");
        std::fs::write(&old, "print('{\"v\":9,\"type\":\"ready\"}', flush=True)\nimport time\ntime.sleep(5)\n").unwrap();
        let e = Helper::start(Path::new("python3"), &old, &[], &log, Duration::from_secs(10)).err().unwrap();
        assert_eq!(e.code(), "version");
        // Python's own path settings never reach the helper (isolated mode).
        let env = dir.join("env.py");
        std::fs::write(&env, "import os, sys, json\nprint(json.dumps({'v':1,'type':'ready','version':'x','device':str('/nowhere/qassa' in sys.path),'modes':[]}), flush=True)\nsys.stdin.read()\n").unwrap();
        std::env::set_var("PYTHONPATH", "/nowhere/qassa");
        let h = Helper::start(Path::new("python3"), &env, &[], &log, Duration::from_secs(10)).unwrap();
        std::env::remove_var("PYTHONPATH");
        assert_eq!(h.device, "False");
        drop(h);
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A helper that hangs is stopped: a cancel it ignores, or a job it never
/// answers, ends with the helper stopped instead of a wait for ever.
#[test]
fn a_hung_helper_is_stopped() {
    if !have("python3") {
        eprintln!("no python3: skipped");
        return;
    }
    let dir = work("hung");
    let log = dir.join("log");
    let (video, wav) = inputs(&dir);
    let script = dir.join("hang.py");
    std::fs::write(&script, "import json, sys, time\nprint(json.dumps({'v':1,'type':'ready','version':'x','device':'cuda','modes':['lipSync']}), flush=True)\nwhile True:\n    time.sleep(1)\n").unwrap();
    // Cancelled: given a short grace, then stopped.
    let mut h = Helper::start(Path::new("python3"), &script, &[], &log, Duration::from_secs(10)).unwrap();
    h.grace = Duration::from_millis(500);
    let started = std::time::Instant::now();
    let r = h.lip_sync(&job(&video, &wav, &dir.join("a.mp4")), &mut |_, _| false);
    assert!(matches!(r, Err(PresenterError::Cancelled)), "{r:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!h.alive(), "a helper that ignored the cancel is never used again");
    assert!(h.lip_sync(&job(&video, &wav, &dir.join("b.mp4")), &mut |_, _| true).is_err());
    drop(h);
    // Silent: stopped after the stall time.
    let mut h = Helper::start(Path::new("python3"), &script, &[], &log, Duration::from_secs(10)).unwrap();
    h.stall = Duration::from_millis(600);
    let e = h.lip_sync(&job(&video, &wav, &dir.join("c.mp4")), &mut |_, _| true).unwrap_err();
    assert_eq!(e.code(), "stalled");
    assert!(!h.alive());
    let _ = std::fs::remove_dir_all(dir);
}

/// SFace on real faces, when its file is given (QASSA_SFACE_MODEL) with a
/// folder of OpenCV's sample photos (QASSA_FACE_PHOTOS: lena.jpg, messi5.jpg).
#[test]
fn sface_tells_two_people_apart() {
    let (Some(model), Some(photos)) = (std::env::var_os("QASSA_SFACE_MODEL"), std::env::var_os("QASSA_FACE_PHOTOS")) else {
        eprintln!("no face model: skipped");
        return;
    };
    let photos = PathBuf::from(photos);
    assert_eq!(faces::sha256_file(Path::new(&model)).unwrap(), faces::SFACE_SHA256);
    let mut sface = faces::SFace::load(Path::new(&model)).unwrap();
    let mut finder = qassa_engine::faces::FaceFinder::new();
    let dir = work("sface");
    let seen = |name: &str, filter: &str, sface: &mut faces::SFace, finder: &mut qassa_engine::faces::FaceFinder| {
        let clip = dir.join(format!("{name}.mp4"));
        ffmpeg(&[
            "-loop",
            "1",
            "-i",
            photos.join(format!("{name}.jpg")).to_str().unwrap(),
            "-t",
            "2",
            "-r",
            "10",
            "-vf",
            filter,
            "-pix_fmt",
            "yuv420p",
            clip.to_str().unwrap(),
        ]);
        faces::look(&clip, Time::ZERO, Time::from_seconds(2.0), 4, &mut |f| finder.face_boxes(f), sface, &mut |_| true).unwrap()
    };
    let lena = seen("lena", "scale=512:512", &mut sface, &mut finder);
    let prints = faces::take_prints(&lena).expect("one steady face");
    // The same person, darker, smaller and moved: the same.
    let lena2 = seen("lena", "scale=400:400,pad=640:480:150:40,eq=brightness=-0.08", &mut sface, &mut finder);
    // Someone else: not the same.
    let messi = seen("messi5", "scale=548:342", &mut sface, &mut finder);
    let score = |s: &[faces::Seen]| s.iter().filter_map(|x| x.print.as_ref()).map(|p| faces::cosine(p, &prints[0])).fold(f32::MIN, f32::max);
    eprintln!("same {:.3}  other {:.3}", score(&lena2), score(&messi));
    assert_eq!(faces::face_match(&prints, &lena2), FaceMatch::Same);
    assert_ne!(faces::face_match(&prints, &messi), FaceMatch::Same);
    assert_eq!(sface.name(), "sface");
    let _ = std::fs::remove_dir_all(dir);
}
