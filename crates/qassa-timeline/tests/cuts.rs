use qassa_timeline::*;

fn s(x: f64) -> Time {
    Time::from_seconds(x)
}

fn w(text: &str, a: f64, b: f64) -> Word {
    Word::new(text, s(a), s(b))
}

/// A 10 s talking video split in two clips, with words and long pauses:
/// "hello" 1–1.5, "um" 1.6–1.9, "world" 2–2.5, then silence, "again" 5–5.5.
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
                    duration: s(10.0),
                    width: 1080,
                    height: 1920,
                    has_audio: true,
                    audio: Default::default(),
                },
            },
            Op::AddTrack { index: 0, track: Track::new("v1", TrackKind::Video) },
            Op::InsertClip { track: "v1".into(), clip: Clip::new("c1", "talk", s(0.0), s(0.0), s(10.0)) },
        ],
    )
    .unwrap();
    let transcript = Transcript { language: "en".into(), words: vec![w("hello", 1.0, 1.5), w("um", 1.6, 1.9), w("world,", 2.0, 2.5), w("again", 5.0, 5.5)] };
    ed.execute(&Command::AddCaptions { transcripts: vec![("talk".into(), transcript)] }).unwrap();
    ed.execute(&Command::Split { clip: "c1".into(), at: s(3.0), new_clip: "c2".into() }).unwrap();
    ed
}

fn total(tl: &Timeline) -> Time {
    tl.tracks[0].clips.iter().map(|c| c.duration).fold(Time::ZERO, |a, b| a + b)
}

fn words(tl: &Timeline) -> Vec<(String, Time)> {
    tl.timed_words().into_iter().map(|w| (w.text, w.start)).collect()
}

fn close(a: Time, b: Time) -> bool {
    (a - b).0.abs() < s(0.001).0
}

#[test]
fn ranges_merge_and_cut_out_of_a_clip() {
    assert_eq!(merge_ranges(vec![(s(3.0), s(4.0)), (s(1.0), s(2.0)), (s(1.5), s(3.0)), (s(6.0), s(5.0))]), vec![(s(1.0), s(4.0))]);
    let keep = keep_after_cuts(s(0.0), s(10.0), &[(s(2.0), s(3.0)), (s(9.98), s(12.0))]);
    // The 20 ms left at the end is too short to keep.
    assert_eq!(keep, vec![(s(0.0), s(2.0)), (s(3.0), s(9.98))]);
    assert!(keep_after_cuts(s(0.0), s(1.0), &[(s(-1.0), s(2.0))]).is_empty());
    assert_eq!(keep_after_cuts(s(0.0), s(1.0), &[(s(4.0), s(5.0))]), vec![(s(0.0), s(1.0))]);
}

#[test]
fn pauses_are_found_with_breathing_room() {
    let ws = [w("a", 1.0, 1.5), w("b", 1.7, 2.0), w("c", 4.0, 4.5)];
    let p = find_pauses(&ws, Some(s(6.0)), s(0.7), s(0.15));
    assert_eq!(p.len(), 3);
    // Lead-in keeps 0.15 s before the first word.
    assert!(close(p[0].0, s(0.0)) && close(p[0].1, s(0.85)));
    // The 0.2 s gap between a and b stays; the 2 s gap goes, minus padding.
    assert!(close(p[1].0, s(2.15)) && close(p[1].1, s(3.85)));
    assert!(close(p[2].0, s(4.65)) && close(p[2].1, s(6.0)));
    // Without a duration there's no tail, and no words means nothing to cut.
    assert_eq!(find_pauses(&ws, None, s(0.7), s(0.15)).len(), 2);
    assert!(find_pauses(&[], Some(s(6.0)), s(0.7), s(0.15)).is_empty());
}

#[test]
fn fillers_in_arabic_and_english() {
    for f in ["um", "Umm...", "uh,", "Hmm", "erm", "آآ", "اه", "امم", "ممم", "إيه", "أممم"] {
        assert!(is_filler(f), "{f} is a filler");
    }
    for word in ["يعني", "like", "um-brella", "مرحبا", "a", "I", "ما", "in"] {
        assert!(!is_filler(word), "{word} is not a filler");
    }
}

