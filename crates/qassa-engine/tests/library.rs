//! Library items drawn on the picture through the timeline.

use qassa_engine::Engine;
use qassa_timeline::{Command, Overlay, OverlayField, Time};

fn overlay(id: &str, item: &str, file: &str, full: bool, words: &[(&str, &str)]) -> Overlay {
    Overlay {
        id: id.into(),
        item: item.into(),
        file: file.into(),
        x: 0.5,
        y: 0.8,
        size: 0.85,
        start: Time::ZERO,
        duration: Time::from_seconds(3.0),
        texts: words.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        full,
        fixed_colours: false,
        fields: vec![OverlayField { id: "text".into(), max_lines: 2, w: 800.0, size: 110.0 }],
        animate: None,
    }
}

fn save(name: &str, f: &qassa_media::RgbaFrame) {
    if let Some(dir) = std::env::var_os("QASSA_SHOTS") {
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.png")), qassa_engine::export_png(f).unwrap()).unwrap();
    }
}

#[test]
fn a_card_covers_the_frame_and_a_lower_third_sits_low() {
    let settings = qassa_timeline::Settings { width: 360, height: 640, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    let blank = e.render_frame(Time::from_seconds(1.0), 360, 640).unwrap();
    e.execute(&Command::AddOverlay { overlay: overlay("c", "card-time-later-sunny", "cards/time-later-sunny.svg", true, &[("text", "بعد ألف سنة")]) }).unwrap();
    let card = e.render_frame(Time::from_seconds(1.0), 360, 640).unwrap();
    save("library-card-ar", &card);
    // Yellow everywhere near the corners.
    let px = |f: &qassa_media::RgbaFrame, x: u32, y: u32| f.data[((y * f.width + x) * 4) as usize..][..3].to_vec();
    assert_ne!(px(&card, 10, 10), px(&blank, 10, 10));
    assert_eq!(e.editor().undo_label(), Some("Add from library"));
    e.execute(&Command::RemoveOverlay { id: "c".into() }).unwrap();
    let mut lower = overlay("l", "holder-lower-third-bar", "text-holders/lower-third-bar.svg", false, &[("name", "Yaser"), ("role", "Maker of Qassa")]);
    lower.fields = vec![];
    e.execute(&Command::AddOverlay { overlay: lower }).unwrap();
    let f = e.render_frame(Time::from_seconds(1.0), 360, 640).unwrap();
    save("library-lower-third", &f);
    assert_eq!(px(&f, 180, 60), px(&blank, 180, 60), "top untouched");
    assert!((480..560).any(|y| px(&f, 180, y) != px(&blank, 180, y)), "something drawn low");
    // Intros move: two moments differ.
    e.execute(&Command::AddOverlay { overlay: overlay("i", "intro-minimal-underline", "intros/minimal-underline.json", true, &[("title", "Hello")]) }).unwrap();
    let a = e.render_frame(Time::from_seconds(0.2), 360, 640).unwrap();
    let b = e.render_frame(Time::from_seconds(1.5), 360, 640).unwrap();
    save("library-intro", &b);
    assert_ne!(a.data, b.data);
}

#[test]
fn sounds_that_overlap_stack_on_another_effects_track() {
    let mut e = Engine::new(qassa_timeline::Timeline::default());
    let whoosh = qassa_engine::overlays::library_dir().join("sounds/whoosh-soft.ogg");
    e.add_sound_at(&whoosh, Time::ZERO).unwrap();
    e.add_sound_at(&whoosh, Time::from_seconds(0.1)).unwrap();
    e.add_sound_at(&whoosh, Time::from_seconds(10.0)).unwrap();
    let names: Vec<(String, usize)> = e.timeline().tracks.iter().map(|t| (t.name.clone(), t.clips.len())).collect();
    assert_eq!(names, vec![("Sound effects".to_string(), 2), ("Sound effects 2".to_string(), 1)]);
    assert_eq!(e.timeline().assets.len(), 1, "one file, used three times");
}

#[test]
fn a_card_shows_on_its_very_first_frame() {
    let settings = qassa_timeline::Settings { width: 180, height: 320, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    let mut o = overlay("c", "card-time-later-sunny", "cards/time-later-sunny.svg", true, &[]);
    o.start = Time::from_seconds(1.0);
    e.execute(&Command::AddOverlay { overlay: o }).unwrap();
    let f = e.render_frame(Time::from_seconds(1.0), 180, 320).unwrap();
    assert!(f.data[0] > 200 && f.data[1] > 150, "yellow at once: {:?}", &f.data[..3]);
}

#[test]
fn a_small_item_can_keep_wiggling() {
    let settings = qassa_timeline::Settings { width: 320, height: 180, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    let mut o = overlay("w", "cta-follow", "ctas/follow.svg", false, &[]);
    o.size = 0.4;
    o.y = 0.5;
    o.duration = Time::from_seconds(3.0);
    o.animate = Some(qassa_timeline::Animate::Wiggle);
    e.execute(&Command::AddOverlay { overlay: o }).unwrap();
    let a = e.render_frame(Time::from_seconds(1.0), 320, 180).unwrap();
    let b = e.render_frame(Time::from_seconds(1.125), 320, 180).unwrap();
    assert_ne!(a.data, b.data, "it turns while it shows");
}
