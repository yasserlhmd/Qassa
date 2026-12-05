use qassa_timeline::*;

fn s(x: f64) -> Time {
    Time::from_seconds(x)
}

fn key(t: f64, x: f32) -> FocusKey {
    FocusKey { at: s(t), x, y: 0.5 }
}

#[test]
fn focus_moves_in_straight_lines_between_keys() {
    let f = Framing { keys: vec![key(1.0, 0.2), key(3.0, 0.6)] };
    assert_eq!(f.focus_at(s(0.0)), (0.2, 0.5));
    assert!((f.focus_at(s(2.0)).0 - 0.4).abs() < 1e-6);
    assert_eq!(f.focus_at(s(9.0)), (0.6, 0.5));
    assert_eq!(Framing::centre().focus_at(s(5.0)), (0.5, 0.5));
}

#[test]
fn framing_holds_still_through_small_moves_and_pans_to_big_ones() {
    let seen = |t: f64, x: f32| (s(t), Some((x, 0.4)));
    let samples = vec![
        (s(0.0), None), // no face yet: use the first one seen
        seen(0.5, 0.30),
        seen(1.0, 0.33), // a nod: stay
        (s(1.5), None),  // looked away: stay
        seen(2.0, 0.70), // walked right: pan between 1.5 and 2.0
        seen(2.5, 0.72),
    ];
    let f = steady_framing(&samples);
    let xs: Vec<(f64, f32)> = f.keys.iter().map(|k| (k.at.as_seconds(), k.x)).collect();
    assert_eq!(xs, vec![(0.0, 0.30), (1.5, 0.30), (2.0, 0.70)]);
    assert!(f.is_valid());
    // No face at all: look at the middle.
    assert_eq!(steady_framing(&[(s(0.0), None)]), Framing::centre());
}

#[test]
fn cover_crop_fills_the_frame_and_follows_the_focus() {
    // A 1920x1080 picture in a 1080x1920 frame is scaled to 3414x1920.
    let (w, h, x, y) = cover_crop(1920, 1080, 1080, 1920, (0.5, 0.5));
    assert_eq!((w, h, y), (3414, 1920, 0));
    assert_eq!(x, (3414 - 1080) / 2);
    // Looking far left or right stops at the picture's edge.
    assert_eq!(cover_crop(1920, 1080, 1080, 1920, (0.0, 0.5)).2, 0);
    assert_eq!(cover_crop(1920, 1080, 1080, 1920, (1.0, 0.5)).2, 3414 - 1080);
    // Same shape: nothing to crop.
    assert_eq!(cover_crop(1280, 720, 640, 360, (0.9, 0.9)), (640, 360, 0, 0));
}

fn project() -> Editor {
    let mut ed = Editor::new(Timeline::default());
    ed.apply(
        "setup",
        vec![
            Op::SetSettings { settings: Settings { width: 1920, height: 1080, ..Settings::default() } },
            Op::AddAsset {
                asset: Asset {
                    id: "talk".into(),
                    kind: AssetKind::Video,
                    path: "/media/talk.mp4".into(),
                    duration: s(10.0),
                    width: 1920,
                    height: 1080,
                    has_audio: true,
                    audio: Default::default(),
                },
            },
            Op::AddTrack { index: 0, track: Track::new("v1", TrackKind::Video) },
            Op::AddTrack { index: 1, track: Track::new("a1", TrackKind::Audio) },
            Op::InsertClip { track: "v1".into(), clip: Clip::new("c1", "talk", s(0.0), s(0.0), s(10.0)) },
        ],
    )
    .unwrap();
    ed
}

#[test]
fn reframe_is_one_undo_step_and_survives_splits() {
    let mut ed = project();
    let framing = Framing { keys: vec![key(0.0, 0.3), key(6.0, 0.7)] };
    let vertical = Settings { width: 1080, height: 1920, ..ed.timeline().settings.clone() };
    ed.execute(&Command::Reframe { settings: vertical.clone(), framing: vec![("c1".into(), Some(framing.clone()))] }).unwrap();
    assert_eq!(ed.undo_label(), Some("Reframe"));
    assert_eq!(ed.timeline().settings, vertical);
    ed.execute(&Command::Split { clip: "c1".into(), at: s(4.0), new_clip: "c2".into() }).unwrap();
    // Both halves keep the same focus points, in source time.
    let c2 = ed.timeline().clip(&"c2".into()).unwrap();
    assert_eq!(c2.framing.as_ref(), Some(&framing));
    ed.undo();
    ed.undo();
    assert_eq!(ed.timeline().settings.width, 1920);
    assert!(ed.timeline().clip(&"c1".into()).unwrap().framing.is_none());
    // Focus outside the picture is refused.
    let bad = Framing { keys: vec![key(0.0, 1.5)] };
    assert!(ed.execute(&Command::Reframe { settings: vertical, framing: vec![("c1".into(), Some(bad))] }).is_err());
}

#[test]
fn voice_and_ducking_flags_undo_and_round_trip() {
    let mut ed = project();
    ed.execute(&Command::CleanVoice { clips: vec!["c1".into()], clean: true, voice: None }).unwrap();
    assert_eq!(ed.undo_label(), Some("Clean voice"));
    // A preset changes the sound in its own undo step and keeps clean-up on.
    ed.execute(&Command::CleanVoice { clips: vec!["c1".into()], clean: true, voice: Some(qassa_timeline::VoicePreset::Podcast) }).unwrap();
    assert_eq!(ed.timeline().clip(&"c1".into()).unwrap().voice, qassa_timeline::VoicePreset::Podcast);
    assert!(ed.timeline().to_json().contains("podcast"));
    ed.undo();
    assert_eq!(ed.timeline().clip(&"c1".into()).unwrap().voice, qassa_timeline::VoicePreset::Studio);
    ed.execute(&Command::DuckTracks { tracks: vec!["a1".into()], duck: true }).unwrap();
    assert_eq!(ed.undo_label(), Some("Duck music"));
    let tl = ed.timeline().clone();
    assert!(tl.clip(&"c1".into()).unwrap().clean_voice);
    assert!(tl.track(&"a1".into()).unwrap().duck);
    assert_eq!(Timeline::from_json(&tl.to_json()).unwrap(), tl);
    assert!(ed.execute(&Command::DuckTracks { tracks: vec!["nope".into()], duck: true }).is_err());
    ed.undo();
    ed.undo();
    assert!(!ed.timeline().clip(&"c1".into()).unwrap().clean_voice);
    // Old projects without the new fields still open, and new fields stay out of the file when off.
    assert!(!ed.timeline().to_json().contains("cleanVoice"));
    assert!(!ed.timeline().to_json().contains("\"duck\""));
}
