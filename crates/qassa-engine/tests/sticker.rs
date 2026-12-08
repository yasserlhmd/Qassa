//! A sticker drawn on a blue clip, moved and taken off.
use qassa_engine::Engine;
use qassa_timeline::{Command, Id, Sticker, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn blue() -> PathBuf {
    still("blue")
}

fn still(colour: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{colour}-still.mp4"));
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &format!("color=c={colour}:size=320x240:rate=30:duration=4")])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn at(f: &qassa_media::RgbaFrame, x: f32, y: f32) -> [u8; 3] {
    let i = (((y * f.height as f32) as u32 * f.width + (x * f.width as f32) as u32) * 4) as usize;
    [f.data[i], f.data[i + 1], f.data[i + 2]]
}

#[test]
fn a_sticker_is_drawn_where_it_is_put_and_pops_in_before_its_start() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    engine.import(&[blue()]).unwrap();
    // A red heart in the middle from 1 s to 3 s.
    let heart = Sticker {
        id: Id("h".into()),
        emoji: "2764".into(),
        x: 0.5,
        y: 0.5,
        size: 0.5,
        start: Time::from_seconds(1.0),
        duration: Time::from_seconds(2.0),
        animate: None,
        pin: Default::default(),
        colour: None,
    };
    engine.execute(&Command::AddSticker { sticker: heart.clone() }).unwrap();
    let frame = |e: &mut Engine, s: f64| e.render_frame(Time::from_seconds(s), 320, 240).unwrap();
    let on = at(&frame(&mut engine, 1.0), 0.5, 0.5);
    assert!(on[0] > 180 && on[2] < 120, "red heart on the frame it was placed on: {on:?}");
    let before = at(&frame(&mut engine, 0.5), 0.5, 0.5);
    assert!(before[2] > 180, "only blue before: {before:?}");
    let after = at(&frame(&mut engine, 3.2), 0.5, 0.5);
    assert!(after[2] > 180, "gone after: {after:?}");
    // Moved to the left: the middle is blue again, the left is red.
    engine.execute(&Command::EditSticker { sticker: Sticker { x: 0.2, size: 0.3, ..heart } }).unwrap();
    let f = frame(&mut engine, 2.0);
    assert!(at(&f, 0.5, 0.5)[2] > 180 && at(&f, 0.2, 0.5)[0] > 180);
    engine.execute(&Command::RemoveSticker { id: Id("h".into()) }).unwrap();
    assert!(at(&frame(&mut engine, 2.0), 0.2, 0.5)[2] > 180);
}

#[test]
fn made_music_goes_under_the_whole_video_and_another_take_replaces_it() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    engine.import(&[blue()]).unwrap();
    let len = engine.length();
    assert_eq!(len, Time::from_seconds(4.0));
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    let write = |name: &str, seed: u64| {
        let p = dir.join(name);
        std::fs::write(&p, qassa_music::wav(&qassa_music::compose(qassa_music::Mood::Calm, 4.0, seed, 48_000), 48_000)).unwrap();
        p
    };
    engine.add_music(write("qassa-music-calm-1-4000.wav", 1)).unwrap();
    assert_eq!(engine.editor().undo_label(), Some("Add music"));
    let music = |e: &Engine| e.timeline().tracks.iter().find(|t| t.name == "Music").cloned().unwrap();
    let m = music(&engine);
    assert!(m.duck, "quieter while someone talks");
    assert_eq!(m.clips.len(), 1);
    assert!((m.clips[0].duration.as_seconds() - 4.0).abs() < 0.05, "as long as the video");
    engine.add_music(write("qassa-music-calm-2-4000.wav", 2)).unwrap();
    assert_eq!(engine.timeline().tracks.iter().filter(|t| t.name == "Music").count(), 1);
    assert_eq!(music(&engine).clips.len(), 1, "another take replaces the first");
    assert!(engine.undo());
    assert!(engine.timeline().assets.values().any(|a| a.path.ends_with("calm-1-4000.wav")));
}

#[test]
fn sound_effects_land_on_cuts_and_titles_in_one_undo_step() {
    use qassa_music::sfx::{effect, Effect};
    let mut engine = Engine::new(Default::default());
    engine.import(&[blue(), still("red")]).unwrap();
    let title = qassa_timeline::Title {
        id: "t1".into(),
        text: "Hello".into(),
        start: Time::from_seconds(0.2),
        duration: Time::from_seconds(1.0),
        look: Default::default(),
        motion: Default::default(),
        pin: Default::default(),
    };
    engine.execute(&Command::AddTitle { title }).unwrap();
    let spots = engine.timeline().sound_effect_spots();
    let names: Vec<&str> = spots.iter().map(|s| s.0).collect();
    assert_eq!(names, ["pop", "whoosh"], "{spots:?}");
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    let placed: Vec<(PathBuf, Time)> = spots
        .iter()
        .map(|(name, at)| {
            let e = Effect::ALL.into_iter().find(|e| e.name() == *name).unwrap();
            let p = dir.join(format!("sfx-{name}.wav"));
            std::fs::write(&p, qassa_music::wav(&effect(e, 48_000), 48_000)).unwrap();
            (p, *at - Time::from_seconds(e.hit() as f64))
        })
        .collect();
    let depth = engine.editor().undo_depth();
    assert_eq!(engine.add_sound_effects(&placed).unwrap(), 2);
    assert_eq!(engine.editor().undo_depth(), depth + 1);
    let track = engine.timeline().tracks.iter().find(|t| t.name == "Sound effects").unwrap();
    assert_eq!(track.clips.len(), 2);
    // The same spots again would overlap: nothing is added, no undo step.
    assert_eq!(engine.add_sound_effects(&placed).unwrap(), 0);
    assert_eq!(engine.editor().undo_depth(), depth + 1);
    assert!(engine.undo());
    assert!(engine.timeline().tracks.iter().all(|t| t.name != "Sound effects" || t.clips.is_empty()));
}
