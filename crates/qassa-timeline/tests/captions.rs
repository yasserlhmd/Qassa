use qassa_timeline::*;

fn s(x: f64) -> Time {
    Time::from_seconds(x)
}

/// A 10 s talking video on the timeline, with eight words said one per second.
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
    let words = ["مرحبا", "بكم", "في", "قصّة.", "this", "is", "a", "test"];
    let transcript =
        Transcript { language: "ar".into(), words: words.iter().enumerate().map(|(i, w)| Word::new(*w, s(i as f64 + 1.0), s(i as f64 + 1.8))).collect() };
    ed.execute(&Command::AddCaptions { transcripts: vec![("talk".into(), transcript)] }).unwrap();
    ed
}

fn texts(page: &CaptionPage) -> Vec<&str> {
    page.words.iter().map(|w| w.text.as_str()).collect()
}

#[test]
fn words_group_into_short_captions_broken_at_sentences() {
    let ed = project();
    let pages = ed.timeline().caption_pages();
    // The full stop after "قصّة." ends a caption; four words at most.
    assert_eq!(pages.iter().map(texts).collect::<Vec<_>>(), vec![vec!["مرحبا", "بكم", "في", "قصّة."], vec!["this", "is", "a", "test"],]);
    // A short gap doesn't make the caption blink off.
    assert_eq!(pages[0].start, s(1.0));
    assert_eq!(pages[0].end, s(5.0));
    let shown = page_at(&pages, s(3.5)).unwrap();
    assert_eq!(shown.active_word(s(3.5)), Some(2));
    assert!(page_at(&pages, s(0.5)).is_none());
    assert!(page_at(&pages, s(9.5)).is_none());
}

#[test]
fn captions_follow_cuts_and_deletes() {
    let mut ed = project();
    ed.execute(&Command::Split { clip: "c1".into(), at: s(3.0), new_clip: "c2".into() }).unwrap();
    // Delete the first 3 s: the words in it go, the rest slide left with the clip.
    ed.execute(&Command::Delete { clips: vec!["c1".into()], ripple: true }).unwrap();
    let words = ed.timeline().timed_words();
    assert_eq!(words[0].text, "في");
    assert_eq!(words[0].start, s(0.0));
    assert_eq!(words.len(), 6);
}

#[test]
fn muted_tracks_have_no_captions_and_undo_removes_them() {
    let mut ed = project();
    assert_eq!(ed.undo_label(), Some("Add captions"));
    let mut tl = ed.timeline().clone();
    tl.tracks[0].muted = true;
    assert!(tl.timed_words().is_empty());
    assert!(ed.undo());
    assert!(ed.timeline().transcripts.is_empty());
}

#[test]
fn editing_a_line_keeps_its_timing() {
    let old = vec![Word::new("helo", s(1.0), s(1.5)), Word::new("wrld", s(1.6), s(2.0))];
    // Same word count: each word keeps its time.
    let same = retime_line(&old, "hello world");
    assert_eq!(same, vec![Word::new("hello", s(1.0), s(1.5)), Word::new("world", s(1.6), s(2.0))]);
    // More words: spread over the span by length.
    let more = retime_line(&old, "hi there world");
    assert_eq!(more.len(), 3);
    assert_eq!(more[0].start, s(1.0));
    assert_eq!(more[2].end, s(2.0));
    assert!(more[0].end <= more[1].start && more[1].end <= more[2].start);
    assert!(retime_line(&old, "   ").is_empty());
}

#[test]
fn bad_captions_are_refused() {
    let mut ed = project();
    let backwards = Transcript { language: "en".into(), words: vec![Word::new("b", s(2.0), s(3.0)), Word::new("a", s(1.0), s(2.0))] };
    assert!(ed.execute(&Command::EditCaptions { asset: "talk".into(), transcript: backwards }).is_err());
    let tiny = CaptionStyle { size: 0.1, ..CaptionStyle::default() };
    assert!(ed.execute(&Command::SetCaptionStyle { style: tiny }).is_err());
    let odd = CaptionStyle { font: Some("Cairo\"/><script>".into()), ..CaptionStyle::default() };
    assert!(ed.execute(&Command::SetCaptionStyle { style: odd }).is_err());
}

#[test]
fn the_words_font_is_kept_and_left_out_when_unset() {
    let mut ed = project();
    assert!(!ed.timeline().to_json().contains("\"font\""));
    let style = CaptionStyle { font: Some("Noto Kufi Arabic".into()), ..CaptionStyle::default() };
    ed.execute(&Command::SetCaptionStyle { style }).unwrap();
    let back = Timeline::from_json(&ed.timeline().to_json()).unwrap();
    assert_eq!(back.captions.font.as_deref(), Some("Noto Kufi Arabic"));
}

