//! Made music must be heard in the finished video, under a voice and in the
//! pauses, on laptop and phone speakers too (which play little under 200 Hz).
//! Yaser heard no music at all in exports where it sat low and quiet.
use qassa_engine::{export, loudness::Master, Engine, ExportOptions};
use qassa_music::Mood;
use std::path::{Path, PathBuf};
use std::process::Command as Proc;

fn dir() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A 6 s talking video: a voice-like buzz from 0-2 s and 3.5-6 s, a pause between.
fn talking_video() -> PathBuf {
    let path = dir().join("talking-with-pause.mp4");
    if !path.exists() {
        let tmp = path.with_file_name(format!("part-{}-{:?}-talking.mp4", std::process::id(), std::thread::current().id()));
        let voice = "aevalsrc='0.25*(sin(2*PI*140*t)+0.6*sin(2*PI*280*t)+0.5*sin(2*PI*700*t)+0.3*sin(2*PI*1200*t))*(0.5+0.5*abs(sin(2*PI*4*t)))*(lt(t\\,2)+gte(t\\,3.5))':s=48000:d=6";
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=gray:size=320x568:rate=30:duration=6", "-f", "lavfi", "-i", voice])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn with_music(mood: Mood) -> Engine {
    let mut e = Engine::default();
    e.import(&[talking_video()]).unwrap();
    let secs = e.timeline().duration().as_seconds() as f32;
    let m = dir().join(format!("qassa-music-{mood:?}-heard-{}.wav", std::process::id()));
    std::fs::write(&m, qassa_music::wav(&qassa_music::compose(mood, secs, 1, 48_000), 48_000)).unwrap();
    e.add_music(&m).unwrap();
    e
}

/// Mono 48 kHz samples of a file's sound, through ffmpeg.
fn decode(path: &Path) -> Vec<f32> {
    let out = Proc::new("ffmpeg").args(["-v", "error", "-i"]).arg(path).args(["-ac", "1", "-ar", "48000", "-f", "f32le", "-"]).output().unwrap();
    assert!(out.status.success());
    out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

/// RMS in dB of the part of `x` between 250 Hz and 8 kHz: what small speakers play.
fn speaker_db(x: &[f32]) -> f32 {
    // One-pole high-pass at 250 Hz, then low-pass at 8 kHz.
    let (rate, mut hp_prev_x, mut hp_y, mut lp) = (48_000.0f32, 0.0f32, 0.0f32, 0.0f32);
    let a_hp = 1.0 / (1.0 + std::f32::consts::TAU * 250.0 / rate);
    let a_lp = 1.0 - (-std::f32::consts::TAU * 8000.0 / rate).exp();
    let mut sum = 0.0f64;
    for &v in x {
        hp_y = a_hp * (hp_y + v - hp_prev_x);
        hp_prev_x = v;
        lp += a_lp * (hp_y - lp);
        sum += (lp * lp) as f64;
    }
    10.0 * ((sum / x.len().max(1) as f64).max(1e-12)).log10() as f32
}

fn mastered(tl: &qassa_timeline::Timeline) -> Vec<f32> {
    let mut ms = Master::new(tl, 48_000, Some(qassa_engine::loudness::TARGET_LUFS), &mut |_| true).unwrap();
    let total = qassa_engine::to_samples(tl.duration(), 48_000);
    let mut st = vec![0.0f32; total as usize * 2];
    let mut at = 0;
    while at < total {
        let n = 4800.min(total - at);
        ms.mix(at, &mut st[(at * 2) as usize..((at + n) * 2) as usize]);
        at += n;
    }
    st.chunks_exact(2).map(|c| (c[0] + c[1]) / 2.0).collect()
}

#[test]
fn made_music_is_heard_under_the_voice_in_every_mood() {
    for mood in Mood::ALL {
        let e = with_music(mood);
        let mut voice_only = e.timeline().clone();
        voice_only.tracks.iter_mut().filter(|t| t.name == "Music").for_each(|t| t.muted = true);
        let both = mastered(e.timeline());
        let voice = mastered(&voice_only);
        // While talking (0.5-1.8 s): what the music adds, on small speakers.
        let w = 24_000..86_400;
        let music: Vec<f32> = both[w.clone()].iter().zip(&voice[w.clone()]).map(|(a, b)| a - b).collect();
        let (m, v) = (speaker_db(&music), speaker_db(&voice[w]));
        println!("{mood:?}: music {:.1} dB under the voice", v - m);
        // Before the fix: 15 to 23 dB below. Drum moods are heard by their
        // clicks and slaps, so they may sit a little lower.
        let most = if matches!(mood, Mood::Drums | Mood::Arabic) { 19.5 } else { 15.0 };
        assert!(m > v - most, "{mood:?}: music under the voice is {:.1} dB below it on small speakers (more than {most} dB is not heard)", v - m);
        assert!(m < v - 3.0, "{mood:?}: music under the voice is too loud ({:.1} dB below it)", v - m);
    }
}

#[test]
fn exported_video_has_music_in_the_pause() {
    let e = with_music(Mood::Calm);
    let path = dir().join(format!("music-heard-{}.mp4", std::process::id()));
    export(e.timeline(), &path, ExportOptions { size: Some((320, 568)), ..Default::default() }, |_| true).unwrap();
    let x = decode(&path);
    // In the pause (2.4-3.2 s, after the ducking lets go) the music plays.
    let pause = speaker_db(&x[(2.4 * 48_000.0) as usize..(3.2 * 48_000.0) as usize]);
    let talk = speaker_db(&x[(0.5 * 48_000.0) as usize..(1.8 * 48_000.0) as usize]);
    assert!(pause > -32.0, "music in the pause is {pause:.1} dB: too quiet to hear");
    assert!(pause > talk - 16.0, "music in the pause is {:.1} dB under the voice", talk - pause);
    // And without the music the pause is silent, so it is the music we heard.
    let mut no_music = e.timeline().clone();
    no_music.tracks.iter_mut().filter(|t| t.name == "Music").for_each(|t| t.muted = true);
    let quiet = dir().join(format!("music-heard-off-{}.mp4", std::process::id()));
    export(&no_music, &quiet, ExportOptions { size: Some((320, 568)), ..Default::default() }, |_| true).unwrap();
    let y = decode(&quiet);
    assert!(speaker_db(&y[(2.4 * 48_000.0) as usize..(3.2 * 48_000.0) as usize]) < pause - 20.0);
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(quiet);
}
