use qassa_timeline::*;

fn s(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

/// One 60 s talking-head video, a music file, a video track and an audio track.
fn project() -> Editor {
    let mut ed = Editor::new(Timeline::default());
    ed.apply(
        "setup",
        vec![
            Op::AddAsset {
                asset: Asset {
                    id: "talk".into(),
                    kind: AssetKind::Video,
                    path: "/media/talk.mp4".into(),
                    duration: s(60.0),
                    width: 1080,
                    height: 1920,
                    has_audio: true,
                    audio: Default::default(),
                },
            },
            Op::AddAsset {
                asset: Asset {
                    id: "music".into(),
                    kind: AssetKind::Audio,
                    path: "/media/music.opus".into(),
                    duration: s(120.0),
                    width: 0,
                    height: 0,
                    has_audio: true,
                    audio: Default::default(),
                },
            },
            Op::AddTrack { index: 0, track: Track::new("v1", TrackKind::Video) },
            Op::AddTrack { index: 1, track: Track::new("a1", TrackKind::Audio) },
            Op::InsertClip { track: "v1".into(), clip: Clip::new("c1", "talk", s(0.0), s(0.0), s(10.0)) },
            Op::InsertClip { track: "v1".into(), clip: Clip::new("c2", "talk", s(10.0), s(20.0), s(10.0)) },
            Op::InsertClip { track: "a1".into(), clip: Clip::new("m1", "music", s(0.0), s(0.0), s(20.0)) },
        ],
    )
    .unwrap();
    ed
}

fn starts(ed: &Editor, track: &str) -> Vec<(String, f64, f64)> {
    ed.timeline().track(&track.into()).unwrap().clips.iter().map(|c| (c.id.0.clone(), c.start.as_seconds(), c.duration.as_seconds())).collect()
}

#[test]
fn split_then_undo_redo() {
    let mut ed = project();
    let before = ed.timeline().clone();
    ed.execute(&Command::Split { clip: "c1".into(), at: s(4.0), new_clip: "c1b".into() }).unwrap();
    assert_eq!(starts(&ed, "v1"), vec![("c1".into(), 0.0, 4.0), ("c1b".into(), 4.0, 6.0), ("c2".into(), 10.0, 10.0)]);
    assert_eq!(ed.timeline().clip(&"c1b".into()).unwrap().source_in, s(4.0));

    assert!(ed.undo());
    assert_eq!(ed.timeline(), &before);
    assert!(ed.redo());
    assert_eq!(starts(&ed, "v1").len(), 3);
}

#[test]
fn overlap_is_rejected_and_nothing_changes() {
    let mut ed = project();
    let before = ed.timeline().clone();
    let rev = ed.revision();
    let err = ed.execute(&Command::Move { clip: "c1".into(), track: "v1".into(), start: s(5.0) }).unwrap_err();
    assert!(matches!(err, EditError::Overlap { .. }));
    assert_eq!(ed.timeline(), &before);
    assert_eq!(ed.revision(), rev);
}

#[test]
fn failed_multi_op_rolls_back() {
    let mut ed = project();
    let before = ed.timeline().clone();
    let err = ed
        .apply(
            "two moves",
            vec![
                Op::MoveClip { clip: "c2".into(), track: "v1".into(), start: s(30.0) },
                // This one fails: c1 would run past the end of the media.
                Op::SetClipRange { clip: "c1".into(), start: s(0.0), source_in: s(55.0), duration: s(10.0) },
            ],
        )
        .unwrap_err();
    assert_eq!(err, EditError::BeyondMedia("c1".into()));
    assert_eq!(ed.timeline(), &before, "first op must be rolled back");
    assert!(!ed.can_undo() || ed.undo_label() == Some("setup"));
}

#[test]
fn trim_both_edges() {
    let mut ed = project();
    ed.execute(&Command::Trim { clip: "c2".into(), edge: Edge::Start, to: s(12.0) }).unwrap();
    let c2 = ed.timeline().clip(&"c2".into()).unwrap().clone();
    assert_eq!((c2.start, c2.source_in, c2.duration), (s(12.0), s(22.0), s(8.0)));
    ed.execute(&Command::Trim { clip: "c2".into(), edge: Edge::End, to: s(15.0) }).unwrap();
    assert_eq!(ed.timeline().clip(&"c2".into()).unwrap().duration, s(3.0));
    // Extending the start before the source begins is refused.
    let err = ed.execute(&Command::Trim { clip: "c1".into(), edge: Edge::Start, to: s(-1.0) }).unwrap_err();
    assert!(matches!(err, EditError::NegativeTime(_)));
}

#[test]
fn ripple_delete_closes_the_gap() {
    let mut ed = project();
    ed.execute(&Command::Delete { clips: vec!["c1".into()], ripple: true }).unwrap();
    assert_eq!(starts(&ed, "v1"), vec![("c2".into(), 0.0, 10.0)]);
    // Other tracks are untouched.
    assert_eq!(starts(&ed, "a1"), vec![("m1".into(), 0.0, 20.0)]);
    ed.undo();
    assert_eq!(starts(&ed, "v1").len(), 2);
}

#[test]
fn keep_ranges_removes_silences() {
    let mut ed = project();
    // c1 shows source 0..10 s; keep 0..2, 3..5 and 8..10 (silences at 2..3 and 5..8).
    ed.execute(&Command::KeepRanges {
        clip: "c1".into(),
        ranges: vec![(s(0.0), s(2.0)), (s(3.0), s(5.0)), (s(8.0), s(10.0))],
        new_clip_ids: vec!["c1-2".into(), "c1-3".into()],
    })
    .unwrap();
    assert_eq!(starts(&ed, "v1"), vec![("c1".into(), 0.0, 2.0), ("c1-2".into(), 2.0, 2.0), ("c1-3".into(), 4.0, 2.0), ("c2".into(), 6.0, 10.0),]);
    assert_eq!(ed.undo_label(), Some("Cut out parts"));
    ed.undo();
    assert_eq!(starts(&ed, "v1"), vec![("c1".into(), 0.0, 10.0), ("c2".into(), 10.0, 10.0)]);
}

#[test]
fn audio_only_asset_cannot_go_on_video_track() {
    let mut ed = project();
    let err = ed.apply("bad", vec![Op::InsertClip { track: "v1".into(), clip: Clip::new("x", "music", s(30.0), s(0.0), s(5.0)) }]).unwrap_err();
    assert!(matches!(err, EditError::WrongTrackKind { .. }));
}

#[test]
fn locked_track_refuses_edits() {
    let mut ed = project();
    ed.apply("lock", vec![Op::SetTrackProps { track: "v1".into(), name: "Main".into(), muted: false, hidden: false, locked: true }]).unwrap();
    let err = ed.execute(&Command::Delete { clips: vec!["c1".into()], ripple: false }).unwrap_err();
    assert_eq!(err, EditError::TrackLocked("v1".into()));
}

#[test]
fn asset_in_use_cannot_be_removed() {
    let mut ed = project();
    let err = ed.apply("rm", vec![Op::RemoveAsset { asset: "talk".into() }]).unwrap_err();
    assert!(matches!(err, EditError::AssetInUse(..)));
}

#[test]
fn json_round_trip_and_shape() {
    let ed = project();
    let json = ed.timeline().to_json();
    assert!(json.contains(&format!("\"formatVersion\": {FORMAT_VERSION}")), "{json}");
    assert!(json.contains("\"sourceIn\""));
    let back = Timeline::from_json(&json).unwrap();
    assert_eq!(&back, ed.timeline());
}

#[test]
fn commands_are_json_for_the_ui_and_ai() {
    let cmd: Command = serde_json::from_str(r#"{"command":"split","clip":"c1","at":2822400000,"newClip":"c1b"}"#).unwrap();
    assert_eq!(cmd, Command::Split { clip: "c1".into(), at: s(4.0), new_clip: "c1b".into() });
    let op = serde_json::to_string(&Op::RemoveClip { clip: "c1".into() }).unwrap();
    assert_eq!(op, r#"{"op":"removeClip","clip":"c1"}"#);
}

#[test]
fn new_edit_clears_redo() {
    let mut ed = project();
    ed.execute(&Command::Delete { clips: vec!["c2".into()], ripple: false }).unwrap();
    ed.undo();
    assert!(ed.can_redo());
    ed.execute(&Command::Trim { clip: "c1".into(), edge: Edge::End, to: s(5.0) }).unwrap();
    assert!(!ed.can_redo());
}

#[test]
fn volume_changes_several_clips_in_one_step() {
    let mut ed = project();
    ed.execute(&Command::SetVolume { clips: vec!["c1".into(), "m1".into()], volume: 0.3 }).unwrap();
    let vol = |ed: &Editor, id: &str| ed.timeline().clip(&id.into()).unwrap().volume;
    assert_eq!((vol(&ed, "c1"), vol(&ed, "c2"), vol(&ed, "m1")), (0.3, 1.0, 0.3));
    assert_eq!(ed.undo_label(), Some("Change volume"));
    assert!(ed.undo());
    assert_eq!((vol(&ed, "c1"), vol(&ed, "m1")), (1.0, 1.0));
    // Too loud is refused and nothing changes.
    assert!(ed.execute(&Command::SetVolume { clips: vec!["c1".into()], volume: 9.0 }).is_err());
    assert_eq!(vol(&ed, "c1"), 1.0);
}

#[test]
fn excerpt_is_a_moment_as_its_own_project() {
    let s = |x: f64| Time::from_seconds(x);
    let mut tl = Timeline::default();
    for (id, kind) in [("v", AssetKind::Video), ("m", AssetKind::Audio)] {
        tl.assets.insert(
            id.into(),
            Asset { id: id.into(), kind, path: format!("/{id}"), duration: s(100.0), width: 1920, height: 1080, has_audio: true, audio: Default::default() },
        );
    }
    let mut v = Track::new("v1", TrackKind::Video);
    v.clips.push(Clip::new("a", "v", s(0.0), s(10.0), s(20.0))); // 0..20 on the timeline
    v.clips.push(Clip::new("b", "v", s(20.0), s(50.0), s(30.0))); // 20..50
    let mut m = Track::new("a1", TrackKind::Audio);
    m.duck = true;
    m.clips.push(Clip::new("c", "m", s(60.0), s(0.0), s(10.0))); // outside
    tl.tracks = vec![v, m];
    tl.transcripts.insert("v".into(), Transcript { language: "en".into(), words: vec![Word::new("hi", s(1.0), s(2.0))] });
    tl.transcripts.insert("m".into(), Transcript { language: "en".into(), words: vec![Word::new("la", s(1.0), s(2.0))] });

    let ex = tl.excerpt(s(15.0), s(30.0));
    let clips = &ex.tracks[0].clips;
    assert_eq!(clips.len(), 2);
    assert_eq!((clips[0].start, clips[0].source_in, clips[0].duration), (s(0.0), s(25.0), s(5.0)));
    assert_eq!((clips[1].start, clips[1].source_in, clips[1].duration), (s(5.0), s(50.0), s(10.0)));
    assert!(ex.tracks[1].clips.is_empty() && ex.tracks[1].duck);
    assert_eq!(ex.duration(), s(15.0));
    assert!(ex.assets.contains_key(&Id::from("v")) && !ex.assets.contains_key(&Id::from("m")));
    assert_eq!(ex.transcripts.len(), 1);
    assert!(Timeline::from_json(&ex.to_json()).is_ok());
    assert!(tl.excerpt(s(5.0), s(5.0)).tracks.iter().all(|t| t.clips.is_empty()));
}

#[test]
fn a_part_moves_earlier_or_later_and_nothing_is_lost() {
    let mut ed = project();
    // Lift 12..16 s of the talk to the very start; the music stays put.
    ed.execute(&Command::MoveSpan { from: s(12.0), to: s(16.0), at: s(0.0), tracks: vec!["v1".into()] }).unwrap();
    assert_eq!(ed.timeline().clip(&"c1".into()).unwrap().start, s(4.0));
    // What was 12..16 now plays first and shows the same source (32..36 s).
    let first = ed.timeline().track(&"v1".into()).unwrap().clips[0].clone();
    assert_eq!((first.start, first.source_in, first.duration), (s(0.0), s(22.0), s(4.0)));
    let total: f64 = starts(&ed, "v1").iter().map(|c| c.2).sum();
    assert_eq!(total, 20.0);
    assert_eq!(starts(&ed, "a1"), vec![("m1".into(), 0.0, 20.0)]);
    assert_eq!(ed.undo_label(), Some("Move part"));
    assert!(ed.undo());
    assert_eq!(starts(&ed, "v1"), vec![("c1".into(), 0.0, 10.0), ("c2".into(), 10.0, 10.0)]);

    // Move 2..5 s to after 15 s: 5..15 slides left, the part ends at 15.
    ed.execute(&Command::MoveSpan { from: s(2.0), to: s(5.0), at: s(15.0), tracks: vec![] }).unwrap();
    let tl = ed.timeline();
    let at = |t: f64| tl.tracks[0].clips.iter().find(|c| c.start <= s(t) && s(t) < c.end()).map(|c| (c.source_in + (s(t) - c.start)).as_seconds());
    assert_eq!(at(12.5), Some(2.5), "the moved part sits at 12..15");
    assert_eq!(at(2.0), Some(5.0), "what followed it slid left");
    assert_eq!(at(15.0), Some(25.0), "after the landing point nothing changed");
    // With no tracks named, the music moved along with the picture.
    assert_eq!(ed.timeline().track(&"a1".into()).unwrap().clips.len(), 4);
}

fn title(id: &str, text: &str, start: f64) -> Title {
    Title { id: id.into(), text: text.into(), start: s(start), duration: s(2.0), look: TitleLook::Hook, motion: Default::default(), pin: Default::default() }
}

#[test]
fn titles_are_added_edited_removed_and_undone() {
    let mut ed = project();
    ed.execute(&Command::AddTitle { title: title("t1", "Watch this", 5.0) }).unwrap();
    ed.execute(&Command::AddTitle { title: title("t2", "First", 1.0) }).unwrap();
    let ids: Vec<_> = ed.timeline().titles.iter().map(|t| t.id.0.clone()).collect();
    assert_eq!(ids, ["t2", "t1"], "kept in time order");
    assert!(ed.timeline().titles[0].shows_at(s(2.5)) && !ed.timeline().titles[0].shows_at(s(3.0)));
    ed.execute(&Command::EditTitle { title: Title { look: TitleLook::Banner, ..title("t1", "Watch this!", 6.0) } }).unwrap();
    assert_eq!(ed.timeline().titles[1].text, "Watch this!");
    assert!(ed.execute(&Command::AddTitle { title: title("t1", "again", 0.0) }).is_err(), "ids are unique");
    assert!(ed.execute(&Command::AddTitle { title: title("t3", "  ", 0.0) }).is_err(), "empty text");
    ed.execute(&Command::RemoveTitle { id: "t2".into() }).unwrap();
    assert_eq!(ed.timeline().titles.len(), 1);
    assert_eq!(ed.undo_label(), Some("Remove title"));
    assert!(ed.undo() && ed.undo());
    assert_eq!(ed.timeline().titles[1].text, "Watch this");
    // Old projects without titles still open, and new ones round-trip.
    let back = Timeline::from_json(&ed.timeline().to_json()).unwrap();
    assert_eq!(&back, ed.timeline());
}

#[test]
fn titles_follow_the_picture_when_parts_are_cut() {
    let mut ed = project();
    for (id, at) in [("a", 5.0), ("b", 12.0), ("c", 3.0)] {
        ed.execute(&Command::AddTitle { title: title(id, id, at) }).unwrap();
    }
    // Cut 2..4 s of the talk: everything after slides 2 s left.
    ed.execute(&Command::CutSource { cuts: vec![AssetCuts { asset: "talk".into(), ranges: vec![(s(2.0), s(4.0))] }], reason: CutReason::Words }).unwrap();
    let at = |ed: &Editor, id: &str| ed.timeline().titles.iter().find(|t| t.id.0 == id).unwrap().start.as_seconds();
    assert_eq!(at(&ed, "a"), 3.0);
    assert_eq!(at(&ed, "b"), 10.0);
    assert_eq!(at(&ed, "c"), 2.0, "a title on a cut part moves to the next kept picture");
    assert!(ed.undo());
    assert_eq!(at(&ed, "c"), 3.0, "undo puts titles back too");
}

#[test]
fn the_brand_kit_is_set_checked_and_taken_off() {
    let mut ed = project();
    let brand = Brand { handle: "@qassa".into(), accent: "#12ab9f".into(), ..Brand::default() };
    ed.execute(&Command::SetBrand { brand: Some(brand.clone()) }).unwrap();
    assert_eq!(ed.timeline().brand.as_ref().unwrap().accent_rgb(), Some([0x12, 0xab, 0x9f]));
    assert!(ed.execute(&Command::SetBrand { brand: Some(Brand { accent: "red".into(), ..brand }) }).is_err());
    ed.execute(&Command::SetBrand { brand: None }).unwrap();
    assert!(ed.timeline().brand.is_none());
    assert!(ed.undo());
    assert!(ed.timeline().brand.is_some());
}

#[test]
fn an_excerpt_keeps_the_titles_inside_it() {
    let mut ed = project();
    ed.execute(&Command::AddTitle { title: title("in", "in", 6.0) }).unwrap();
    ed.execute(&Command::AddTitle { title: title("edge", "edge", 3.0) }).unwrap();
    ed.execute(&Command::AddTitle { title: title("out", "out", 15.0) }).unwrap();
    let short = ed.timeline().excerpt(s(4.0), s(10.0));
    let got: Vec<_> = short.titles.iter().map(|t| (t.id.0.as_str(), t.start.as_seconds(), t.duration.as_seconds())).collect();
    assert_eq!(got, [("edge", 0.0, 1.0), ("in", 2.0, 2.0)]);
}

#[test]
fn speed_shortens_or_lengthens_a_clip_and_moves_the_ones_after() {
    use qassa_timeline::{Command, Time};
    let s = Time::from_seconds;
    let mut tl = Timeline::default();
    tl.assets.insert(
        "a".into(),
        Asset {
            id: "a".into(),
            kind: AssetKind::Video,
            path: "a.mp4".into(),
            duration: s(10.0),
            width: 64,
            height: 64,
            has_audio: true,
            audio: Default::default(),
        },
    );
    let mut v = Track::new("v", TrackKind::Video);
    v.clips.push(Clip::new("one", "a", s(0.0), s(0.0), s(4.0)));
    v.clips.push(Clip::new("two", "a", s(5.0), s(4.0), s(2.0)));
    tl.tracks.push(v);
    let mut ed = Editor::new(tl);
    ed.execute(&Command::SetSpeed { clips: vec!["one".into()], speed: 2.0 }).unwrap();
    let c = |ed: &Editor, id: &str| ed.timeline().clip(&id.into()).unwrap().clone();
    assert_eq!(c(&ed, "one").duration, s(2.0));
    assert_eq!(c(&ed, "one").source_out(), s(4.0), "same part of the file");
    assert_eq!(c(&ed, "two").start, s(3.0), "the gap after stays one second");
    assert_eq!(c(&ed, "one").source_at(s(1.0)), s(2.0));
    assert_eq!(c(&ed, "one").timeline_at(s(3.0)), s(1.5));
    // Slower than recorded: longer, and the next clip moves later.
    ed.execute(&Command::SetSpeed { clips: vec!["one".into()], speed: 0.5 }).unwrap();
    assert_eq!(c(&ed, "one").duration, s(8.0));
    assert_eq!(c(&ed, "two").start, s(9.0));
    // Splitting a fast clip keeps each half on the right part of the file.
    ed.execute(&Command::SetSpeed { clips: vec!["one".into()], speed: 2.0 }).unwrap();
    ed.execute(&Command::Split { clip: "one".into(), at: s(1.0), new_clip: "half".into() }).unwrap();
    assert_eq!(c(&ed, "half").source_in, s(2.0));
    assert_eq!(c(&ed, "half").speed, 2.0);
    assert!(ed.execute(&Command::SetSpeed { clips: vec!["one".into()], speed: 9.0 }).is_err());
    assert_eq!(ed.undo_label(), Some("Split clip"));
    ed.undo();
    ed.undo();
    ed.undo();
    assert_eq!(c(&ed, "one").duration, s(2.0));
    ed.undo();
    assert_eq!(c(&ed, "one").duration, s(4.0));
    assert_eq!(c(&ed, "two").start, s(5.0));
}

fn sticker(id: &str, start: f64) -> Sticker {
    Sticker {
        id: id.into(),
        emoji: "1f525".into(),
        x: 0.5,
        y: 0.4,
        size: 0.2,
        start: s(start),
        duration: s(3.0),
        animate: None,
        pin: Default::default(),
        colour: None,
    }
}

#[test]
fn stickers_are_added_moved_removed_and_follow_the_picture() {
    let mut ed = project();
    ed.execute(&Command::AddSticker { sticker: sticker("a", 5.0) }).unwrap();
    ed.execute(&Command::AddSticker { sticker: sticker("b", 1.0) }).unwrap();
    assert_eq!(ed.undo_label(), Some("Add sticker"));
    assert_eq!(ed.timeline().stickers[0].id.0, "b", "kept in time order");
    assert!(ed.execute(&Command::AddSticker { sticker: sticker("a", 0.0) }).is_err(), "ids are unique");
    assert!(ed.execute(&Command::AddSticker { sticker: Sticker { x: 1.5, ..sticker("c", 0.0) } }).is_err(), "on the picture");
    assert!(ed.execute(&Command::AddSticker { sticker: Sticker { emoji: "../x".into(), ..sticker("c", 0.0) } }).is_err());
    // A built-in line icon, in a colour.
    let icon = Sticker { emoji: "icon-arrow-right".into(), colour: Some("#ff7a45".into()), ..sticker("i", 9.0) };
    ed.execute(&Command::AddSticker { sticker: icon.clone() }).unwrap();
    assert_eq!(ed.timeline().stickers.iter().find(|s| s.id.0 == "i").and_then(|s| s.icon()), Some("arrow-right"));
    assert!(ed.execute(&Command::AddSticker { sticker: Sticker { emoji: "icon-../x".into(), ..sticker("j", 0.0) } }).is_err());
    assert!(ed.execute(&Command::AddSticker { sticker: Sticker { id: "k".into(), colour: Some("red".into()), ..icon.clone() } }).is_err());
    assert!(ed.undo());
    ed.execute(&Command::EditSticker { sticker: Sticker { x: 0.8, size: 0.3, ..sticker("a", 5.0) } }).unwrap();
    assert_eq!(ed.undo_label(), Some("Move sticker"));
    assert_eq!(ed.timeline().stickers[1].x, 0.8);
    // Cutting 2..4 s slides the later sticker left.
    ed.execute(&Command::CutSource { cuts: vec![AssetCuts { asset: "talk".into(), ranges: vec![(s(2.0), s(4.0))] }], reason: CutReason::Words }).unwrap();
    assert_eq!(ed.timeline().stickers[1].start.as_seconds(), 3.0);
    ed.execute(&Command::AnimateSticker { id: "a".into(), animate: Some(qassa_timeline::Animate::Spin) }).unwrap();
    assert_eq!(ed.undo_label(), Some("Sticker motion"));
    assert_eq!(ed.timeline().stickers.iter().find(|s| s.id.0 == "a").unwrap().animate, Some(qassa_timeline::Animate::Spin));
    assert!(ed.execute(&Command::AnimateSticker { id: "zz".into(), animate: None }).is_err());
    assert!(ed.undo());
    ed.execute(&Command::RemoveSticker { id: "b".into() }).unwrap();
    assert_eq!(ed.timeline().stickers.len(), 1);
    assert!(ed.undo());
    assert_eq!(ed.timeline().stickers.len(), 2);
    let json = serde_json::to_string(ed.timeline()).unwrap();
    let back: Timeline = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, ed.timeline());
}

#[test]
fn motion_is_one_undo_step_and_stays_on_the_picture_after_a_cut() {
    let mut ed = project();
    let motion = Motion { keys: vec![MotionKey::at(s(0.0)), MotionKey { scale: 2.0, ..MotionKey::at(s(8.0)) }] };
    ed.execute(&Command::SetMotion { clip: "c1".into(), motion: Some(motion.clone()) }).unwrap();
    assert_eq!(ed.timeline().clip(&"c1".into()).unwrap().motion.as_ref(), Some(&motion));
    // Both halves keep the same source-time keys, so the zoom carries on across the cut.
    ed.execute(&Command::Split { clip: "c1".into(), at: s(4.0), new_clip: "c1b".into() }).unwrap();
    assert_eq!(ed.timeline().clip(&"c1b".into()).unwrap().motion.as_ref(), Some(&motion));
    assert!(ed.undo());
    // Out-of-range keys are refused; still motion is stored as none.
    let bad = Motion { keys: vec![MotionKey { scale: 9.0, ..MotionKey::at(s(1.0)) }] };
    assert!(ed.execute(&Command::SetMotion { clip: "c1".into(), motion: Some(bad) }).is_err());
    ed.execute(&Command::SetMotion { clip: "c1".into(), motion: Some(Motion { keys: vec![MotionKey::at(s(1.0))] }) }).unwrap();
    assert!(ed.timeline().clip(&"c1".into()).unwrap().motion.is_none());
    assert!(ed.undo());
    assert_eq!(ed.timeline().clip(&"c1".into()).unwrap().motion.as_ref(), Some(&motion));
    assert!(ed.undo());
    assert!(ed.timeline().clip(&"c1".into()).unwrap().motion.is_none());
}

#[test]
fn markers_are_added_moved_and_removed_in_time_order() {
    let mut ed = project();
    let m = |id: &str, at: f64| Marker { id: id.into(), at: s(at), label: String::new() };
    ed.execute(&Command::AddMarker { marker: m("b", 5.0) }).unwrap();
    ed.execute(&Command::AddMarker { marker: m("a", 2.0) }).unwrap();
    assert_eq!(ed.timeline().markers.iter().map(|m| m.id.0.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    ed.execute(&Command::EditMarker { marker: Marker { label: "good bit".into(), ..m("a", 8.0) } }).unwrap();
    assert_eq!(ed.timeline().markers[1].label, "good bit");
    assert_eq!(ed.undo_label(), Some("Edit marker"));
    ed.execute(&Command::RemoveMarker { id: "b".into() }).unwrap();
    assert_eq!(ed.timeline().markers.len(), 1);
    assert!(ed.execute(&Command::RemoveMarker { id: "zz".into() }).is_err());
    assert!(ed.undo());
    assert_eq!(ed.timeline().markers.len(), 2);
}

#[test]
fn auto_zoom_pushes_in_on_numbers_and_questions_in_one_undo_step() {
    let mut ed = project();
    // c1 shows 0-10 s of the file, c2 shows 20-30 s.
    let said = [
        "We", "spent", "300", "riyals", "on", "coffee.", "Okay", "so", "anyway", "let", "me", "show", "you", "around", "here", "now", "and", "then", "we",
        "go", "inside", "Why", "is", "it", "so", "good?",
    ];
    let words: Vec<Word> = said.iter().enumerate().map(|(i, w)| Word::new(*w, s(i as f64), s(i as f64 + 0.6))).collect();
    ed.execute(&Command::AddCaptions { transcripts: vec![("talk".into(), Transcript { language: "en".into(), words })] }).unwrap();
    let depth = ed.undo_depth();
    ed.execute(&Command::AutoZoom).unwrap();
    assert_eq!(ed.undo_depth(), depth + 1);
    assert_eq!(ed.undo_label(), Some("Auto zoom"));
    let c1 = ed.timeline().clip(&"c1".into()).unwrap().motion.clone().expect("a zoom on 300");
    assert_eq!(c1.keys.len(), 4, "{:?}", c1.keys.iter().map(|k| k.at.as_seconds()).collect::<Vec<_>>());
    assert_eq!(c1.keys[1].at, s(2.0));
    assert_eq!(c1.keys[1].scale, ZOOM_SCALE);
    let c2 = ed.timeline().clip(&"c2".into()).unwrap().motion.clone().expect("a zoom where the question starts");
    assert_eq!(c2.keys[1].at, s(21.0));
    // Clips that already move are left alone, so a second run changes nothing.
    ed.execute(&Command::AutoZoom).unwrap();
    assert_eq!(ed.undo_depth(), depth + 1);
    assert!(ed.undo());
    assert!(ed.timeline().clip(&"c1".into()).unwrap().motion.is_none());
}

#[test]
fn auto_zoom_every_sets_its_own_gap_and_scale_and_zooms_clips_without_words() {
    let mut ed = project();
    // No words at all: plain AutoZoom does nothing, the timed one pushes in every 4 s.
    ed.execute(&Command::AutoZoom).unwrap();
    assert!(ed.timeline().clip(&"c1".into()).unwrap().motion.is_none());
    let depth = ed.undo_depth();
    ed.execute(&Command::AutoZoomEvery { gap: 4.0, scale: 1.25 }).unwrap();
    assert_eq!(ed.undo_depth(), depth + 1);
    assert_eq!(ed.undo_label(), Some("Auto zoom"));
    let m = ed.timeline().clip(&"c1".into()).unwrap().motion.clone().expect("zooms on a rhythm");
    let peaks: Vec<f64> = m.keys.iter().skip(1).step_by(4).map(|k| k.at.as_seconds()).collect();
    assert_eq!(peaks.len(), 2, "{peaks:?}");
    assert!((peaks[1] - peaks[0] - 4.0).abs() < 1e-6);
    assert!(m.keys.iter().all(|k| k.scale == 1.0 || k.scale == 1.25));
    assert!(ed.execute(&Command::AutoZoomEvery { gap: f64::NAN, scale: 1.2 }).is_err());
    assert!(ed.undo());
    assert!(ed.timeline().clip(&"c1".into()).unwrap().motion.is_none());

    // With words, the gap spaces the moments out: 2 s lets both numbers in.
    let said = ["We", "spent", "300", "riyals", "and", "500", "more", "on", "coffee", "today"];
    let words: Vec<Word> = said.iter().enumerate().map(|(i, w)| Word::new(*w, s(i as f64), s(i as f64 + 0.6))).collect();
    ed.execute(&Command::AddCaptions { transcripts: vec![("talk".into(), Transcript { language: "en".into(), words: words.clone() })] }).unwrap();
    assert_eq!(emphasis_spaced(&words, 2.0).len(), 2);
    assert_eq!(emphasis(&words).len(), 1, "the default gap keeps one");
    ed.execute(&Command::AutoZoomEvery { gap: 2.0, scale: 1.1 }).unwrap();
    let m = ed.timeline().clip(&"c1".into()).unwrap().motion.clone().unwrap();
    assert_eq!(m.keys.len(), 8);
    assert_eq!(m.keys[1].at, s(2.0));
    assert_eq!(m.keys[5].at, s(5.0));
}

#[test]
fn several_commands_run_as_one_undo_step() {
    let mut ed = project();
    let before = ed.timeline().clone();
    let depth = ed.undo_depth();
    let look = Look { warmth: 0.3, ..Default::default() };
    let commands = [
        Command::SetLook { clips: vec!["c1".into(), "c2".into()], look: Some(look.clone()), each: vec![] },
        Command::SetTransition { clips: vec!["c2".into()], transition: Some(Transition { kind: TransitionKind::Flash, duration: s(0.3) }) },
        Command::AutoZoomEvery { gap: 3.0, scale: 1.2 },
    ];
    let (ops, after) = ed.ops_for_all(&commands).unwrap();
    assert!(!ops.is_empty());
    assert_eq!(ed.timeline(), &before, "planning changes nothing");
    ed.execute_all("Apply style", &commands).unwrap();
    assert_eq!(ed.timeline(), &after);
    assert_eq!(ed.undo_depth(), depth + 1);
    assert_eq!(ed.undo_label(), Some("Apply style"));
    assert_eq!(ed.timeline().clip(&"c2".into()).unwrap().look, Some(look));
    assert!(ed.undo());
    assert_eq!(ed.timeline(), &before);
    // One bad command and nothing happens.
    let bad = [commands[0].clone(), Command::SetVolume { clips: vec!["nope".into()], volume: 1.0 }];
    assert!(ed.execute_all("Apply style", &bad).is_err());
    assert_eq!(ed.timeline(), &before);
}

#[test]
fn pauses_can_be_cut_tighter_or_looser() {
    let mut ed = project();
    // Words with gaps of 0.5 s and 1.0 s between them.
    let words = vec![Word::new("one", s(0.0), s(0.5)), Word::new("two", s(1.0), s(1.5)), Word::new("three", s(2.5), s(3.0))];
    ed.execute(&Command::AddCaptions { transcripts: vec![("talk".into(), Transcript { language: "en".into(), words })] }).unwrap();
    let tl = ed.timeline();
    let count = |c: Vec<AssetCuts>| c.iter().map(|c| c.ranges.len()).sum::<usize>();
    let default = count(tl.pause_cuts());
    assert_eq!(count(tl.pause_cuts_over(PAUSE_MIN)), default);
    assert_eq!(count(tl.pause_cuts_over(s(0.4))), default + 1, "the 0.5 s gap goes too");
    assert_eq!(count(tl.pause_cuts_over(s(2.0))), 1, "only the long silence after the words");
}

#[test]
fn sound_track_and_ears_are_set_per_file_and_undone() {
    let mut ed = project();
    // An OBS file with two sound tracks.
    ed.apply("tracks", vec![Op::SetAssetAudio { asset: "talk".into(), audio: AudioSetup { tracks: 2, track: 0, ears: Ears::Both } }]).unwrap();
    // Both clips of the same file: one change to the file.
    ed.execute(&Command::SetAudio { clips: vec!["c1".into(), "c2".into()], track: Some(1), ears: None }).unwrap();
    assert_eq!(ed.timeline().assets[&Id::new("talk")].audio, AudioSetup { tracks: 2, track: 1, ears: Ears::Both });
    ed.execute(&Command::SetAudio { clips: vec!["c1".into()], track: None, ears: Some(Ears::Right) }).unwrap();
    assert_eq!(ed.timeline().assets[&Id::new("talk")].audio, AudioSetup { tracks: 2, track: 1, ears: Ears::Right });
    assert!(ed.undo());
    assert_eq!(ed.timeline().assets[&Id::new("talk")].audio.ears, Ears::Both);
    // A track the file does not have is refused.
    assert!(ed.execute(&Command::SetAudio { clips: vec!["c1".into()], track: Some(2), ears: None }).is_err());
    // A single-track file keeps a plain setup out of the saved project.
    let json = serde_json::to_string(&ed.timeline().assets[&Id::new("music")]).unwrap();
    assert!(!json.contains("\"audio\":"), "{json}");
}

#[test]
fn slip_shows_another_part_of_the_file_in_the_same_place() {
    let mut ed = project();
    ed.execute(&Command::Slip { clip: "c2".into(), by: s(5.0) }).unwrap();
    let c2 = ed.timeline().clip(&"c2".into()).unwrap().clone();
    assert_eq!((c2.start, c2.source_in, c2.duration), (s(10.0), s(25.0), s(10.0)));
    // Before the file starts, or past its end, is refused and nothing changes.
    assert!(ed.execute(&Command::Slip { clip: "c1".into(), by: s(-1.0) }).is_err());
    assert!(ed.execute(&Command::Slip { clip: "c2".into(), by: s(30.0) }).is_err());
    assert!(ed.undo());
    assert_eq!(ed.timeline().clip(&"c2".into()).unwrap().source_in, s(20.0));
}

#[test]
fn roll_moves_the_cut_between_two_clips_and_nothing_else() {
    let mut ed = project();
    ed.execute(&Command::Roll { clip: "c1".into(), to: s(12.0) }).unwrap();
    assert_eq!(starts(&ed, "v1"), vec![("c1".into(), 0.0, 12.0), ("c2".into(), 12.0, 8.0)]);
    assert_eq!(ed.timeline().clip(&"c2".into()).unwrap().source_in, s(22.0));
    ed.execute(&Command::Roll { clip: "c1".into(), to: s(7.0) }).unwrap();
    assert_eq!(starts(&ed, "v1"), vec![("c1".into(), 0.0, 7.0), ("c2".into(), 7.0, 13.0)]);
    assert_eq!(ed.timeline().clip(&"c2".into()).unwrap().source_in, s(17.0));
    // Nothing after the last clip to roll into.
    assert!(ed.execute(&Command::Roll { clip: "c2".into(), to: s(19.0) }).is_err());
    // The cut cannot jump past either clip.
    assert!(ed.execute(&Command::Roll { clip: "c1".into(), to: s(25.0) }).is_err());
}

#[test]
fn sound_mix_and_layer_are_one_undo_step_and_plain_ones_clear() {
    let mut ed = project();
    let sound = Sound { fade_in: s(1.0), pan: -0.5, bass: 3.0, ..Sound::default() };
    ed.execute(&Command::SetSound { clips: vec!["c1".into(), "m1".into()], sound: Some(sound.clone()) }).unwrap();
    assert_eq!(ed.timeline().clip(&"m1".into()).unwrap().sound.as_ref(), Some(&sound));
    // A mix that changes nothing is stored as none.
    ed.execute(&Command::SetSound { clips: vec!["c1".into()], sound: Some(Sound::default()) }).unwrap();
    assert!(ed.timeline().clip(&"c1".into()).unwrap().sound.is_none());
    let layer = Layer { blend: Blend::Screen, mask: Some(Mask { shape: MaskShape::Ellipse, x: 0.1, y: 0.1, w: 0.5, h: 0.5, feather: 0.1, invert: false }) };
    ed.execute(&Command::SetLayer { clips: vec!["c2".into()], layer: Some(layer.clone()) }).unwrap();
    assert_eq!(ed.timeline().clip(&"c2".into()).unwrap().layer.as_ref(), Some(&layer));
    // Music has no picture to blend.
    assert!(ed.execute(&Command::SetLayer { clips: vec!["m1".into()], layer: Some(layer) }).is_err());
    // Bad values are refused.
    assert!(ed.execute(&Command::SetSound { clips: vec!["c1".into()], sound: Some(Sound { pan: 3.0, ..Sound::default() }) }).is_err());
    // Commands are JSON for the interface and the assistant.
    let json = serde_json::to_string(&Command::SetSound { clips: vec!["c1".into()], sound: Some(Sound { fade_out: s(2.0), ..Sound::default() }) }).unwrap();
    assert!(json.contains("\"command\":\"setSound\"") && json.contains("fadeOut"), "{json}");
    assert!(ed.undo());
    assert!(ed.timeline().clip(&"c2".into()).unwrap().layer.is_none());
}

#[test]
fn a_pro_look_round_trips_and_checks_its_values() {
    let look = Look { tint: 0.2, shadows: 0.3, highlights: -0.4, lut: Some("/grades/film.cube".into()), lut_mix: Some(0.5), ..Look::default() };
    assert!(look.validate().is_ok());
    assert!(!look.colour_is_plain());
    assert_eq!(look.lut_strength(), 0.5);
    let back: Look = serde_json::from_str(&serde_json::to_string(&look).unwrap()).unwrap();
    assert_eq!(back, look);
    assert!(Look { lut_mix: Some(2.0), ..look.clone() }.validate().is_err());
    assert!(Look { shadows: 1.5, ..Look::default() }.validate().is_err());
    // A .cube grade at strength 0 changes nothing.
    assert!(Look { lut: Some("/x.cube".into()), lut_mix: Some(0.0), ..Look::default() }.colour_is_plain());
    // ...but kept, like a colour step turned off.
    assert!(!Look { lut: Some("/x.cube".into()), lut_mix: Some(0.0), ..Look::default() }.is_plain());
    let off = qassa_timeline::GradeNode { off: true, saturation: 0.5, ..Default::default() };
    assert!(!Look { nodes: vec![off], ..Look::default() }.is_plain());
}

#[test]
fn a_silent_clip_does_not_decide_the_language() {
    // "a" sorts first: a silent B-roll clip's empty transcript must not win.
    let mut tl = Timeline::default();
    tl.transcripts.insert("a".into(), Transcript { language: "en".into(), words: vec![] });
    tl.transcripts.insert("b".into(), Transcript { language: "ar".into(), words: vec![Word::new("مرحبا", s(0.0), s(1.0))] });
    assert!(tl.is_arabic());
    assert_eq!(tl.shown_language(), Some("ar"));
}
