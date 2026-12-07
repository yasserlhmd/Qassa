use qassa_engine::Engine;
use qassa_timeline::{Command, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn clip(name: &str, color: &str, seconds: u32) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.mp4"));
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("color=c={color}:size=1080x1920:rate=30:duration={seconds}"))
            .args(["-f", "lavfi", "-i", &format!("sine=duration={seconds}"), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn pixel(f: &qassa_media::RgbaFrame, x: u32, y: u32) -> [u8; 4] {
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
    let mut mixer = qassa_engine::AudioMixer::new(engine.timeline().clone(), rate);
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
    engine.execute(&Command::Trim { clip: ids[0].clone(), edge: qassa_timeline::Edge::End, to: Time::from_seconds(1.0) }).unwrap();
    let mut tl = engine.timeline().clone();
    tl.settings.width = 270;
    tl.settings.height = 480;
    // Close the 1 s gap the trim left.
    let blue = tl.tracks[0].clips[1].clone();
    let mut ed = qassa_timeline::Editor::new(tl);
    ed.execute(&Command::Move { clip: blue.id.clone(), track: ed.timeline().tracks[0].id.clone(), start: Time::from_seconds(1.0) }).unwrap();

    let path = std::env::temp_dir().join("qassa-engine-tests").join("export.mp4");
    let mut last = 0.0;
    qassa_engine::export(ed.timeline(), &path, Default::default(), |p| {
        last = p;
        true
    })
    .unwrap();
    assert_eq!(last, 1.0);
    let info = qassa_media::probe(&path).unwrap();
    assert_eq!((info.width, info.height), (270, 480));
    assert!((info.duration.as_seconds() - 3.0).abs() < 0.1, "{}", info.duration);
    assert!(info.has_audio);
    let mut dec = qassa_media::VideoDecoder::open(&path).unwrap();
    let p = pixel(&dec.frame_at(Time::from_seconds(0.5), 270, 480).unwrap(), 135, 240);
    assert!(p[0] > 200 && p[2] < 60, "red first, got {p:?}");
    let p = pixel(&dec.frame_at(Time::from_seconds(2.0), 270, 480).unwrap(), 135, 240);
    assert!(p[2] > 200 && p[0] < 60, "then blue, got {p:?}");

    // Cancelling removes the partial file and leaves the earlier video whole.
    let before = std::fs::read(&path).unwrap();
    let err = qassa_engine::export(ed.timeline(), &path, Default::default(), |p| p < 0.5).unwrap_err();
    assert!(matches!(err, qassa_engine::ExportError::Cancelled));
    assert_eq!(std::fs::read(&path).unwrap(), before, "a cancelled export must not touch the file already there");
    assert!(!qassa_engine::part_path(&path).exists());
    // A cancel with nothing there before leaves nothing.
    let fresh = path.with_file_name("export-cancelled.mp4");
    let _ = std::fs::remove_file(&fresh);
    assert!(qassa_engine::export(ed.timeline(), &fresh, Default::default(), |p| p < 0.5).is_err());
    assert!(!fresh.exists() && !qassa_engine::part_path(&fresh).exists());
}

#[test]
fn save_and_open_round_trip() {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    let path = dir.join("project.qassa");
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
    assert!(matches!(Engine::open(&path), Err(qassa_engine::EngineError::BadProject(..))));
}

#[test]
fn a_project_from_a_newer_qassa_opens_but_is_never_saved() {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("newer.qassa");
    std::fs::write(&path, r#"{"formatVersion":99}"#).unwrap();
    let mut engine = Engine::open(&path).unwrap();
    assert!(engine.read_only());
    assert!(matches!(engine.save_as(&path), Err(qassa_engine::EngineError::NewerFormat)));
    assert!(matches!(engine.save_copy(dir.join("newer-copy.qassa")), Err(qassa_engine::EngineError::NewerFormat)));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), r#"{"formatVersion":99}"#, "the file is left as it was");
    assert!(!dir.join("newer-copy.qassa").exists());
    assert!(!Engine::default().read_only());
}

/// Writes a frame as PNG (through ffmpeg) when QASSA_SHOTS names a folder.
fn save_shot(f: &qassa_media::RgbaFrame, name: &str) {
    let Ok(dir) = std::env::var("QASSA_SHOTS") else { return };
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
fn colours_in_rows(f: &qassa_media::RgbaFrame, y0: u32, y1: u32) -> (usize, usize, usize) {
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
    use qassa_timeline::{CaptionLook, CaptionStyle, Transcript, Word};
    let mut engine = Engine::default();
    let ids = engine.import(&[clip("blue", "blue", 2)]).unwrap();
    let asset = engine.timeline().clip(&ids[0]).unwrap().asset.clone();
    let s = Time::from_seconds;
    let words = vec![Word::new("أهلاً", s(0.1), s(0.5)), Word::new("بكم", s(0.5), s(0.9)), Word::new("في", s(0.9), s(1.1)), Word::new("Qassa", s(1.1), s(1.6))];
    engine.execute(&Command::AddCaptions { transcripts: vec![(asset, Transcript { language: "ar".into(), words })] }).unwrap();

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

fn count(f: &qassa_media::RgbaFrame, (x0, y0, x1, y1): (u32, u32, u32, u32), want: impl Fn([u8; 4]) -> bool) -> usize {
    let mut n = 0;
    for y in y0..y1.min(f.height) {
        for x in x0..x1.min(f.width) {
            if want(pixel(f, x, y)) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn titles_and_the_brand_mark_are_drawn_on_the_picture() {
    use qassa_timeline::{Brand, Corner, Title, TitleLook};
    let mut engine = Engine::default();
    engine.import(&[clip("blue", "blue", 2)]).unwrap();
    let s = Time::from_seconds;
    let white = |p: [u8; 4]| p[0] > 230 && p[1] > 230 && p[2] > 230;
    engine
        .execute(&Command::AddTitle {
            title: Title {
                id: "t1".into(),
                text: "لن تصدق ما حدث".into(),
                start: s(0.0),
                duration: s(1.0),
                look: TitleLook::Hook,
                motion: Default::default(),
                pin: Default::default(),
            },
        })
        .unwrap();
    // The hook sits in the upper part of a vertical video, fully shown mid-way.
    let f = engine.render_frame(s(0.5), 540, 960).unwrap();
    save_shot(&f, "title-hook");
    let top = (0, 120, 540, 320);
    let full = count(&f, top, white);
    assert!(full > 1500, "hook text drawn: {full}");
    assert_eq!(count(&f, (0, 500, 540, 960), white), 0, "nothing lower down");
    // At the very start it is already there (the first frame is the thumbnail),
    // it fades out at its end and is gone after its time.
    assert!(count(&engine.render_frame(s(0.0), 540, 960).unwrap(), top, white) > full * 9 / 10);
    let fading = count(&engine.render_frame(s(0.95), 540, 960).unwrap(), top, white);
    assert!(fading < full / 2, "fading out: {fading} vs {full}");
    assert_eq!(count(&engine.render_frame(s(1.2), 540, 960).unwrap(), top, white), 0);

    // A banner fills a box with the brand's accent colour.
    let banner = Title {
        id: "t2".into(),
        text: "Part 2".into(),
        start: s(1.0),
        duration: s(1.0),
        look: TitleLook::Banner,
        motion: Default::default(),
        pin: Default::default(),
    };
    engine.execute(&Command::AddTitle { title: banner }).unwrap();
    let logo = std::env::temp_dir().join("qassa-engine-tests").join("logo.png");
    assert!(Proc::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=0x00ff00:size=200x200", "-frames:v", "1"])
        .arg(&logo)
        .status()
        .unwrap()
        .success());
    let brand = Brand {
        logo: Some(logo.display().to_string()),
        handle: "@qassa".into(),
        corner: Corner::TopRight,
        accent: "#ff3b7f".into(),
        show: true,
        colours: Vec::new(),
    };
    engine.execute(&Command::SetBrand { brand: Some(brand.clone()) }).unwrap();
    let f = engine.render_frame(s(1.5), 540, 960).unwrap();
    save_shot(&f, "title-banner-brand");
    let pink_at = |t: f64, engine: &mut Engine| {
        count(&engine.render_frame(s(t), 540, 960).unwrap(), (0, 400, 540, 560), |p| p[0] > 230 && p[1] < 90 && p[2] > 100 && p[2] < 160)
    };
    assert!(pink_at(1.03, &mut engine) < pink_at(1.5, &mut engine) / 2, "a later title fades in");
    let pink = |p: [u8; 4]| p[0] > 230 && p[1] < 90 && p[2] > 100 && p[2] < 160;
    assert!(count(&f, (0, 400, 540, 560), pink) > 3000, "accent box behind the banner");
    let green = |p: [u8; 4]| p[1] > 230 && p[0] < 40 && p[2] < 40;
    assert!(count(&f, (400, 0, 540, 120), green) > 2500, "logo in the top-right corner");
    assert_eq!(count(&f, (0, 0, 270, 960), green), 0, "and only there");
    assert!(count(&f, (200, 0, 480, 120), white) > 100, "handle beside the logo");

    // In the bottom-left corner of a vertical video it stays above the app buttons.
    engine.execute(&Command::SetBrand { brand: Some(Brand { corner: Corner::BottomLeft, ..brand.clone() }) }).unwrap();
    let f = engine.render_frame(s(1.5), 540, 960).unwrap();
    assert!(count(&f, (0, 600, 140, 820), green) > 2500, "logo bottom-left, raised");
    assert_eq!(count(&f, (0, 820, 540, 960), green), 0);

    // Hidden: no mark, but the accent still colours the banner.
    engine.execute(&Command::SetBrand { brand: Some(Brand { show: false, ..brand }) }).unwrap();
    let f = engine.render_frame(s(1.5), 540, 960).unwrap();
    assert_eq!(count(&f, (0, 0, 540, 960), green), 0);
    assert!(count(&f, (0, 400, 540, 560), pink) > 3000);
}

#[test]
fn hook_titles_move_in_and_a_progress_bar_fills_in_the_accent_colour() {
    use qassa_timeline::{BarPlace, Brand, ProgressBar, Title, TitleLook, TitleMotion};
    let mut engine = Engine::default();
    engine.import(&[clip("blue", "blue", 2)]).unwrap();
    let s = Time::from_seconds;
    let orange = |p: [u8; 4]| p[0] > 230 && p[1] > 90 && p[1] < 150 && p[2] < 100;
    let top = (0, 100, 540, 340);
    let add = |engine: &mut Engine, motion: TitleMotion, text: &str| {
        let title = Title { id: "t".into(), text: text.into(), start: s(0.5), duration: s(1.2), look: TitleLook::Hook, motion, pin: Default::default() };
        engine.execute(&Command::AddTitle { title }).unwrap();
    };
    // Pop: smaller just after it starts, full size a moment later.
    add(&mut engine, TitleMotion::Pop, "Stop scrolling now");
    let inked = |p: [u8; 4]| p[0] > 60;
    let early = count(&engine.render_frame(s(0.54), 540, 960).unwrap(), top, inked);
    let settled = count(&engine.render_frame(s(1.0), 540, 960).unwrap(), top, inked);
    assert!(early > 0 && early < settled * 3 / 4, "pops in: {early} then {settled}");
    save_shot(&engine.render_frame(s(1.0), 540, 960).unwrap(), "title-pop");
    engine.undo();
    // Typed out: the first word only at first, every word later.
    add(&mut engine, TitleMotion::Type, "Stop scrolling right now please");
    let first_f = engine.render_frame(s(0.52), 540, 960).unwrap();
    save_shot(&first_f, "title-type");
    let first = count(&first_f, top, inked);
    let all = count(&engine.render_frame(s(1.3), 540, 960).unwrap(), top, inked);
    assert!(first > 0 && first < all / 2, "typed out: {first} then {all}");
    engine.undo();
    // Numbers in a hook take the accent colour.
    add(&mut engine, TitleMotion::Fade, "3 tips");
    let f = engine.render_frame(s(1.0), 540, 960).unwrap();
    assert!(count(&f, top, orange) > 200, "the number is in the accent colour");
    engine.undo();

    // The progress bar fills along the bottom in the brand's accent colour.
    let pink = |p: [u8; 4]| p[0] > 230 && p[1] < 90 && p[2] > 100 && p[2] < 160;
    engine.execute(&Command::SetBrand { brand: Some(Brand { accent: "#ff3b7f".into(), ..Brand::default() }) }).unwrap();
    engine.execute(&Command::SetProgressBar { bar: Some(ProgressBar::default()) }).unwrap();
    assert_eq!(engine.editor().undo_label(), Some("Progress bar"));
    let f = engine.render_frame(s(1.0), 540, 960).unwrap();
    save_shot(&f, "progress-bar");
    let left = count(&f, (0, 950, 260, 960), pink);
    let right = count(&f, (280, 950, 540, 960), pink);
    assert!(left > 1000 && right == 0, "half filled from the left: {left} / {right}");
    assert_eq!(count(&f, (0, 0, 540, 900), pink), 0, "only at the edge");
    // At the top, nearly full near the end.
    engine.execute(&Command::SetProgressBar { bar: Some(ProgressBar { place: BarPlace::Top }) }).unwrap();
    let f = engine.render_frame(s(1.9), 540, 960).unwrap();
    assert!(count(&f, (480, 0, 520, 6), pink) > 100, "fills along the top");
    // Off again: nothing drawn; asking twice adds no undo step.
    engine.execute(&Command::SetProgressBar { bar: None }).unwrap();
    let depth = engine.editor().undo_depth();
    engine.execute(&Command::SetProgressBar { bar: None }).unwrap();
    assert_eq!(engine.editor().undo_depth(), depth);
    assert_eq!(count(&engine.render_frame(s(1.0), 540, 960).unwrap(), (0, 940, 540, 960), pink), 0);
}

#[test]
fn an_import_can_mark_what_it_brings_in_the_same_undo_step() {
    use qassa_timeline::{AiKind, AiMade, Op};
    let mut engine = Engine::default();
    let red = clip("red", "red", 2);
    engine
        .import_with(&[red.clone(), clip("blue", "blue", 2)], &|a| {
            if a.path.ends_with("red.mp4") {
                vec![Op::SetAiMade { asset: a.id.clone(), mark: Some(AiMade { kind: AiKind::MadeClip, voice: String::new() }) }]
            } else {
                Vec::new()
            }
        })
        .unwrap();
    let tl = engine.timeline();
    assert_eq!(tl.ai_made.len(), 1);
    let (id, m) = tl.ai_made.iter().next().unwrap();
    assert_eq!(m.kind, AiKind::MadeClip);
    assert_eq!(tl.assets[id].path, red.display().to_string());
    // One undo takes the files and the mark away together.
    assert!(engine.undo());
    assert!(engine.timeline().assets.is_empty() && engine.timeline().ai_made.is_empty());
}
