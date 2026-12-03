use sard_engine::Engine;
use sard_timeline::{Command, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn clip(name: &str, color: &str, seconds: u32) -> PathBuf {
    let dir = std::env::temp_dir().join("sard-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.mp4"));
    if !path.exists() {
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("color=c={color}:size=1080x1920:rate=30:duration={seconds}"))
            .args(["-f", "lavfi", "-i", &format!("sine=duration={seconds}"), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&path)
            .status()
            .unwrap()
            .success());
    }
    path
}

fn pixel(f: &sard_media::RgbaFrame, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * f.width + x) * 4) as usize;
    f.data[i..i + 4].try_into().unwrap()
}

#[test]
fn import_appends_and_preview_shows_the_right_clip() {
    let mut engine = Engine::default();
    let ids = engine.import(&[clip("red", "red", 2), clip("blue", "blue", 2)]).unwrap();
    assert_eq!(ids.len(), 2);
    let tl = engine.timeline();
    assert_eq!(tl.tracks.len(), 1, "videos carry their own audio; got {:?}", tl.tracks.iter().map(|t| &t.name).collect::<Vec<_>>());
    assert!((tl.duration().as_seconds() - 4.0).abs() < 0.1);

    let red = engine.render_frame(Time::from_seconds(1.0), 270, 480).unwrap();
    assert_eq!((red.width, red.height), (270, 480));
    let p = pixel(&red, 135, 240);
    assert!(p[0] > 200 && p[2] < 60, "expected red, got {p:?}");
    let blue = engine.render_frame(Time::from_seconds(3.0), 270, 480).unwrap();
    let p = pixel(&blue, 135, 240);
    assert!(p[2] > 200 && p[0] < 60, "expected blue, got {p:?}");

    // Ripple-delete the red clip: blue now starts at 0.
    engine.execute(&Command::Delete { clips: vec![ids[0].clone()], ripple: true }).unwrap();
    let p = pixel(&engine.render_frame(Time::from_seconds(0.5), 270, 480).unwrap(), 135, 240);
    assert!(p[2] > 200, "expected blue after ripple delete, got {p:?}");
    assert!(engine.undo());
    let p = pixel(&engine.render_frame(Time::from_seconds(0.5), 270, 480).unwrap(), 135, 240);
    assert!(p[0] > 200, "expected red after undo, got {p:?}");
}

fn peak(buf: &[f32]) -> f32 {
    buf.iter().map(|s| s.abs()).fold(0.0, f32::max)
}

#[test]
fn audio_mix_follows_the_timeline() {
    let mut engine = Engine::default();
    let ids = engine.import(&[clip("red", "red", 2), clip("blue", "blue", 2)]).unwrap();
    let rate = 48_000;
    let mut mixer = sard_engine::AudioMixer::new(engine.timeline().clone(), rate);
    let mut buf = vec![0.0f32; 4800 * 2];
    mixer.mix(rate as i64, &mut buf); // 1.0 s: inside the first clip
    assert!(peak(&buf) > 0.05, "tone expected");
    mixer.mix(5 * rate as i64, &mut buf); // past the end
    assert_eq!(peak(&buf), 0.0);

    // Mid-buffer clip boundary at 2.0 s, then nothing after the first clip is deleted (no ripple).
    engine.execute(&Command::Delete { clips: vec![ids[1].clone()], ripple: false }).unwrap();
    mixer.set_timeline(engine.timeline().clone());
    mixer.mix(2 * rate as i64 - 2400, &mut buf);
    assert!(peak(&buf[..4000]) > 0.05, "first clip still sounds");
    assert_eq!(peak(&buf[5000..]), 0.0, "deleted clip is silent");
}

#[test]
fn export_writes_the_edited_timeline() {
    let mut engine = Engine::default();
    let ids = engine.import(&[clip("red", "red", 2), clip("blue", "blue", 2)]).unwrap();
    // Cut the red clip to 1 s: the export should be 3 s, blue from 1 s on.
    engine
        .execute(&Command::Trim { clip: ids[0].clone(), edge: sard_timeline::Edge::End, to: Time::from_seconds(1.0) })
        .unwrap();
    let mut tl = engine.timeline().clone();
    tl.settings.width = 270;
    tl.settings.height = 480;
    // Close the 1 s gap the trim left.
    let blue = tl.tracks[0].clips[1].clone();
    let mut ed = sard_timeline::Editor::new(tl);
    ed.execute(&Command::Move { clip: blue.id.clone(), track: ed.timeline().tracks[0].id.clone(), start: Time::from_seconds(1.0) }).unwrap();

    let path = std::env::temp_dir().join("sard-engine-tests").join("export.mp4");
    let mut last = 0.0;
    sard_engine::export(ed.timeline(), &path, Default::default(), |p| {
        last = p;
        true
    })
    .unwrap();
    assert_eq!(last, 1.0);
    let info = sard_media::probe(&path).unwrap();
    assert_eq!((info.width, info.height), (270, 480));
    assert!((info.duration.as_seconds() - 3.0).abs() < 0.1, "{}", info.duration);
    assert!(info.has_audio);
    let mut dec = sard_media::VideoDecoder::open(&path).unwrap();
    let p = pixel(&dec.frame_at(Time::from_seconds(0.5), 270, 480).unwrap(), 135, 240);
    assert!(p[0] > 200 && p[2] < 60, "red first, got {p:?}");
    let p = pixel(&dec.frame_at(Time::from_seconds(2.0), 270, 480).unwrap(), 135, 240);
    assert!(p[2] > 200 && p[0] < 60, "then blue, got {p:?}");

    // Cancelling removes the partial file.
    let err = sard_engine::export(ed.timeline(), &path, Default::default(), |p| p < 0.5).unwrap_err();
    assert!(matches!(err, sard_engine::ExportError::Cancelled));
    assert!(!path.exists());
}

