//! Podcast cameras: lined up by their sound, cut to whoever is talking.

use qassa_engine::Engine;
use qassa_timeline::{Time, TrackKind};
use std::path::PathBuf;
use std::process::Command as Proc;

/// A camera of a made-up talk of 16 s: person A talks 0–6 s and 12–16 s,
/// person B 6–12 s. Each camera hears its own person loud and the other
/// quietly. The camera started recording `late` seconds into the talk.
fn camera(name: &str, colour: &str, own_first: bool, late: f64) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.mp4"));
    if !path.exists() {
        let tmp = path.with_file_name(format!("part-{}-{:?}-{name}.mp4", std::process::id(), std::thread::current().id()));
        let (a, b) = if own_first { (0.5, 0.06) } else { (0.06, 0.5) };
        // Bursts of sound like words, with small pauses.
        let t = format!("(t+{late})");
        let words = format!("gt(sin(2*PI*1.7*{t})+0.6*sin(2*PI*0.43*{t}),-0.4)");
        let expr = format!("({a}*(lt({t},6)+gte({t},12))+{b}*between({t},6,12))*{words}*sin(2*PI*220*{t})");
        let secs = 16.0 - late;
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &format!("color=c={colour}:size=320x180:rate=30:duration={secs}")])
            .args(["-f", "lavfi", "-i", &format!("aevalsrc='{expr}':s=48000:d={secs}")])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

#[test]
fn cuts_to_whoever_is_talking_with_the_sound_lined_up() {
    let settings = qassa_timeline::Settings { width: 320, height: 180, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[camera("cam-a", "red", true, 0.0)]).unwrap();
    // The second camera on top, dropped at 0 although it started 1.5 s late.
    e.add_on_top(camera("cam-b", "blue", false, 1.5), Time::ZERO).unwrap();
    let b_track = e.timeline().tracks[0].id.clone();
    let plan = qassa_engine::cameras::plan_cameras(e.timeline(), e.editor().revision(), None).unwrap();
    assert!((plan.cameras[1].start.as_seconds() - 1.5).abs() < 0.05, "lined up at {}", plan.cameras[1].start.as_seconds());
    let cut = e.switch_cameras(&plan).unwrap();
    assert_eq!(cut.cameras, 2);
    let tl = e.timeline();
    assert!(tl.track_index(&b_track).is_none(), "the second camera's track went");
    let pictures: Vec<_> = tl.tracks.iter().filter(|t| t.kind == TrackKind::Video).collect();
    assert_eq!(pictures.len(), 1);
    let shots = &pictures[0].clips;
    let names: Vec<&str> = shots.iter().map(|c| if tl.assets[&c.asset].path.ends_with("cam-a.mp4") { "a" } else { "b" }).collect();
    assert_eq!(names, vec!["a", "b", "a"], "{shots:#?}");
    let starts: Vec<f64> = shots.iter().map(|c| c.start.as_seconds()).collect();
    assert!((starts[1] - 6.0).abs() < 0.8 && (starts[2] - 12.0).abs() < 0.8, "{starts:?}");
    assert!(shots.iter().all(|c| c.volume == 0.0 && c.layout.is_none()));
    // B's shot shows B's recording at the same moment of the talk.
    let b = &shots[1];
    assert!(((b.source_in - (b.start - Time::from_seconds(1.5))).as_seconds()).abs() < 0.05);
    // Both sounds, whole, on their own tracks.
    let sounds: Vec<_> = tl.tracks.iter().filter(|t| t.kind == TrackKind::Audio).collect();
    assert_eq!(sounds.len(), 2);
    assert!((sounds[1].clips[0].start.as_seconds() - 1.5).abs() < 0.05);
    // One undo brings it all back.
    assert!(e.undo());
    assert!(e.timeline().track_index(&b_track).is_some());
}

#[test]
fn a_camera_that_started_late_leaves_no_black_gap() {
    let settings = qassa_timeline::Settings { width: 320, height: 180, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[camera("cam-a", "red", true, 0.0)]).unwrap();
    // B started 7 s in, a second after B begins talking.
    e.add_on_top(camera("cam-b-late7", "blue", false, 7.0), Time::ZERO).unwrap();
    let plan = qassa_engine::cameras::plan_cameras(e.timeline(), e.editor().revision(), None).unwrap();
    // (Where it lines up doesn't matter here: wherever B can't show, A does.)
    assert!(plan.cameras[1].start.as_seconds() > 5.0, "lined up at {}", plan.cameras[1].start.as_seconds());
    e.switch_cameras(&plan).unwrap();
    let tl = e.timeline();
    let shots = &tl.tracks.iter().find(|t| t.kind == TrackKind::Video).unwrap().clips;
    // Shot after shot, from the start to the end, with nothing missing.
    assert!(shots[0].start.as_seconds().abs() < 0.01, "{shots:#?}");
    for w in shots.windows(2) {
        assert!((w[1].start - w[0].end()).as_seconds().abs() < 0.01, "a gap: {shots:#?}");
    }
    assert!((shots.last().unwrap().end().as_seconds() - 16.0).abs() < 0.1);
    assert!(shots.iter().all(|c| c.source_in >= Time::ZERO));
}
