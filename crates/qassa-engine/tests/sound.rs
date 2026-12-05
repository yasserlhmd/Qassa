//! v0.4: voice clean-up and music ducking.

use qassa_engine::voice::{self, denoise, level, loudness, VOICE_RATE};
use qassa_engine::{AudioMixer, Engine};
use qassa_timeline::{Asset, AssetKind, Clip, Command, Op, Time, Timeline, Track, TrackKind};
use std::f32::consts::PI;
use std::path::PathBuf;
use std::process::Command as Proc;

fn dir() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// A voice-like sound: a gliding 140 Hz buzz with vowel-ish harmonics and a syllable rhythm.
fn voiced(t: f32) -> f32 {
    let f0 = 140.0 + 15.0 * (2.0 * PI * 5.0 * t).sin();
    let env = 0.5 + 0.5 * (2.0 * PI * 4.0 * t).sin().abs();
    let mut v = 0.0;
    for h in 1..25 {
        let fh = f0 * h as f32;
        let w = (-(fh - 700.0).powi(2) / 2e5).exp() + 0.6 * (-(fh - 1200.0).powi(2) / 3e5).exp() + 0.3 / h as f32;
        v += w * (2.0 * PI * fh * t).sin();
    }
    0.08 * env * v
}

fn noise() -> impl FnMut() -> f32 {
    let mut seed = 7u32;
    move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    }
}

#[test]
fn denoise_takes_out_hiss_keeps_the_voice_and_stays_in_sync() {
    let r = VOICE_RATE as f32;
    let mut hiss = noise();
    // Hiss alone for 3 s, then voice over hiss for 1 s.
    let input: Vec<f32> = (0..4 * VOICE_RATE as usize)
        .map(|i| {
            let t = i as f32 / r;
            (if t >= 3.0 { voiced(t) } else { 0.0 }) + 0.02 * hiss()
        })
        .collect();
    let out = denoise(&input);
    assert_eq!(out.len(), input.len());
    let w = |x: &[f32], a: f32, b: f32| rms(&x[(a * r) as usize..(b * r) as usize]);
    // RNNoise learns the noise over a second or two; synthetic white hiss is
    // harder for it than real rooms, so this only checks it clearly drops.
    let (hiss_in, hiss_out) = (w(&input, 2.0, 2.9), w(&out, 2.0, 2.9));
    assert!(hiss_out < hiss_in * 0.8, "hiss {hiss_in} -> {hiss_out}");
    let (voice_in, voice_out) = (w(&input, 3.2, 3.8), w(&out, 3.2, 3.8));
    assert!(voice_out > voice_in * 0.8, "voice {voice_in} -> {voice_out}");
    // The voice starts when it started: loud right after 3.0 s, quiet right before.
    assert!(w(&out, 3.0, 3.05) > 5.0 * w(&out, 2.94, 2.99));
}

