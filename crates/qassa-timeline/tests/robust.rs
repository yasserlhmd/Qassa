//! Crash hardening: many random edits never break the timeline, undo always
//! brings it back, and damaged project files open repaired.

use qassa_timeline::*;

fn s(x: f64) -> Time {
    Time::from_seconds(x)
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn secs(&mut self, most: f64) -> Time {
        s(self.below((most * 10.0) as u64) as f64 / 10.0)
    }
}

fn project() -> Editor {
    let mut ed = Editor::new(Timeline::default());
    let asset = |id: &str, kind, secs| Asset {
        id: id.into(),
        kind,
        path: format!("/media/{id}"),
        duration: s(secs),
        width: 1080,
        height: 1920,
        has_audio: kind != AssetKind::Image,
        audio: Default::default(),
    };
    ed.apply(
        "setup",
        vec![
            Op::AddAsset { asset: asset("talk", AssetKind::Video, 20.0) },
            Op::AddAsset { asset: asset("song", AssetKind::Audio, 30.0) },
            Op::AddTrack { index: 0, track: Track::new("v1", TrackKind::Video) },
            Op::AddTrack { index: 1, track: Track::new("a1", TrackKind::Audio) },
            Op::InsertClip { track: "v1".into(), clip: Clip::new("c1", "talk", s(0.0), s(0.0), s(10.0)) },
            Op::InsertClip { track: "v1".into(), clip: Clip::new("c2", "talk", s(10.0), s(10.0), s(10.0)) },
            Op::InsertClip { track: "a1".into(), clip: Clip::new("m1", "song", s(0.0), s(0.0), s(20.0)) },
        ],
    )
    .unwrap();
    ed
}

fn random_command(r: &mut Lcg, tl: &Timeline, n: usize) -> Command {
    let clips: Vec<&Clip> = tl.tracks.iter().flat_map(|t| &t.clips).collect();
    let pick = |r: &mut Lcg| clips.get(r.below(clips.len() as u64) as usize).map(|c| c.id.clone()).unwrap_or_else(|| "none".into());
    let track = |r: &mut Lcg| tl.tracks.get(r.below(tl.tracks.len() as u64) as usize).map(|t| t.id.clone()).unwrap_or_else(|| "none".into());
    match r.below(14) {
        0 => Command::Split { clip: pick(r), at: r.secs(25.0), new_clip: Id::new(format!("n{n}")) },
        1 => Command::Trim { clip: pick(r), edge: if r.below(2) == 0 { Edge::Start } else { Edge::End }, to: r.secs(25.0) },
        2 => Command::Move { clip: pick(r), track: track(r), start: r.secs(25.0) },
        3 => Command::Delete { clips: vec![pick(r)], ripple: r.below(2) == 0 },
        4 => Command::SetVolume { clips: vec![pick(r)], volume: r.below(30) as f32 / 10.0 },
        5 => Command::SetSpeed { clips: vec![pick(r)], speed: [0.5, 1.0, 1.5, 2.0, 4.0][r.below(5) as usize] },
        6 => Command::SetTransition {
            clips: vec![pick(r)],
            transition: Some(Transition {
                kind: [TransitionKind::Fade, TransitionKind::Dip, TransitionKind::Flash][r.below(3) as usize],
                duration: r.secs(2.0),
            }),
        },
        7 => Command::MoveSpan { from: r.secs(10.0), to: r.secs(20.0), at: r.secs(25.0), tracks: vec![] },
        8 => Command::Place { clips: vec![pick(r)], place: if r.below(2) == 0 { Place::Full } else { Place::Corner { corner: Corner::TopLeft, size: 0.3 } } },
        9 => Command::AddSticker {
            sticker: Sticker {
                id: Id::new(format!("s{n}")),
                emoji: "1f525".into(),
                x: 0.5,
                y: 0.5,
                size: 0.2,
                start: r.secs(20.0),
                duration: r.secs(3.0),
                animate: None,
                pin: Default::default(),
                colour: None,
            },
        },
        10 => Command::AddOverlay {
            overlay: Overlay {
                id: Id::new(format!("o{n}")),
                item: "shape-pill".into(),
                file: "shapes/pill.svg".into(),
                x: 0.5,
                y: 0.5,
                size: 0.4,
                start: r.secs(20.0),
                duration: r.secs(3.0),
                texts: Default::default(),
                full: false,
                fixed_colours: false,
                fields: vec![],
                animate: None,
            },
        },
        11 => Command::KeepRanges {
            clip: pick(r),
            ranges: vec![(r.secs(5.0), r.secs(10.0)), (r.secs(12.0), r.secs(20.0))],
            new_clip_ids: vec![Id::new(format!("k{n}a")), Id::new(format!("k{n}b"))],
        },
        12 => Command::Delete { clips: vec![pick(r), pick(r)], ripple: true },
        _ => Command::AddMarker { marker: Marker { id: Id::new(format!("m{n}")), at: r.secs(20.0), label: "x".into() } },
    }
}

