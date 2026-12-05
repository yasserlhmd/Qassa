//! Crop, turn and mirror: a red-left, blue-right clip.
use qassa_engine::Engine;
use qassa_timeline::{Command, Picture, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn halves() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("red-blue.mp4");
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        assert!(Proc::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:size=160x240:rate=30:duration=2",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:size=160x240:rate=30:duration=2"
            ])
            .args(["-filter_complex", "[0][1]hstack", "-c:v", "libx264", "-pix_fmt", "yuv420p"])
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
const RED: fn([u8; 3]) -> bool = |p| p[0] > 180 && p[2] < 90;
const BLUE: fn([u8; 3]) -> bool = |p| p[2] > 180 && p[0] < 90;
const BLACK: fn([u8; 3]) -> bool = |p| p.iter().all(|c| *c < 30);

#[test]
fn crop_turn_and_mirror_change_the_picture_and_undo() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    engine.import(&[halves()]).unwrap();
    let clip = engine.timeline().tracks[0].clips[0].id.clone();
    let frame = |e: &mut Engine| e.render_frame(Time::from_seconds(0.5), 320, 240).unwrap();
    let set = |e: &mut Engine, p: Picture| e.execute(&Command::SetPicture { clips: vec![clip.clone()], picture: Some(p) }).unwrap();
    let f = frame(&mut engine);
    assert!(RED(at(&f, 0.2, 0.5)) && BLUE(at(&f, 0.8, 0.5)));
    set(&mut engine, Picture { flip_x: true, ..Default::default() });
    let f = frame(&mut engine);
    assert!(BLUE(at(&f, 0.2, 0.5)) && RED(at(&f, 0.8, 0.5)), "mirrored");
    // A quarter turn: red on top, standing up, black at the sides.
    set(&mut engine, Picture { rotate: 90, ..Default::default() });
    let f = frame(&mut engine);
    assert!(
        RED(at(&f, 0.5, 0.2)) && BLUE(at(&f, 0.5, 0.8)) && BLACK(at(&f, 0.05, 0.5)),
        "{:?} {:?} {:?}",
        at(&f, 0.5, 0.2),
        at(&f, 0.5, 0.8),
        at(&f, 0.05, 0.5)
    );
    // Crop off the left half: only blue, filling the height.
    set(&mut engine, Picture { crop: [0.5, 0.0, 0.0, 0.0], ..Default::default() });
    let f = frame(&mut engine);
    assert!(BLUE(at(&f, 0.5, 0.5)) && BLUE(at(&f, 0.5, 0.05)) && BLACK(at(&f, 0.05, 0.5)));
    assert!(engine.undo() && engine.undo() && engine.undo());
    let f = frame(&mut engine);
    assert!(RED(at(&f, 0.2, 0.5)));
    assert!(engine.execute(&Command::SetPicture { clips: vec![clip], picture: Some(Picture { rotate: 45, ..Default::default() }) }).is_err());
}

#[test]
fn freeze_frame_holds_the_picture_and_pushes_the_rest_later() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    engine.import(&[halves()]).unwrap();
    let still = std::env::temp_dir().join("qassa-engine-tests").join("freeze.png");
    let s = Time::from_seconds;
    engine.freeze_frame(s(1.0), s(2.0), &still).unwrap();
    let clips = &engine.timeline().tracks[0].clips;
    assert_eq!(clips.len(), 3, "first part, still, rest");
    assert_eq!((clips[1].start, clips[1].duration), (s(1.0), s(2.0)));
    assert_eq!(clips[2].start, s(3.0));
    assert_eq!(engine.length(), s(4.0));
    let f = engine.render_frame(s(2.0), 320, 240).unwrap();
    assert!(RED(at(&f, 0.2, 0.5)) && BLUE(at(&f, 0.8, 0.5)), "the held frame shows");
    assert!(engine.undo());
    assert_eq!(engine.timeline().tracks[0].clips.len(), 1);
    assert_eq!(engine.length(), s(2.0));
}

#[test]
fn voice_overs_go_on_their_own_track_and_stack_when_they_overlap() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    engine.import(&[halves()]).unwrap();
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    let wav = dir.join("voice.wav");
    assert!(Proc::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "sine=f=220:duration=1"]).arg(&wav).status().unwrap().success());
    let s = Time::from_seconds;
    engine.add_voice_over(&wav, s(0.5)).unwrap();
    engine.add_voice_over(&wav, s(1.0)).unwrap();
    engine.add_voice_over(&wav, s(3.0)).unwrap();
    let names: Vec<_> = engine.timeline().tracks.iter().map(|t| (t.name.clone(), t.clips.len())).collect();
    assert_eq!(names[1..], [("Voice-over".to_string(), 2), ("Voice-over 2".to_string(), 1)]);
    // Text read by a copy of someone's voice is marked as AI in the same undo step.
    let mark = qassa_timeline::AiMade { kind: qassa_timeline::AiKind::ClonedVoice, voice: "Mona".into() };
    let clip = engine.add_spoken_text_marked(&wav, s(6.0), Some(mark.clone())).unwrap();
    let (ti, ci) = engine.timeline().find_clip(&clip).unwrap();
    let asset = engine.timeline().tracks[ti].clips[ci].asset.clone();
    assert_eq!(engine.timeline().ai_made.get(&asset), Some(&mark));
    assert!(engine.undo());
    assert!(engine.timeline().ai_made.is_empty());
}

#[test]
fn pictures_become_a_slideshow_with_motion_and_fades() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    let pic = |name: &str, colour: &str| {
        let p = dir.join(name);
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &format!("color=c={colour}:size=320x240"), "-frames:v", "1"])
            .arg(&p)
            .status()
            .unwrap()
            .success());
        p
    };
    let ids = engine.import(&[pic("a.png", "red"), pic("b.png", "green"), pic("c.png", "blue")]).unwrap();
    engine.import(&[halves()]).unwrap();
    let s = Time::from_seconds;
    assert_eq!(engine.length(), s(17.0));
    engine.make_slideshow(&ids, s(3.0)).unwrap();
    let clips = &engine.timeline().tracks[0].clips;
    assert_eq!(clips.iter().map(|c| (c.start, c.duration)).collect::<Vec<_>>(), [(s(0.0), s(3.0)), (s(3.0), s(3.0)), (s(6.0), s(3.0)), (s(9.0), s(2.0))]);
    assert!(clips[0].motion.is_some() && clips[0].transition.is_none() && clips[1].transition.is_some());
    assert_eq!(engine.length(), s(11.0));
    engine.render_frame(s(4.5), 320, 240).unwrap();
    assert!(engine.undo());
    assert_eq!(engine.length(), s(17.0));
}
