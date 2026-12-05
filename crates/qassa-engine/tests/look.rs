//! Colour looks: what preview and export draw, the small choice pictures,
//! and Auto fix on a dim, orange video.
use qassa_engine::Engine;
use qassa_timeline::{Command, Look, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn dim_orange_video() -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let mp4 = dir.join("dim-orange.mp4");
    if !mp4.exists() {
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=s=320x240:d=1:r=10"])
            .args(["-vf", "eq=brightness=-0.22,colorchannelmixer=rr=1.05:gg=0.9:bb=0.65,format=yuv420p", "-c:v", "libx264"])
            .arg(&mp4)
            .status()
            .unwrap()
            .success());
    }
    mp4
}

fn mean(f: &qassa_media::RgbaFrame) -> [f64; 3] {
    let mut s = [0f64; 3];
    for px in f.data.as_chunks::<4>().0 {
        for c in 0..3 {
            s[c] += px[c] as f64;
        }
    }
    let n = (f.data.len() / 4) as f64;
    [s[0] / n, s[1] / n, s[2] / n]
}

#[test]
fn a_look_colours_the_picture_and_auto_fix_corrects_a_dim_orange_video() {
    let settings = qassa_timeline::Settings { width: 320, height: 240, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    let ids = engine.import(&[&dim_orange_video()]).unwrap();
    let t = Time::from_seconds(0.5);
    let before = mean(&engine.render_frame(t, 320, 240).unwrap());

    let cool = Look { preset: Some("cool".into()), warmth: -0.8, ..Default::default() };
    engine.execute(&Command::SetLook { clips: ids.clone(), look: Some(cool.clone()), each: vec![] }).unwrap();
    let cooled = mean(&engine.render_frame(t, 320, 240).unwrap());
    assert!(cooled[2] > before[2] + 5.0 && cooled[0] < before[0] - 8.0, "{before:?} -> {cooled:?}");
    assert_eq!(engine.editor().undo_label(), Some("Change look"));

    // The choice pictures show the original colours and each look, and change nothing.
    let pics = engine
        .look_previews(t, 96, 96, &[], &[None, Some(Look { light: 0.6, ..Default::default() }), Some(Look { colour: -1.0, ..Default::default() })])
        .unwrap();
    assert_eq!(pics.len(), 3);
    assert!(mean(&pics[1])[1] > mean(&pics[0])[1] + 15.0, "brighter");
    let grey = mean(&pics[2]);
    assert!((grey[0] - grey[2]).abs() < 3.0, "black and white: {grey:?}");
    let o = mean(&pics[0]);
    assert!((o[0] - before[0]).abs() < 4.0 && (o[2] - before[2]).abs() < 4.0, "original colours: {o:?} vs {before:?}");
    assert_eq!(engine.timeline().tracks[0].clips[0].look.as_ref(), Some(&cool));

    // Auto fix brightens and cools it.
    let auto = engine.auto_look(&ids[0]).unwrap();
    assert!(auto.light > 0.15 && auto.warmth < -0.1, "{auto:?}");
    engine.execute(&Command::SetLook { clips: ids.clone(), look: None, each: vec![auto] }).unwrap();
    assert_eq!(engine.editor().undo_label(), Some("Auto fix"));
    let fixed = mean(&engine.render_frame(t, 320, 240).unwrap());
    let luma = |m: [f64; 3]| m[0] * 0.2126 + m[1] * 0.7152 + m[2] * 0.0722;
    assert!(luma(fixed) > luma(before) + 10.0, "{before:?} -> {fixed:?}");
    assert!(fixed[0] - fixed[2] < before[0] - before[2], "less orange");

    // Original colours: the look is gone, one undo step.
    engine.execute(&Command::SetLook { clips: ids.clone(), look: None, each: vec![] }).unwrap();
    assert!(engine.timeline().tracks[0].clips[0].look.is_none());
    assert_eq!(engine.editor().undo_label(), Some("Original colours"));
    let back = mean(&engine.render_frame(t, 320, 240).unwrap());
    assert!((back[0] - before[0]).abs() < 1.0);
}