#[test]
fn a_cut_word_takes_its_gap_with_it() {
    let ws = [w("a", 1.0, 1.5), w("b", 1.7, 2.0), w("c", 4.0, 4.5)];
    assert_eq!(word_cut(&ws, 0), (s(1.0), s(1.7)));
    assert_eq!(word_cut(&ws, 2), (s(4.0), s(4.6)));
    assert_eq!(words_cut(&ws, 0, 1), (s(1.0), s(4.0)));
}

#[test]
fn removing_fillers_cuts_across_clips_in_one_undo_step() {
    let mut ed = project();
    let before = total(ed.timeline());
    let t = ed.timeline().transcripts[&Id::from("talk")].clone();
    let cuts = find_fillers(&t);
    assert_eq!(cuts, vec![(s(1.6), s(2.0))]);
    ed.execute(&Command::CutSource { cuts: vec![AssetCuts { asset: "talk".into(), ranges: cuts }], reason: CutReason::Fillers }).unwrap();
    assert_eq!(ed.undo_label(), Some("Remove filler words"));
    let tl = ed.timeline();
    assert!(close(total(tl), before - s(0.4)));
    // "um" is gone and everything after it slid left, captions included.
    let ws = words(tl);
    assert_eq!(ws.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["hello", "world,", "again"]);
    assert!(close(ws[1].1, s(1.6)));
    assert!(close(ws[2].1, s(4.6)));
    // Clips stay back to back.
    let clips = &tl.tracks[0].clips;
    for pair in clips.windows(2) {
        assert_eq!(pair[0].end(), pair[1].start);
    }
    assert!(ed.undo());
    assert_eq!(total(ed.timeline()), before);
    assert_eq!(ed.timeline().tracks[0].clips.len(), 2);
}

#[test]
fn removing_pauses_tightens_the_whole_video() {
    let mut ed = project();
    let t = ed.timeline().transcripts[&Id::from("talk")].clone();
    let pauses = find_pauses(&t.words, Some(s(10.0)), s(0.7), s(0.15));
    // Lead-in, the 2.5 s silence after "world," (which crosses the split), and the tail.
    assert_eq!(pauses.len(), 3);
    ed.execute(&Command::CutSource { cuts: vec![AssetCuts { asset: "talk".into(), ranges: pauses }], reason: CutReason::Pauses }).unwrap();
    assert_eq!(ed.undo_label(), Some("Remove pauses"));
    let tl = ed.timeline();
    // 0.15 + (1..2.5 talking) + 0.3 + 0.5 + 0.15 = 2.6 s.
    assert!(close(total(tl), s(2.6)), "total {}", total(tl));
    let ws = words(tl);
    assert!(close(ws[0].1, s(0.15)));
    assert!(close(ws[3].1, s(1.95)));
    // The long gap became exactly two pads of breathing room: "world," ends at 1.65.
    assert!(close(ws[3].1 - s(1.65), s(0.3)));
}

#[test]
fn deleting_words_from_the_text_cuts_the_video() {
    let mut ed = project();
    let t = ed.timeline().transcripts[&Id::from("talk")].clone();
    // Delete "um world," (words 1..=2).
    let range = words_cut(&t.words, 1, 2);
    assert_eq!(range, (s(1.6), s(5.0)));
    ed.execute(&Command::CutSource { cuts: vec![AssetCuts { asset: "talk".into(), ranges: vec![range] }], reason: CutReason::Words }).unwrap();
    assert_eq!(ed.undo_label(), Some("Cut words"));
    let ws = words(ed.timeline());
    assert_eq!(ws.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["hello", "again"]);
    assert!(close(ws[1].1, s(1.6)));
    assert!(close(total(ed.timeline()), s(10.0) - s(3.4)));
}

#[test]
fn nothing_to_cut_changes_nothing_and_locked_tracks_are_left_alone() {
    let ed = project();
    let rev = ed.revision();
    let none = Command::CutSource { cuts: vec![AssetCuts { asset: "other".into(), ranges: vec![(s(1.0), s(2.0))] }], reason: CutReason::Words };
    assert!(none.to_ops(ed.timeline()).unwrap().is_empty());
    let mut tl = ed.timeline().clone();
    tl.tracks[0].locked = true;
    let cut = Command::CutSource { cuts: vec![AssetCuts { asset: "talk".into(), ranges: vec![(s(1.0), s(2.0))] }], reason: CutReason::Words };
    assert!(cut.to_ops(&tl).unwrap().is_empty());
    assert_eq!(ed.revision(), rev);
}

