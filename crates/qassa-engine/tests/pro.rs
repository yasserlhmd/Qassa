//! The pro tools: blend modes, masks, turning keyframes, the sound mix
//! (fades, balance, bass and treble, volume over time), .cube grades and
//! playing a clip backwards.
use qassa_engine::{AudioMixer, Engine};
use qassa_timeline::{Blend, Command, GainKey, Layer, Look, Mask, MaskShape, Motion, MotionKey, Place, Sound, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn s(x: f64) -> Time {
    Time::from_seconds(x)
}

fn dir() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A file made once by ffmpeg with `args`, under another name first so tests running at once never read half a file.
fn made(name: &str, args: &[&str]) -> PathBuf {
    let path = dir().join(name);
    if !path.exists() {
        let tmp = path.with_file_name(format!("part-{}-{:?}-{name}", std::process::id(), std::thread::current().id()));
        assert!(Proc::new("ffmpeg").args(["-y", "-loglevel", "error"]).args(args).arg(&tmp).status().unwrap().success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn colour(name: &str, c: &str) -> PathBuf {
    made(&format!("pro-{name}.mp4"), &["-f", "lavfi", "-i", &format!("color=c={c}:size=320x180:rate=30:duration=2"), "-c:v", "libx264", "-pix_fmt", "yuv420p"])
}

fn px(f: &qassa_media::RgbaFrame, x: f32, y: f32) -> [u8; 3] {
    let (x, y) = ((x * f.width as f32) as usize, (y * f.height as f32) as usize);
    let i = (y * f.width as usize + x) * 4;
    [f.data[i], f.data[i + 1], f.data[i + 2]]
}

/// Red below, blue on a track above filling the frame.
fn stacked() -> (Engine, qassa_timeline::Id) {
    let settings = qassa_timeline::Settings { width: 320, height: 180, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[colour("red", "red")]).unwrap();
    let top = e.add_on_top(colour("blue", "blue"), Time::ZERO).unwrap();
    e.execute(&Command::Place { clips: vec![top.clone()], place: Place::Full }).unwrap();
    (e, top)
}

#[test]
fn blend_modes_mix_the_clip_with_the_one_below() {
    let (mut e, top) = stacked();
    let f = e.render_frame(s(0.5), 320, 180).unwrap();
    assert!(px(&f, 0.5, 0.5)[0] < 40, "normal covers: {:?}", px(&f, 0.5, 0.5));
    e.execute(&Command::SetLayer { clips: vec![top.clone()], layer: Some(Layer { blend: Blend::Screen, mask: None }) }).unwrap();
    let c = px(&e.render_frame(s(0.5), 320, 180).unwrap(), 0.5, 0.5);
    assert!(c[0] > 200 && c[2] > 200, "screen of red and blue is magenta: {c:?}");
    e.execute(&Command::SetLayer { clips: vec![top.clone()], layer: Some(Layer { blend: Blend::Multiply, mask: None }) }).unwrap();
    let c = px(&e.render_frame(s(0.5), 320, 180).unwrap(), 0.5, 0.5);
    assert!(c.iter().all(|v| *v < 40), "multiply of red and blue is black: {c:?}");
    assert_eq!(e.editor().undo_label(), Some("Blend and mask"));
}

#[test]
fn a_mask_shows_only_part_of_the_clip_and_can_be_turned_inside_out() {
    let (mut e, top) = stacked();
    let left = Mask { shape: MaskShape::Rectangle, x: 0.0, y: 0.0, w: 0.5, h: 1.0, feather: 0.0, invert: false };
    e.execute(&Command::SetLayer { clips: vec![top.clone()], layer: Some(Layer { blend: Blend::Normal, mask: Some(left) }) }).unwrap();
    let f = e.render_frame(s(0.5), 320, 180).unwrap();
    assert!(px(&f, 0.25, 0.5)[2] > 200, "blue inside: {:?}", px(&f, 0.25, 0.5));
    assert!(px(&f, 0.75, 0.5)[0] > 200, "red shows outside: {:?}", px(&f, 0.75, 0.5));
    let inv = Mask { invert: true, ..left };
    e.execute(&Command::SetLayer { clips: vec![top.clone()], layer: Some(Layer { blend: Blend::Normal, mask: Some(inv) }) }).unwrap();
    let f = e.render_frame(s(0.5), 320, 180).unwrap();
    assert!(px(&f, 0.25, 0.5)[0] > 200 && px(&f, 0.75, 0.5)[2] > 200);
}

#[test]
fn a_turning_keyframe_rotates_the_picture() {
    let settings = qassa_timeline::Settings { width: 320, height: 180, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[colour("blue", "blue")]).unwrap();
    let clip = e.timeline().tracks[0].clips[0].id.clone();
    let motion = Motion { keys: vec![MotionKey { rotate: 45.0, scale: 0.6, ..MotionKey::at(Time::ZERO) }] };
    e.execute(&Command::SetMotion { clip, motion: Some(motion) }).unwrap();
    let f = e.render_frame(s(0.5), 320, 180).unwrap();
    assert!(px(&f, 0.5, 0.5)[2] > 200, "middle still blue");
    // Turned 45 degrees and smaller: the frame's corners are empty.
    assert!(px(&f, 0.02, 0.03)[2] < 30, "corner empty: {:?}", px(&f, 0.02, 0.03));
    // Straight above the middle, past where a straight picture of that size would end, the turned corner reaches.
    assert!(px(&f, 0.5, 0.14)[2] > 150, "turned corner reaches up: {:?}", px(&f, 0.5, 0.14));
}

#[test]
fn a_cube_grade_colours_the_rendered_picture() {
    let settings = qassa_timeline::Settings { width: 320, height: 180, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[colour("red", "red")]).unwrap();
    let clip = e.timeline().tracks[0].clips[0].id.clone();
    // Red and blue swapped.
    let path = dir().join("pro-swap.cube");
    let mut text = "TITLE \"swap\"\nLUT_3D_SIZE 2\n".to_string();
    for b in 0..2 {
        for g in 0..2 {
            for r in 0..2 {
                text.push_str(&format!("{b} {g} {r}\n"));
            }
        }
    }
    std::fs::write(&path, text).unwrap();
    let look = Look { lut: Some(path.to_string_lossy().into()), ..Look::default() };
    e.execute(&Command::SetLook { clips: vec![clip], look: Some(look), each: vec![] }).unwrap();
    let c = px(&e.render_frame(s(0.5), 320, 180).unwrap(), 0.5, 0.5);
    assert!(c[2] > 200 && c[0] < 50, "red came out blue: {c:?}");
}

fn tone(name: &str, freq: u32) -> PathBuf {
    made(&format!("pro-tone-{name}.wav"), &["-f", "lavfi", "-i", &format!("sine=f={freq}:duration=3:sample_rate=48000"), "-ac", "2"])
}

fn mix(e: &Engine, from: f64, len: f64) -> Vec<f32> {
    let mut mixer = AudioMixer::new(e.timeline().clone(), 48_000);
    let mut out = vec![0f32; (len * 48_000.0) as usize * 2];
    mixer.mix((from * 48_000.0) as i64, &mut out);
    out
}

fn rms(buf: &[f32], ch: usize) -> f32 {
    let v: Vec<f32> = buf.iter().skip(ch).step_by(2).copied().collect();
    (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

fn music(freq: u32) -> (Engine, qassa_timeline::Id) {
    let mut e = Engine::new(qassa_timeline::Timeline::default());
    let clip = e.add_music(tone(&freq.to_string(), freq)).unwrap();
    (e, clip)
}

#[test]
fn fades_and_balance_shape_the_sound() {
    let (mut e, clip) = music(440);
    let plain = rms(&mix(&e, 0.0, 0.2), 0);
    e.execute(&Command::SetSound { clips: vec![clip.clone()], sound: Some(Sound { fade_in: s(1.0), pan: 1.0, ..Sound::default() }) }).unwrap();
    let start = mix(&e, 0.0, 0.2);
    assert!(rms(&start, 1) < plain * 0.3, "quiet at the start of a fade in");
    let later = mix(&e, 1.5, 0.2);
    assert!(rms(&later, 0) < 1e-4, "hard right: nothing on the left");
    assert!((rms(&later, 1) - plain).abs() < plain * 0.1, "the right side as loud as before");
}

#[test]
fn bass_and_treble_turn_low_and_high_sounds_down() {
    let (mut e, low) = music(80);
    let before = rms(&mix(&e, 1.0, 0.5), 0);
    e.execute(&Command::SetSound { clips: vec![low], sound: Some(Sound { bass: -12.0, ..Sound::default() }) }).unwrap();
    let after = rms(&mix(&e, 1.0, 0.5), 0);
    assert!(after < before * 0.4, "an 80 Hz hum drops with less bass: {before} -> {after}");
    let (mut e, high) = music(9000);
    let before = rms(&mix(&e, 1.0, 0.5), 0);
    e.execute(&Command::SetSound { clips: vec![high], sound: Some(Sound { treble: 6.0, bass: -12.0, ..Sound::default() }) }).unwrap();
    let after = rms(&mix(&e, 1.0, 0.5), 0);
    assert!(after > before * 1.5, "a 9 kHz tone rises with more treble and ignores the bass: {before} -> {after}");
}

#[test]
fn volume_moments_dip_the_sound_where_they_say() {
    let (mut e, clip) = music(440);
    let plain = rms(&mix(&e, 0.5, 0.2), 0);
    let sound = Sound::default().with_key(GainKey { at: s(1.0), gain: 1.0 }, Time(1)).with_key(GainKey { at: s(1.5), gain: 0.0 }, Time(1));
    e.execute(&Command::SetSound { clips: vec![clip], sound: Some(sound) }).unwrap();
    assert!((rms(&mix(&e, 0.5, 0.2), 0) - plain).abs() < plain * 0.05, "full before the dip");
    assert!(rms(&mix(&e, 2.0, 0.2), 0) < 1e-4, "silent after it");
}

#[test]
fn a_clip_plays_backwards_picture_and_sound() {
    // Red for a second, then blue; the sound grows louder.
    let src = made(
        "pro-red-then-blue.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:size=320x180:rate=30:duration=1",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:size=320x180:rate=30:duration=1",
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=0.4*t*sin(2*PI*440*t):s=48000:d=2",
            "-filter_complex",
            "[0:v][1:v]concat=n=2:v=1:a=0[v]",
            "-map",
            "[v]",
            "-map",
            "2:a",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    );
    let settings = qassa_timeline::Settings { width: 320, height: 180, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[src]).unwrap();
    let clip = e.timeline().tracks[0].clips[0].id.clone();
    let out = dir().join(format!("pro-backwards-{}.mp4", std::process::id()));
    let new = e.reverse_clip(&clip, &out, &mut |_| true).unwrap();
    assert!(e.timeline().clip(&clip).is_none());
    let n = e.timeline().clip(&new).unwrap().clone();
    assert!((n.duration.as_seconds() - 2.0).abs() < 0.1, "same length: {}", n.duration.as_seconds());
    let early = px(&e.render_frame(s(0.3), 320, 180).unwrap(), 0.5, 0.5);
    let late = px(&e.render_frame(s(1.7), 320, 180).unwrap(), 0.5, 0.5);
    assert!(early[2] > 180 && early[0] < 80, "blue first: {early:?}");
    assert!(late[0] > 180 && late[2] < 80, "red last: {late:?}");
    let loud_start = rms(&mix(&e, 0.1, 0.3), 0);
    let quiet_end = rms(&mix(&e, 1.6, 0.3), 0);
    assert!(loud_start > quiet_end * 2.0, "the sound gets quieter: {loud_start} then {quiet_end}");
    assert_eq!(e.editor().undo_label(), Some("Play backwards"));
    assert!(e.undo());
    assert!(e.timeline().clip(&clip).is_some());
    let _ = std::fs::remove_file(out);
}