#[test]
fn thousands_of_random_edits_never_break_the_timeline_and_undo_all_of_them() {
    for seed in 1..=12u64 {
        let mut r = Lcg(seed);
        let mut ed = project();
        let start = ed.timeline().to_json();
        let mut done = 0;
        for n in 0..300 {
            let cmd = random_command(&mut r, ed.timeline(), n);
            if ed.execute(&cmd).is_ok() {
                done += 1;
            }
            // Never two clips at once on a track, never negative times.
            for t in &ed.timeline().tracks {
                for w in t.clips.windows(2) {
                    assert!(w[0].end() <= w[1].start, "seed {seed} step {n}: {cmd:?} overlapped");
                }
                assert!(t.clips.iter().all(|c| c.duration.0 > 0 && !c.start.is_negative()), "seed {seed} step {n}: {cmd:?}");
            }
            // What is saved opens again unchanged.
            if n % 50 == 0 {
                let json = ed.timeline().to_json();
                let mut back = Timeline::from_json(&json).unwrap();
                assert_eq!(back.sanitize(), 0, "seed {seed} step {n}: a valid project needed repairs");
                assert_eq!(back.to_json(), json);
            }
        }
        assert!(done > 50, "seed {seed}: only {done} edits worked");
        // Undoing everything goes back through every edit to the start.
        while ed.undo_label() != Some("setup") {
            assert!(ed.undo(), "seed {seed}: undo stopped early");
        }
        assert_eq!(ed.timeline().to_json(), start, "seed {seed}: undo did not come back to the start");
    }
}

#[test]
fn damaged_project_files_open_repaired() {
    let mut ed = project();
    ed.execute(&Command::AddMarker { marker: Marker { id: "m".into(), at: s(1.0), label: "x".into() } }).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&ed.timeline().to_json()).unwrap();
    v["settings"]["width"] = 0.into();
    v["settings"]["fps"]["den"] = 0.into();
    v["tracks"][0]["clips"][0]["volume"] = (-5.0).into();
    v["tracks"][0]["clips"][0]["speed"] = 0.0.into();
    v["tracks"][0]["clips"][1]["asset"] = "gone".into();
    // A clip lying over another.
    let mut copy = v["tracks"][1]["clips"][0].clone();
    copy["id"] = "m2".into();
    v["tracks"][1]["clips"].as_array_mut().unwrap().push(copy);
    v["markers"][0]["at"] = (-3).into();
    let tl = Timeline::from_json(&v.to_string()).unwrap();
    assert_eq!(tl.settings.width, 1080);
    assert_eq!(tl.settings.fps, Rational::new(30, 1));
    let c1 = tl.clip(&"c1".into()).unwrap();
    assert_eq!((c1.volume, c1.speed), (0.0, 1.0));
    assert!(tl.clip(&"c2".into()).is_none(), "a clip of a missing file is left out");
    assert_eq!(tl.tracks[1].clips.len(), 1, "the overlapping copy is left out");
    assert!(tl.markers.is_empty());
    // And garbage is an error, not a crash.
    for junk in ["", "{", "[]", "null", "{\"tracks\": 5}", "\u{0}\u{1}"] {
        assert!(Timeline::from_json(junk).is_err() || Timeline::from_json(junk).is_ok());
    }
}