#[test]
fn cutting_a_whole_clip_removes_it() {
    let mut ed = project();
    ed.execute(&Command::CutSource { cuts: vec![AssetCuts { asset: "talk".into(), ranges: vec![(s(0.0), s(3.0))] }], reason: CutReason::Words }).unwrap();
    let clips = &ed.timeline().tracks[0].clips;
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].id, Id::from("c2"));
    assert_eq!(clips[0].start, s(0.0));
}

#[test]
fn clean_up_is_planned_from_the_transcripts() {
    let ed = project();
    let tl = ed.timeline();
    let fillers = tl.filler_cuts();
    assert_eq!(fillers.len(), 1);
    let effect = tl.cut_effect(&fillers);
    assert_eq!(effect.count, 1);
    assert!(close(effect.saved, s(0.4)));
    let pauses = tl.pause_cuts();
    let effect = tl.cut_effect(&pauses);
    assert_eq!(effect.count, 3);
    assert!(close(effect.saved, s(10.0) - s(2.6)));
    // Planning changes nothing.
    assert!(close(tl.duration(), s(10.0)));
    // Word picks across the text become merged ranges.
    let cuts = tl.word_cuts(&[("talk".into(), 2), ("talk".into(), 1), ("talk".into(), 99), ("nope".into(), 0)]);
    assert_eq!(cuts, vec![AssetCuts { asset: "talk".into(), ranges: vec![(s(1.6), s(5.0))] }]);
}

#[test]
fn cuts_show_where_they_land_on_the_timeline() {
    let s = |x: f64| Time::from_seconds(x);
    let mut tl = Timeline::default();
    tl.assets.insert(
        "v".into(),
        Asset {
            id: "v".into(),
            kind: AssetKind::Video,
            path: "/v".into(),
            duration: s(60.0),
            width: 1920,
            height: 1080,
            has_audio: true,
            audio: Default::default(),
        },
    );
    let mut track = Track::new("t", TrackKind::Video);
    track.clips.push(Clip::new("a", "v", s(0.0), s(10.0), s(10.0))); // source 10..20 at 0..10
    track.clips.push(Clip::new("b", "v", s(10.0), s(30.0), s(10.0))); // source 30..40 at 10..20
    tl.tracks.push(track);
    let cuts = vec![AssetCuts { asset: "v".into(), ranges: vec![(s(12.0), s(13.0)), (s(19.0), s(31.0)), (s(50.0), s(51.0))] }];
    // 12..13 -> 2..3; 19..31 spans the join -> 9..10 and 10..11, merged; 50..51 is not used.
    assert_eq!(tl.cuts_on_timeline(&cuts), vec![(s(2.0), s(3.0)), (s(9.0), s(11.0))]);
    assert!(tl.cuts_on_timeline(&[]).is_empty());
}

#[test]
fn removing_bad_takes_keeps_the_last_try() {
    let mut ed = project();
    // Replace the words: "so today we" (false start), a pause, then the full line.
    let said =
        vec![w("So", 0.2, 0.4), w("today", 0.5, 0.8), w("we", 0.9, 1.0), w("So", 2.0, 2.2), w("today", 2.3, 2.6), w("we", 2.7, 2.8), w("cook.", 2.9, 3.3)];
    ed.execute(&Command::AddCaptions { transcripts: vec![("talk".into(), Transcript { language: "en".into(), words: said })] }).unwrap();
    let cuts = ed.timeline().take_cuts();
    assert_eq!(cuts.len(), 1);
    assert_eq!(cuts[0].ranges, vec![(s(0.2), s(2.0))]);
    let before = total(ed.timeline());
    ed.execute(&Command::CutSource { cuts, reason: CutReason::Takes }).unwrap();
    assert_eq!(ed.undo_label(), Some("Remove bad takes"));
    assert!(close(total(ed.timeline()), before - s(1.8)));
    let ws = words(ed.timeline());
    assert_eq!(ws.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["So", "today", "we", "cook."]);
}
