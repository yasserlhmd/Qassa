//! The advanced tools: speed curves, 3D layers, colour steps, particles,
//! words pinned to a moving thing, nested clips and plugins.
use qassa_engine::{AudioMixer, Engine};
use qassa_timeline::{
    Command, GradeNode, Look, Motion, MotionKey, ParticleKind, Particles, Pick, PickPreset, PluginUse, Ramp, RampPreset, Time, Title, TitleLook,
};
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
    made(&format!("adv-{name}.mp4"), &["-f", "lavfi", "-i", &format!("color=c={c}:size=320x180:rate=30:duration=4"), "-c:v", "libx264", "-pix_fmt", "yuv420p"])
}

/// A white square moving left to right over grey, 4 s, with a tone.
fn moving() -> PathBuf {
    made(
        "adv-moving.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x404040:size=320x180:rate=30:duration=4",
            "-f",
            "lavfi",
            "-i",
            "color=c=white:size=24x24:rate=30:duration=4",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:duration=4:sample_rate=48000",
            "-filter_complex",
            "[0][1]overlay=x='40+t*50':y=78[v]",
            "-map",
            "[v]",
            "-map",
            "2",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    )
}

fn px(f: &qassa_media::RgbaFrame, x: f32, y: f32) -> [u8; 3] {
    let (x, y) = ((x * f.width as f32) as usize, (y * f.height as f32) as usize);
    let i = (y * f.width as usize + x) * 4;
    [f.data[i], f.data[i + 1], f.data[i + 2]]
}

fn engine() -> Engine {
    let settings = qassa_timeline::Settings { width: 320, height: 180, ..Default::default() };
    Engine::new(qassa_timeline::Timeline { settings, ..Default::default() })
}

fn first_clip(e: &Engine) -> qassa_timeline::Clip {
    e.timeline().tracks.iter().find(|t| !t.clips.is_empty()).unwrap().clips[0].clone()
}

fn mix(e: &Engine, from: f64, len: f64) -> Vec<f32> {
    let mut mixer = AudioMixer::new(e.timeline().clone(), 48_000);
    let mut out = vec![0f32; (len * 48_000.0) as usize * 2];
    mixer.mix((from * 48_000.0) as i64, &mut out);
    out
}

fn rms(buf: &[f32]) -> f32 {
    (buf.iter().map(|x| x * x).sum::<f32>() / buf.len().max(1) as f32).sqrt()
}

#[test]
fn a_speed_curve_slows_the_middle_and_keeps_the_same_footage() {
    let mut e = engine();
    e.import(&[moving()]).unwrap();
    let c = first_clip(&e);
    let ramp = Ramp::preset(RampPreset::SlowMiddle, c.source_in, c.source_out());
    e.execute(&Command::SetRamp { clip: c.id.clone(), ramp: Some(ramp) }).unwrap();
    let r = first_clip(&e);
    assert!(r.duration > c.duration + s(1.0), "slow motion makes it longer: {:?}", r.duration);
    assert!((r.source_out().0 - c.source_out().0).abs() < Time::from_seconds(0.05).0, "same footage");
    assert_eq!(e.editor().undo_label(), Some("Speed curve"));
    // The sound follows the picture (tape-like), still there.
    assert!(rms(&mix(&e, r.duration.as_seconds() * 0.5, 0.2)) > 0.01);
    e.render_frame(Time(r.duration.0 / 2), 320, 180).unwrap();
    e.execute(&Command::SetRamp { clip: c.id.clone(), ramp: None }).unwrap();
    assert_eq!(first_clip(&e).duration, c.duration);
}

#[test]
fn a_3d_tilt_shows_the_picture_as_a_card_in_depth() {
    let mut e = engine();
    e.import(&[colour("red", "red")]).unwrap();
    let c = first_clip(&e);
    let flat = e.render_frame(s(0.5), 320, 180).unwrap();
    assert!(px(&flat, 0.02, 0.5)[0] > 200);
    let key = MotionKey { tilt_y: 60.0, depth: 0.5, ..MotionKey::at(c.source_in) };
    e.execute(&Command::SetMotion { clip: c.id.clone(), motion: Some(Motion { keys: vec![key] }) }).unwrap();
    let card = e.render_frame(s(0.5), 320, 180).unwrap();
    assert!(px(&card, 0.5, 0.5)[0] > 200, "the middle still shows the card");
    assert!(px(&card, 0.02, 0.5)[0] < 40, "turned away, the edges show black: {:?}", px(&card, 0.02, 0.5));
}