/// Real speech from DeepFilterNet's own samples, when cargo has them
/// (they are not ours to ship, so they are read in place, never copied).
fn real_speech() -> Option<(Vec<f32>, Vec<f32>)> {
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")))?;
    let checkouts = std::fs::read_dir(home.join("git/checkouts")).ok()?;
    let assets = checkouts
        .flatten()
        .filter(|d| d.file_name().to_string_lossy().starts_with("deepfilternet"))
        .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
        .map(|d| d.path().join("assets"))
        .find(|p| p.join("noisy_snr0.wav").exists())?;
    let read = |name: &str| -> Option<Vec<f32>> {
        let bytes = std::fs::read(assets.join(name)).ok()?;
        let data = bytes.windows(4).position(|w| w == b"data")? + 8;
        Some(bytes[data..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect())
    };
    Some((read("clean_freesound_33711.wav")?, read("noisy_snr0.wav")?))
}

#[test]
fn deep_filter_takes_out_hiss_and_presets_shape_the_voice() {
    use qassa_timeline::VoicePreset;
    let r = VOICE_RATE as f32;
    let mut hiss = noise();
    let input: Vec<f32> = (0..3 * VOICE_RATE as usize).map(|_| 0.02 * hiss()).collect();
    let started = std::time::Instant::now();
    let out = voice::denoise_deep(&input, None, &mut |_| true).unwrap().expect("the model starts");
    let took = started.elapsed().as_secs_f32();
    assert_eq!(out.len(), input.len());
    let w = |x: &[f32], a: f32, b: f32| rms(&x[(a * r) as usize..(b * r) as usize]);
    let (hiss_in, hiss_out) = (w(&input, 1.0, 2.9), w(&out, 1.0, 2.9));
    // Hiss is all but gone (RNNoise only manages 0.8x on this).
    assert!(hiss_out < hiss_in * 0.1, "hiss {hiss_in} -> {hiss_out}");
    assert!(took < 6.0, "about as fast as the sound itself: {took} s for 3 s");
    // Natural keeps some of the room.
    let natural = voice::denoise_deep(&input, Some(15.0), &mut |_| true).unwrap().unwrap();
    assert!(w(&natural, 1.0, 2.9) > hiss_out * 2.0, "natural keeps a little air");
    // Cancelling stops it.
    assert!(voice::denoise_deep(&input, None, &mut |_| false).is_err());

    let Some((clean, noisy)) = real_speech() else {
        eprintln!("no real speech sample here: speech checks skipped");
        return;
    };
    let out = voice::denoise_deep(&noisy, None, &mut |_| true).unwrap().unwrap();
    let n = clean.len().min(noisy.len());
    // Pauses (the first 1.2 s is noise alone) go quiet, far quieter than
    // RNNoise manages, while the speech keeps its strength; and in sync: the
    // best match with the clean recording is at no shift at all.
    let span = |x: &[f32], a: f32, b: f32| rms(&x[(a * r) as usize..(b * r) as usize]);
    let rn = denoise(&noisy);
    let (pause_in, pause_dfn, pause_rn) = (span(&noisy, 0.0, 1.2), span(&out, 0.0, 1.2), span(&rn, 0.0, 1.2));
    assert!(pause_dfn < pause_in * 0.05 && pause_dfn < pause_rn * 0.5, "pause {pause_in} -> {pause_dfn} (RNNoise {pause_rn})");
    let (talk_in, talk_out) = (span(&noisy, 1.4, 1.8), span(&out, 1.4, 1.8));
    assert!(talk_out > talk_in * 0.8, "speech {talk_in} -> {talk_out}");
    let lag = |k: i64| -> f32 { (2000..n - 2000).map(|i| out[i] * clean[(i as i64 + k) as usize]).sum() };
    let best = (-480..=480).step_by(16).max_by(|a, b| lag(*a).total_cmp(&lag(*b))).unwrap();
    assert!(best.abs() <= 16, "out of sync by {best} samples");
    // Every preset ends at the same loudness without clipping, and they sound different.
    let polished: Vec<Vec<f32>> = VoicePreset::ALL.iter().map(|p| voice::polish(&noisy, *p, &mut |_| true).unwrap()).collect();
    for (p, v) in VoicePreset::ALL.iter().zip(&polished) {
        let l = loudness(v).unwrap();
        assert!((l + 16.0).abs() < 1.5, "{p:?} at {l} LUFS");
        assert!(v.iter().all(|s| s.abs() <= 0.95));
    }
    assert_ne!(polished[0], polished[2], "studio and podcast differ");
}

#[test]
fn levelling_reaches_the_target_loudness_without_clipping() {
    let r = VOICE_RATE as f32;
    let mut quiet: Vec<f32> = (0..2 * VOICE_RATE as usize).map(|i| 0.15 * voiced(i as f32 / r)).collect();
    let before = loudness(&quiet).unwrap();
    assert!(before < -30.0, "{before}");
    level(&mut quiet, -16.0);
    let after = loudness(&quiet).unwrap();
    assert!((after + 16.0).abs() < 1.0, "{after}");
    assert!(quiet.iter().all(|s| s.abs() <= 0.95));
    // Silence stays silence.
    let mut silent = vec![0.0f32; VOICE_RATE as usize];
    level(&mut silent, -16.0);
    assert!(silent.iter().all(|s| *s == 0.0));
}

fn noisy_talk() -> PathBuf {
    let path = dir().join("noisy-talk.mp4");
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=gray:size=320x240:rate=10:duration=3"])
            .args(["-f", "lavfi", "-i", "sine=f=220:duration=3,volume=0.05"])
            .args(["-f", "lavfi", "-i", "anoisesrc=d=3:c=white:a=0.01"])
            .args(["-filter_complex", "[1][2]amix=inputs=2:normalize=0[a]", "-map", "0:v", "-map", "[a]"])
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
fn cleaned_copy_is_made_once_and_played_instead() {
    voice::set_cache_dir(dir().join("voice-cache"));
    let path = noisy_talk();
    let mut engine = Engine::default();
    engine.import(&[&path]).unwrap();
    let asset = engine.timeline().assets.values().next().unwrap().clone();
    let _ = std::fs::remove_file(voice::cleaned_path(&asset, qassa_timeline::VoicePreset::Studio));
    assert!(!voice::is_ready(&asset, qassa_timeline::VoicePreset::Studio));
    assert_eq!(voice::playback_path(&asset, true, qassa_timeline::VoicePreset::Studio), asset.path, "not ready yet: plays the original");

    let mut calls = 0;
    let made = voice::prepare(&asset, qassa_timeline::VoicePreset::Studio, &mut |_| {
        calls += 1;
        true
    })
    .unwrap();
    assert!(calls > 0 && made.exists());
    assert_eq!(voice::playback_path(&asset, true, qassa_timeline::VoicePreset::Studio), made.to_string_lossy());
    assert_eq!(voice::playback_path(&asset, false, qassa_timeline::VoicePreset::Studio), asset.path);
    // A second time is instant: the copy is reused.
    voice::prepare(&asset, qassa_timeline::VoicePreset::Studio, &mut |_| panic!("should not work again")).unwrap();

    // The mixer plays the cleaned, louder copy once the clip asks for it.
    let clip = engine.timeline().tracks[0].clips[0].id.clone();
    let level_of = |tl: &Timeline| {
        let mut mixer = AudioMixer::new(tl.clone(), 48_000);
        let mut buf = vec![0.0f32; 48_000 * 2];
        mixer.mix(48_000, &mut buf);
        rms(&buf)
    };
    let before = level_of(engine.timeline());
    engine.execute(&Command::CleanVoice { clips: vec![clip], clean: true, voice: None }).unwrap();
    let after = level_of(engine.timeline());
    // The test sound is a hum and hiss, not speech: the cleaned copy takes it out.
    assert!(after < before * 0.5, "the mixer plays the cleaned copy: {before} -> {after}");
}

fn window(all: &[f32], a: f64, b: f64) -> &[f32] {
    &all[(a * 96_000.0) as usize..(b * 96_000.0) as usize]
}

/// Amplitude of `freq` in interleaved stereo `buf` (left channel), by Goertzel.
fn tone_level(buf: &[f32], freq: f32, rate: f32) -> f32 {
    let left: Vec<f32> = buf.iter().step_by(2).copied().collect();
    let k = 2.0 * (2.0 * PI * freq / rate).cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for x in &left {
        let s = x + k * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    let power = s1 * s1 + s2 * s2 - k * s1 * s2;
    2.0 * power.sqrt() / left.len() as f32
}

fn tone(name: &str, filter: &str) -> PathBuf {
    let path = dir().join(format!("{name}.wav"));
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        assert!(Proc::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", filter]).arg(&tmp).status().unwrap().success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

#[test]
fn music_gets_quieter_while_someone_talks() {
    // Voice: 440 Hz from 0 to 1 s, then silence. Music: steady 1 kHz.
    let voice = tone("duck-voice", "aevalsrc=0.5*sin(2*PI*440*t)*lt(t\\,1):s=48000:d=3");
    let music = tone("duck-music", "aevalsrc=0.2*sin(2*PI*1000*t):s=48000:d=3");
    let s = Time::from_seconds;
    let asset = |id: &str, path: &PathBuf| Asset {
        id: id.into(),
        kind: AssetKind::Audio,
        path: path.to_string_lossy().into_owned(),
        duration: s(3.0),
        width: 0,
        height: 0,
        has_audio: true,
        audio: Default::default(),
    };
    let mut ed = qassa_timeline::Editor::new(Timeline::default());
    ed.apply(
        "setup",
        vec![
            Op::AddAsset { asset: asset("voice", &voice) },
            Op::AddAsset { asset: asset("music", &music) },
            Op::AddTrack { index: 0, track: Track::new("a1", TrackKind::Audio) },
            Op::AddTrack { index: 1, track: Track::new("a2", TrackKind::Audio) },
            Op::InsertClip { track: "a1".into(), clip: Clip::new("v", "voice", s(0.0), s(0.0), s(3.0)) },
            Op::InsertClip { track: "a2".into(), clip: Clip::new("m", "music", s(0.0), s(0.0), s(3.0)) },
        ],
    )
    .unwrap();
    let mix = |tl: &Timeline| {
        let mut mixer = AudioMixer::new(tl.clone(), 48_000);
        let mut all = Vec::new();
        let mut buf = vec![0.0f32; 1024 * 2];
        for block in 0..(3 * 48_000 / 1024) {
            mixer.mix(block * 1024, &mut buf);
            all.extend_from_slice(&buf);
        }
        all
    };
    let plain = mix(ed.timeline());
    // Mono files play at -3 dB in each ear.
    let music_alone = tone_level(window(&plain, 0.5, 0.9), 1000.0, 48_000.0);
    assert!((music_alone - 0.2 * 0.707).abs() < 0.01, "{music_alone}");

    ed.execute(&Command::DuckTracks { tracks: vec!["a2".into()], duck: true }).unwrap();
    let ducked = mix(ed.timeline());
    let under_voice = tone_level(window(&ducked, 0.5, 0.9), 1000.0, 48_000.0);
    let after_voice = tone_level(window(&ducked, 2.4, 2.95), 1000.0, 48_000.0);
    let voice_kept = tone_level(window(&ducked, 0.5, 0.9), 440.0, 48_000.0);
    assert!((under_voice / music_alone - qassa_engine::DUCK_GAIN).abs() < 0.05, "music under voice: {under_voice}");
    assert!((after_voice / music_alone - 1.0).abs() < 0.05, "music comes back: {after_voice}");
    // A short gap between words doesn't let the music jump up.
    let mut gappy = ed.timeline().clone();
    gappy.tracks[0].clips[0].duration = s(0.8);
    let mut c2 = gappy.tracks[0].clips[0].clone();
    c2.id = "v2".into();
    c2.start = s(1.0);
    c2.source_in = s(0.0);
    gappy.tracks[0].clips.push(c2);
    let gap = tone_level(window(&mix(&gappy), 0.82, 0.98), 1000.0, 48_000.0);
    assert!(gap / music_alone < 0.45, "music stays down in a 0.2 s gap: {gap}");
    let voice_plain = tone_level(window(&plain, 0.5, 0.9), 440.0, 48_000.0);
    assert!((voice_kept / voice_plain - 1.0).abs() < 0.02, "voice untouched: {voice_kept}");
}
