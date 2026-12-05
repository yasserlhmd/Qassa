//! v1.5: cut on the beat.

use qassa_engine::Engine;
use qassa_timeline::{Asset, AssetKind, Clip, Op, Time, Timeline, Track, TrackKind};
use std::path::PathBuf;
use std::process::Command as Proc;

/// A click every half second (120 bpm), the first at 0.25 s.
fn click_track() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("clicks-120.wav");
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-clicks-120.wav", std::process::id()));
        let filter = "aevalsrc=0.8*sin(2*PI*900*t)*exp(-80*mod(t+0.25\\,0.5))+0.01*sin(2*PI*50*t):s=44100:d=10";
        assert!(Proc::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", filter]).arg(&tmp).status().unwrap().success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn asset(id: &str, kind: AssetKind, path: String, seconds: f64) -> Asset {
    Asset {
        id: id.into(),
        kind,
        path,
        duration: Time::from_seconds(seconds),
        width: 64,
        height: 64,
        has_audio: kind == AssetKind::Audio,
        audio: Default::default(),
    }
}

#[test]
fn cuts_move_onto_the_beat_and_undo_takes_them_back() {
    let s = Time::from_seconds;
    let face = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/face.png").to_string_lossy().into_owned();
    let mut ops = vec![
        Op::AddAsset { asset: asset("music", AssetKind::Audio, click_track().to_string_lossy().into_owned(), 10.0) },
        Op::AddAsset { asset: asset("pic", AssetKind::Image, face, 0.0) },
        Op::AddTrack { index: 0, track: Track::new("v1", TrackKind::Video) },
        Op::AddTrack { index: 1, track: Track::new("a1", TrackKind::Audio) },
        Op::InsertClip { track: "a1".into(), clip: Clip::new("m", "music", s(0.0), s(0.0), s(10.0)) },
    ];
    let mut at = 0.0;
    for (i, len) in [1.2, 2.3, 0.7].into_iter().enumerate() {
        ops.push(Op::InsertClip { track: "v1".into(), clip: Clip::new(qassa_timeline::Id::new(format!("c{i}")), "pic", s(at), s(0.0), s(len)) });
        at += len;
    }
    let mut ed = qassa_timeline::Editor::new(Timeline::default());
    ed.apply("setup", ops).unwrap();
    let mut engine = Engine::new(ed.timeline().clone());
    let before = engine.timeline().clone();

    let done = engine.cut_to_beats().unwrap();
    assert!((done.bpm - 120.0).abs() < 1.5, "{done:?}");
    assert_eq!(done.clips, 3);
    let clips = &engine.timeline().tracks[0].clips;
    let ends: Vec<f64> = clips.iter().map(|c| c.end().as_seconds()).collect();
    for (got, want) in ends.iter().zip([1.25, 3.75, 4.25]) {
        assert!((got - want).abs() < 0.03, "ends {ends:?}");
    }
    // End to end, no gaps.
    assert!(clips.windows(2).all(|w| w[0].end() == w[1].start));

    assert!(engine.undo());
    assert_eq!(engine.timeline(), &before);
}

#[test]
fn asks_for_music_first() {
    let mut engine = Engine::new(Timeline::default());
    let err = engine.cut_to_beats().unwrap_err().to_string();
    assert!(err.contains("music"), "{err}");
}
