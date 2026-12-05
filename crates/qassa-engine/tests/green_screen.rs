//! v1.5: green screen. The screen goes, the person stays, and what was the
//! screen shows the track below (or the clip's backdrop).

use qassa_engine::Engine;
use qassa_timeline::{Backdrop, Clip, Command, GreenScreen, Op, Time, Timeline, Track, TrackKind};
use std::path::PathBuf;
use std::process::Command as Proc;

fn video(name: &str, input: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.mp4"));
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{name}.mp4", std::process::id()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", input])
            .args(["-t", "1", "-pix_fmt", "yuv420p", "-c:v", "libx264", "-qp", "0"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn px(f: &qassa_media::RgbaFrame, fx: f32, fy: f32) -> [u8; 3] {
    let (x, y) = ((fx * f.width as f32) as usize, (fy * f.height as f32) as usize);
    let i = (y * f.width as usize + x) * 4;
    [f.data[i], f.data[i + 1], f.data[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() < 24)
}

#[test]
fn the_screen_shows_the_track_below_or_the_backdrop() {
    // A green screen with an orange "person" in the middle, over a purple clip.
    let green = video("green-screen", "color=c=0x00b140:size=320x240:rate=10,drawbox=x=120:y=80:w=80:h=80:color=0xe07030:t=fill");
    let below = video("purple", "color=c=0x6a2ca0:size=320x240:rate=10");
    let s = Time::from_seconds;
    let a = qassa_media::asset_from_file(qassa_timeline::Id::new("g"), &green).unwrap();
    let b = qassa_media::asset_from_file(qassa_timeline::Id::new("p"), &below).unwrap();
    let mut ed =
        qassa_timeline::Editor::new(Timeline { settings: qassa_timeline::Settings { width: 320, height: 240, ..Default::default() }, ..Default::default() });
    ed.apply(
        "setup",
        vec![
            Op::AddAsset { asset: a },
            Op::AddAsset { asset: b },
            Op::AddTrack { index: 0, track: Track::new("top", TrackKind::Video) },
            Op::AddTrack { index: 1, track: Track::new("bottom", TrackKind::Video) },
            Op::InsertClip { track: "top".into(), clip: Clip::new("gc", "g", s(0.0), s(0.0), s(1.0)) },
            Op::InsertClip { track: "bottom".into(), clip: Clip::new("pc", "p", s(0.0), s(0.0), s(1.0)) },
        ],
    )
    .unwrap();
    let mut engine = Engine::new(ed.timeline().clone());
    let t = s(0.5);
    let before = engine.render_frame(t, 320, 240).unwrap();
    assert!(near(px(&before, 0.1, 0.1), [0, 177, 64]), "the screen shows at first: {:?}", px(&before, 0.1, 0.1));

    engine.execute(&Command::SetGreenScreen { clips: vec!["gc".into()], key: Some(GreenScreen::green()) }).unwrap();
    assert_eq!(engine.editor().undo_label(), Some("Green screen"));
    let keyed = engine.render_frame(t, 320, 240).unwrap();
    assert!(near(px(&keyed, 0.1, 0.1), [0x6a, 0x2c, 0xa0]), "the track below shows: {:?}", px(&keyed, 0.1, 0.1));
    assert!(near(px(&keyed, 0.5, 0.5), [0xe0, 0x70, 0x30]), "the person stays: {:?}", px(&keyed, 0.5, 0.5));

    // With a backdrop, the screen shows that instead.
    engine.execute(&Command::SetBackdrop { clips: vec!["gc".into()], backdrop: Some(Backdrop::Color { color: "#1fa2ff".into() }) }).unwrap();
    let over = engine.render_frame(t, 320, 240).unwrap();
    assert!(near(px(&over, 0.1, 0.1), [0x1f, 0xa2, 0xff]), "{:?}", px(&over, 0.1, 0.1));
    assert!(near(px(&over, 0.5, 0.5), [0xe0, 0x70, 0x30]));

    // Moving the keyed clip (motion) still lets the track below show.
    engine.execute(&Command::SetBackdrop { clips: vec!["gc".into()], backdrop: None }).unwrap();
    let zoom = qassa_timeline::Motion {
        keys: vec![
            qassa_timeline::MotionKey { scale: 1.2, ..qassa_timeline::MotionKey::at(Time::ZERO) },
            qassa_timeline::MotionKey { scale: 1.2, ..qassa_timeline::MotionKey::at(s(1.0)) },
        ],
    };
    engine.execute(&Command::SetMotion { clip: "gc".into(), motion: Some(zoom) }).unwrap();
    let moved = engine.render_frame(t, 320, 240).unwrap();
    assert!(near(px(&moved, 0.1, 0.1), [0x6a, 0x2c, 0xa0]), "{:?}", px(&moved, 0.1, 0.1));

    // Undo all the way: the screen is back.
    for _ in 0..4 {
        assert!(engine.undo());
    }
    assert!(engine.timeline().clip(&"gc".into()).unwrap().green_screen.is_none());
}