#[test]
fn save_and_open_round_trip() {
    let dir = std::env::temp_dir().join("sard-engine-tests");
    let path = dir.join("project.sard");
    let mut engine = Engine::default();
    let ids = engine.import(&[clip("red", "red", 2)]).unwrap();
    assert!(engine.is_dirty());
    engine.save_as(&path).unwrap();
    assert!(!engine.is_dirty());
    engine.execute(&Command::Split { clip: ids[0].clone(), at: Time::from_seconds(1.0), new_clip: "b".into() }).unwrap();
    assert!(engine.is_dirty());
    engine.save_as(&path).unwrap();

    let opened = Engine::open(&path).unwrap();
    assert_eq!(opened.timeline(), engine.timeline());
    assert_eq!(opened.path(), Some(path.as_path()));
    assert!(!opened.is_dirty());
    assert!(!opened.editor().can_undo());
    assert!(opened.missing_media().is_empty());

    std::fs::write(&path, "not json").unwrap();
    assert!(matches!(Engine::open(&path), Err(sard_engine::EngineError::BadProject(..))));
}

/// Writes a frame as PNG (through ffmpeg) when SARD_SHOTS names a folder.
fn save_shot(f: &sard_media::RgbaFrame, name: &str) {
    let Ok(dir) = std::env::var("SARD_SHOTS") else { return };
    let raw = std::env::temp_dir().join(format!("{name}.rgba"));
    std::fs::write(&raw, &f.data).unwrap();
    let ok = Proc::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
        .arg(format!("{}x{}", f.width, f.height))
        .arg("-i")
        .arg(&raw)
        .arg(PathBuf::from(dir).join(format!("{name}.png")))
        .status()
        .unwrap()
        .success();
    assert!(ok);
}

/// Counts pixels in a band of rows that look white, yellow, or dark (black,
/// or the blue test video darkened by a caption box).
fn colours_in_rows(f: &sard_media::RgbaFrame, y0: u32, y1: u32) -> (usize, usize, usize) {
    let (mut white, mut yellow, mut dark) = (0, 0, 0);
    for y in y0..y1 {
        for x in 0..f.width {
            let p = pixel(f, x, y);
            if p[0] > 230 && p[1] > 230 && p[2] > 230 {
                white += 1;
            } else if p[0] > 230 && p[1] > 190 && p[2] < 90 {
                yellow += 1;
            } else if p[0] < 40 && p[1] < 40 && p[2] < 120 {
                dark += 1;
            }
        }
    }
    (white, yellow, dark)
}

#[test]
fn captions_are_drawn_in_arabic_and_english() {
    use sard_timeline::{CaptionLook, CaptionStyle, Transcript, Word};
    let mut engine = Engine::default();
    let ids = engine.import(&[clip("blue", "blue", 2)]).unwrap();
    let asset = engine.timeline().clip(&ids[0]).unwrap().asset.clone();
    let s = Time::from_seconds;
    let words = vec![
        Word::new("أهلاً", s(0.1), s(0.5)),
        Word::new("بكم", s(0.5), s(0.9)),
        Word::new("في", s(0.9), s(1.1)),
        Word::new("Sard", s(1.1), s(1.6)),
    ];
    engine
        .execute(&Command::AddCaptions { transcripts: vec![(asset, Transcript { language: "ar".into(), words })] })
        .unwrap();

    // At 0.7 s "بكم" is spoken: white words, one yellow, dark outline, all
    // in the lower part of the vertical frame and nothing at the top.
    let f = engine.render_frame(s(0.7), 540, 960).unwrap();
    save_shot(&f, "captions-pop");
    let (white, yellow, dark) = colours_in_rows(&f, 560, 800);
    assert!(white > 800 && yellow > 200 && dark > 800, "white {white}, yellow {yellow}, dark {dark}");
    assert_eq!(colours_in_rows(&f, 0, 400), (0, 0, 0));

    // Before anyone speaks there is no caption.
    let (w0, y0, d0) = colours_in_rows(&engine.render_frame(s(0.05), 540, 960).unwrap(), 560, 800);
    assert_eq!((w0, y0, d0), (0, 0, 0));

    for (look, name) in [(CaptionLook::Boxed, "captions-boxed"), (CaptionLook::Yellow, "captions-yellow")] {
        let style = CaptionStyle { look, ..CaptionStyle::default() };
        engine.execute(&Command::SetCaptionStyle { style }).unwrap();
        let f = engine.render_frame(s(1.3), 540, 960).unwrap();
        save_shot(&f, name);
        let (white, yellow, dark) = colours_in_rows(&f, 560, 800);
        assert!(white + yellow > 800 && dark > 800, "{name}: white {white}, yellow {yellow}, dark {dark}");
    }

    // Turned off: the plain video again.
    let off = CaptionStyle { enabled: false, ..CaptionStyle::default() };
    engine.execute(&Command::SetCaptionStyle { style: off }).unwrap();
    assert_eq!(colours_in_rows(&engine.render_frame(s(0.7), 540, 960).unwrap(), 560, 800), (0, 0, 0));
}