#[test]
fn a_colour_step_on_the_sky_changes_blue_and_leaves_red() {
    let mut e = engine();
    e.import(&[colour("sky", "0x6aa0e6"), colour("red2", "0xc83030")]).unwrap();
    let ids: Vec<_> = e.timeline().tracks[0].clips.iter().map(|c| c.id.clone()).collect();
    let before_sky = px(&e.render_frame(s(0.5), 320, 180).unwrap(), 0.5, 0.5);
    let before_red = px(&e.render_frame(s(4.5), 320, 180).unwrap(), 0.5, 0.5);
    let step = GradeNode { pick: Some(Pick::preset(PickPreset::Sky)), hue: 40.0, saturation: 0.5, ..Default::default() };
    let look = Look { nodes: vec![step], ..Look::default() };
    e.execute(&Command::SetLook { clips: ids, look: Some(look), each: vec![] }).unwrap();
    let after_sky = px(&e.render_frame(s(0.5), 320, 180).unwrap(), 0.5, 0.5);
    let after_red = px(&e.render_frame(s(4.5), 320, 180).unwrap(), 0.5, 0.5);
    assert_ne!(before_sky, after_sky, "the sky changed");
    let diff: i32 = (0..3).map(|i| (before_red[i] as i32 - after_red[i] as i32).abs()).sum();
    assert!(diff <= 6, "red stayed: {before_red:?} -> {after_red:?}");
}

#[test]
fn particles_show_over_the_picture_for_their_time() {
    let mut e = engine();
    e.import(&[colour("black", "black")]).unwrap();
    let lit = |e: &mut Engine, t: f64| e.render_frame(s(t), 320, 180).unwrap().data.chunks(4).filter(|p| p[0] > 60 || p[1] > 60 || p[2] > 60).count();
    assert_eq!(lit(&mut e, 1.0), 0);
    let p = Particles { amount: 1.0, ..Particles::new("p1", ParticleKind::Confetti, s(0.5), s(2.0)) };
    e.execute(&Command::AddParticles { particles: p }).unwrap();
    assert!(lit(&mut e, 1.5) > 50, "confetti shows");
    assert_eq!(lit(&mut e, 3.0), 0, "and is gone after");
    assert_eq!(e.editor().undo_label(), Some("Add particles"));
}

#[test]
fn a_pinned_title_follows_the_moving_square() {
    let mut e = engine();
    e.import(&[moving()]).unwrap();
    let title = Title { id: "t1".into(), text: "Look".into(), start: s(0.5), duration: s(2.5), look: TitleLook::Note, motion: Default::default(), pin: None };
    e.execute(&Command::AddTitle { title }).unwrap();
    // The square's middle at 0.5 s: x = 40 + 25 + 12 = 77 px of 320, y = 90 of 180.
    let pin = e.pin_to(&"t1".into(), Some((77.0 / 320.0, 0.5)), false, &mut |_| true).unwrap();
    let (x0, _) = pin.at(s(0.5));
    let (x1, _) = pin.at(s(2.5));
    // 2 s later the square moved 100 px right.
    assert!((x1 - x0 - 100.0 / 320.0).abs() < 0.04, "followed: {x0} -> {x1}");
    assert_eq!(e.editor().undo_label(), Some("Pin to moving object"));
    // Or whatever moves most, without a click.
    let pin = e.pin_to(&"t1".into(), None, false, &mut |_| true).unwrap();
    assert!(pin.at(s(2.5)).0 > pin.at(s(0.5)).0 + 0.2);
}