#[test]
fn captions_survive_save_and_load() {
    let ed = project();
    let json = ed.timeline().to_json();
    let back = Timeline::from_json(&json).unwrap();
    assert_eq!(&back, ed.timeline());
    // Old projects without captions still load.
    let old = Timeline::from_json(r#"{"formatVersion":1}"#).unwrap();
    assert!(old.transcripts.is_empty() && old.captions.enabled);
}

#[test]
fn each_caption_knows_its_source_words() {
    let mut ed = project();
    // Cut out "قصّة." (3.8–4.6 s): the caption breaks where words were removed.
    ed.execute(&Command::Split { clip: "c1".into(), at: s(3.9), new_clip: "c2".into() }).unwrap();
    ed.execute(&Command::Split { clip: "c2".into(), at: s(4.9), new_clip: "c3".into() }).unwrap();
    ed.execute(&Command::Delete { clips: vec!["c2".into()], ripple: true }).unwrap();
    let pages = ed.timeline().caption_pages();
    assert_eq!(texts(&pages[0]), vec!["مرحبا", "بكم", "في"]);
    let w = &pages[1].words[0];
    assert_eq!((w.text.as_str(), w.asset.0.as_str(), w.index), ("this", "talk", 4));
}

#[test]
fn captions_save_as_srt_and_vtt_files() {
    let ed = project();
    let srt = ed.timeline().subtitles(SubtitleFormat::Srt);
    assert_eq!(srt, "1\n00:00:01,000 --> 00:00:05,000\nمرحبا بكم في قصّة.\n\n2\n00:00:05,000 --> 00:00:08,800\nthis is a test\n\n");
    let vtt = ed.timeline().subtitles(SubtitleFormat::Vtt);
    assert!(vtt.starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:05.000\nمرحبا بكم في قصّة.\n\n"), "{vtt}");
}

#[test]
fn translated_captions_show_instead_of_spoken_ones_and_undo() {
    let mut ed = project();
    assert!(ed.execute(&Command::SetTranslations { translations: vec![], show: true }).is_err(), "nothing to show yet");
    let en = Transcript {
        language: "en".into(),
        words: ["Welcome", "to", "Qassa.", "this", "is", "a", "test"]
            .iter()
            .enumerate()
            .map(|(i, w)| Word::new(*w, s(i as f64 + 1.0), s(i as f64 + 1.8)))
            .collect(),
    };
    ed.execute(&Command::SetTranslations { translations: vec![("talk".into(), en)], show: true }).unwrap();
    assert_eq!(ed.undo_label(), Some("Translate captions"));
    let tl = ed.timeline();
    assert!(tl.shows_translation());
    assert_eq!(tl.shown_language(), Some("en"));
    assert_eq!(texts(&tl.shown_caption_pages()[0]), vec!["Welcome", "to", "Qassa."]);
    // Editing still works on what was said, and subtitle files follow what is shown.
    assert_eq!(texts(&tl.caption_pages()[0]), vec!["مرحبا", "بكم", "في", "قصّة."]);
    assert!(tl.subtitles(SubtitleFormat::Srt).contains("Welcome to Qassa."));
    // Saved and loaded with the project; cut along with the clips.
    assert_eq!(&Timeline::from_json(&tl.to_json()).unwrap(), tl);
    ed.execute(&Command::Split { clip: "c1".into(), at: s(3.0), new_clip: "c2".into() }).unwrap();
    ed.execute(&Command::Delete { clips: vec!["c1".into()], ripple: true }).unwrap();
    assert_eq!(ed.timeline().shown_words()[0].text, "Qassa.");
    assert!(ed.undo());
    assert!(ed.undo());
    // Back to what was said, keeping the translation for later.
    ed.execute(&Command::SetTranslations { translations: vec![], show: false }).unwrap();
    assert_eq!(texts(&ed.timeline().shown_caption_pages()[0])[0], "مرحبا");
    assert_eq!(ed.timeline().translations.len(), 1);
    assert!(ed.undo());
    assert!(ed.undo());
    assert!(ed.timeline().translations.is_empty() && !ed.timeline().captions.translated);
    ed.execute(&Command::SetTranslations { translations: vec![("talk".into(), ed.timeline().transcripts.values().next().unwrap().clone())], show: true })
        .unwrap();
    ed.execute(&Command::RemoveCaptions).unwrap();
    assert!(ed.timeline().translations.is_empty());
}
