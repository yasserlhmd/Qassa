//! Transitions between two clips: a red one with a low tone and a blue one
//! with a high tone.
use qassa_engine::{AudioMixer, Engine};
use qassa_timeline::{Command, Time, Transition, TransitionKind};
use std::path::PathBuf;
use std::process::Command as Proc;

fn clip(name: &str, color: &str, freq: u32) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.mp4"));
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("color=c={color}:size=320x240:rate=30:duration=2"))
            .args(["-f", "lavfi", "-i", &format!("sine=f={freq}:duration=2")])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn centre(f: &qassa_media::RgbaFrame) -> [u8; 3] {
    let i = (((f.height / 2) * f.width + f.width / 2) * 4) as usize;
    [f.data[i], f.data[i + 1], f.data[i + 2]]
}

/// Loudness of the tone at `freq` in a block (one-bin Fourier).
fn tone(buf: &[f32], freq: f32) -> f32 {
    let (mut re, mut im) = (0f32, 0f32);
    for (k, s) in buf.as_chunks::<2>().0.iter().enumerate() {
        let a = 2.0 * std::f32::consts::PI * freq * k as f32 / 48_000.0;
        re += s[0] * a.cos();
        im += s[0] * a.sin();
    }
    (re * re + im * im).sqrt() / (buf.len() / 2) as f32
}

fn sound_at(engine: &Engine, seconds: f64) -> Vec<f32> {
    let mut mixer = AudioMixer::new(engine.timeline().clone(), 48_000);
    let mut buf = vec![0.0f32; 4800 * 2];
    mixer.mix((seconds * 48_000.0) as i64 - 2400, &mut buf);
    buf
}

#[test]
fn a_fade_blends_pictures_and_sounds_and_a_dip_goes_through_black() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    let ids = engine.import(&[clip("red-low", "red", 300), clip("blue-high", "blue", 1200)]).unwrap();
    let cut = Time::from_seconds(2.0);
    // A plain cut: red, then blue, and only one tone at a time.
    assert!(centre(&engine.render_frame(Time::from_seconds(1.9), 320, 240).unwrap())[0] > 200);
    let before = sound_at(&engine, 1.8);
    assert!(tone(&before, 300.0) > 0.04 && tone(&before, 1200.0) < 0.005);

    let fade = Transition { kind: TransitionKind::Fade, duration: Time::from_seconds(1.0) };
    engine.execute(&Command::SetTransition { clips: vec![ids[1].clone()], transition: Some(fade) }).unwrap();
    assert_eq!(engine.editor().undo_label(), Some("Add transition"));
    let mid = centre(&engine.render_frame(cut, 320, 240).unwrap());
    assert!(mid[0] > 90 && mid[0] < 170 && mid[2] > 90 && mid[2] < 170, "half red, half blue: {mid:?}");
    let early = centre(&engine.render_frame(Time::from_seconds(1.6), 320, 240).unwrap());
    assert!(early[0] > early[2], "mostly red still: {early:?}");
    // Both tones at the cut, about equally loud (each file ends at the cut, so
    // each side fades out where it has no more sound).
    let both = sound_at(&engine, 2.0);
    let (lo, hi) = (tone(&both, 300.0), tone(&both, 1200.0));
    assert!(lo > 0.01 && hi > 0.01 && (lo / hi - 1.0).abs() < 0.5, "{lo} {hi}");
    // Long after the transition, only the blue clip's tone.
    let after = sound_at(&engine, 3.0);
    assert!(tone(&after, 300.0) < 0.005 && tone(&after, 1200.0) > 0.04);

    let dip = Transition { kind: TransitionKind::Dip, duration: Time::from_seconds(1.0) };
    engine.execute(&Command::SetTransition { clips: vec![ids[1].clone()], transition: Some(dip) }).unwrap();
    let black = centre(&engine.render_frame(cut, 320, 240).unwrap());
    assert!(black.iter().all(|&v| v < 20), "black at the cut: {black:?}");
    let quiet = sound_at(&engine, 2.0);
    assert!(tone(&quiet, 300.0) < 0.01 && tone(&quiet, 1200.0) < 0.01, "quiet at the cut");

    // Splitting the second clip keeps the transition on its first half only.
    engine.execute(&Command::Split { clip: ids[1].clone(), at: Time::from_seconds(3.0), new_clip: "right".into() }).unwrap();
    let clips = &engine.timeline().tracks[0].clips;
    assert!(clips.iter().find(|c| c.id == ids[1]).unwrap().transition.is_some());
    assert!(clips.iter().find(|c| c.id.0 == "right").unwrap().transition.is_none());

    engine.execute(&Command::SetTransition { clips: vec![ids[1].clone()], transition: None }).unwrap();
    assert_eq!(engine.editor().undo_label(), Some("Remove transition"));
    assert!(centre(&engine.render_frame(Time::from_seconds(1.9), 320, 240).unwrap())[0] > 200);
}

#[test]
fn faster_clips_are_shorter_and_voices_keep_their_pitch() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    let ids = engine.import(&[clip("red-low", "red", 300), clip("blue-high", "blue", 1200)]).unwrap();
    engine.execute(&Command::SetSpeed { clips: vec![ids[0].clone()], speed: 2.0 }).unwrap();
    assert_eq!(engine.editor().undo_label(), Some("Change speed"));
    let tl = engine.timeline();
    assert_eq!(tl.tracks[0].clips[0].duration, Time::from_seconds(1.0));
    assert_eq!(tl.tracks[0].clips[1].start, Time::from_seconds(1.0), "blue moves up");
    assert!(centre(&engine.render_frame(Time::from_seconds(1.2), 320, 240).unwrap())[2] > 200);

    // Played block by block like the speakers do, it is still a clean 300 Hz tone.
    let mut mixer = AudioMixer::new(engine.timeline().clone(), 48_000);
    let mut all = Vec::new();
    let mut buf = vec![0.0f32; 1024 * 2];
    let t0 = std::time::Instant::now();
    for b in 0..40 {
        mixer.mix(b * 1024, &mut buf);
        all.extend_from_slice(&buf);
    }
    let took = t0.elapsed();
    let part = &all[9600 * 2..33600 * 2];
    let (want, octave_up) = (tone(part, 300.0), tone(part, 600.0));
    assert!(want > 0.04, "the tone is there: {want}");
    assert!(octave_up < want / 8.0, "not chipmunked: {octave_up} vs {want}");
    // No clicks: neighbouring samples never jump much for a pure tone.
    let worst = part.as_chunks::<2>().0.iter().collect::<Vec<_>>().windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.05, "smooth: {worst}");
    assert!(took.as_secs_f32() < 0.5, "fast enough to play: {took:?}");

    // Slower: twice as long, same pitch.
    engine.execute(&Command::SetSpeed { clips: vec![ids[0].clone()], speed: 0.5 }).unwrap();
    assert_eq!(engine.timeline().tracks[0].clips[0].duration, Time::from_seconds(4.0));
    let slow = sound_at(&engine, 2.0);
    assert!(tone(&slow, 300.0) > 0.04 && tone(&slow, 150.0) < 0.01);
}