#[test]
fn grouped_clips_draw_and_sound_as_before_and_open_back_out() {
    let mut e = engine();
    e.import(&[moving()]).unwrap();
    let top = e.add_on_top(colour("blue", "blue"), Time::ZERO).unwrap();
    let base = e.timeline().tracks.iter().find(|t| t.name == "Video 1").unwrap().clips[0].id.clone();
    let before = e.render_frame(s(1.0), 320, 180).unwrap();
    let sound_before = rms(&mix(&e, 1.0, 0.2));
    let g = e.group_clips(&[base.clone(), top.clone()], "Intro").unwrap();
    assert_eq!(e.editor().undo_label(), Some("Group clips"));
    let clips: Vec<_> = e.timeline().tracks.iter().flat_map(|t| &t.clips).collect();
    assert_eq!(clips.len(), 1, "one clip for the whole group");
    let after = e.render_frame(s(1.0), 320, 180).unwrap();
    let diff = before.data.iter().zip(&after.data).filter(|(a, b)| (**a as i32 - **b as i32).abs() > 8).count();
    assert!(diff < before.data.len() / 50, "the group looks the same ({diff} bytes differ)");
    assert!((rms(&mix(&e, 1.0, 0.2)) - sound_before).abs() < sound_before * 0.1, "and sounds the same");
    // Colouring the group colours all of it.
    let mono = Look { colour: -1.0, ..Look::default() };
    e.execute(&Command::SetLook { clips: vec![g.clone()], look: Some(mono), each: vec![] }).unwrap();
    let grey = px(&e.render_frame(s(1.0), 320, 180).unwrap(), 0.9, 0.9);
    assert!((grey[0] as i32 - grey[2] as i32).abs() < 10, "the blue corner went grey too: {grey:?}");
    // Speed belongs to the clips inside.
    assert!(e.execute(&Command::SetSpeed { clips: vec![g.clone()], speed: 2.0 }).is_err());
    let back = e.ungroup(&g).unwrap();
    assert_eq!(back.len(), 2);
    assert_eq!(e.timeline().tracks.iter().flat_map(|t| &t.clips).count(), 2);
    assert!(e.undo() && e.undo() && e.undo());
}

#[test]
fn plugins_change_the_picture_and_the_sound() {
    let mut e = engine();
    e.import(&[moving()]).unwrap();
    let c = first_clip(&e);
    let plain = e.render_frame(s(1.0), 320, 180).unwrap();
    let use_tv = PluginUse { id: "qassa.scanlines".into(), values: vec![1.0, 1.0], off: false };
    let use_echo = PluginUse { id: "qassa.echo".into(), values: vec![200.0, 0.5, 1.0], off: false };
    e.execute(&Command::SetPlugins { clips: vec![c.id.clone()], plugins: vec![use_tv, use_echo] }).unwrap();
    assert_eq!(e.editor().undo_label(), Some("Plugins"));
    let tv = e.render_frame(s(1.0), 320, 180).unwrap();
    let dark_rows = (0..180).filter(|y| px(&tv, 0.1, *y as f32 / 180.0) == [0, 0, 0]).count();
    assert!(dark_rows > 60, "every other row is black: {dark_rows}");
    assert!(px(&plain, 0.1, 0.5)[0] > 40);
    // The echo makes the sound louder where it repeats.
    let dry = {
        let mut d = engine();
        d.import(&[moving()]).unwrap();
        rms(&mix(&d, 1.0, 0.5))
    };
    let wet = rms(&mix(&e, 1.0, 0.5));
    assert!((wet - dry).abs() > dry * 0.05, "echo changes the sound: {dry} -> {wet}");
    // An unknown plugin is simply left out.
    e.execute(&Command::SetPlugins { clips: vec![c.id], plugins: vec![PluginUse { id: "nobody.nothing".into(), values: vec![], off: false }] }).unwrap();
    e.render_frame(s(1.0), 320, 180).unwrap();
}

#[test]
fn a_pinned_title_follows_a_square_in_a_bigger_frame() {
    let path = made(
        "adv-moving-big.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x404040:size=640x360:rate=30:duration=4",
            "-f",
            "lavfi",
            "-i",
            "color=c=white:size=48x48:rate=30:duration=4",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:duration=4",
            "-filter_complex",
            "[0][1]overlay=x='80+t*100':y=156[v]",
            "-map",
            "[v]",
            "-map",
            "2",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
    );
    let settings = qassa_timeline::Settings { width: 1920, height: 1080, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[path]).unwrap();
    let title = Title { id: "t1".into(), text: "Look".into(), start: s(0.2), duration: s(3.0), look: TitleLook::Note, motion: Default::default(), pin: None };
    e.execute(&Command::AddTitle { title }).unwrap();
    let pin = e.pin_to(&"t1".into(), None, false, &mut |_| true).unwrap();
    let (a, b) = (pin.keys.first().unwrap(), pin.keys.last().unwrap());
    // From x = 124 px of 640 to 424 px: the small video fills the big frame.
    assert!((a.x - 124.0 / 640.0).abs() < 0.05 && (b.x - 424.0 / 640.0).abs() < 0.06, "{} -> {} ({} keys)", a.x, b.x, pin.keys.len());
}
