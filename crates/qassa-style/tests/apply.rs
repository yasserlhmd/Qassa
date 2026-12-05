//! Applying styles: each preset gives the commands its recipe calls for,
//! everything is one undo step that puts the timeline back exactly, the
//! style card reads well in both languages, and style files round-trip.

use qassa_engine::Engine;
use qassa_style::*;
use qassa_timeline::*;

fn s(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

fn asset(id: &str, kind: AssetKind, seconds: f64) -> Asset {
    let (width, height) = if kind == AssetKind::Audio { (0, 0) } else { (1080, 1920) };
    Asset { id: id.into(), kind, path: format!("/media/{id}"), duration: s(seconds), width, height, has_audio: true, audio: Default::default() }
}

/// Two recordings of someone talking, cut together, with long pauses in
/// the words, and a music track under them.
fn talking() -> Timeline {
    let mut ed = Editor::new(Timeline::default());
    let words = |from: f64| -> Transcript {
        let said = ["Today", "I", "tried", "five", "coffee", "shops.", "Which", "one", "was", "best?", "Let", "me", "show", "you", "now."];
        let mut at = from;
        let words = said
            .iter()
            .enumerate()
            .map(|(i, w)| {
                // A two second pause after every fifth word.
                if i > 0 && i % 5 == 0 {
                    at += 2.0;
                }
                let word = Word::new(*w, s(at), s(at + 0.4));
                at += 0.5;
                word
            })
            .collect();
        Transcript { language: "en".into(), words }
    };
    ed.apply(
        "setup",
        vec![
            Op::AddAsset { asset: asset("a", AssetKind::Video, 30.0) },
            Op::AddAsset { asset: asset("b", AssetKind::Video, 30.0) },
            Op::AddAsset { asset: asset("song", AssetKind::Audio, 120.0) },
            Op::AddTrack { index: 0, track: Track::new("v1", TrackKind::Video) },
            Op::AddTrack { index: 1, track: Track::new("m1", TrackKind::Audio) },
            Op::InsertClip { track: "v1".into(), clip: Clip::new("c1", "a", s(0.0), s(0.0), s(12.0)) },
            Op::InsertClip { track: "v1".into(), clip: Clip::new("c2", "b", s(12.0), s(0.0), s(12.0)) },
            Op::InsertClip { track: "v1".into(), clip: Clip::new("c3", "a", s(24.0), s(0.0), s(6.0)) },
            Op::InsertClip { track: "m1".into(), clip: Clip::new("m", "song", s(0.0), s(0.0), s(30.0)) },
        ],
    )
    .unwrap();
    ed.execute(&Command::AddCaptions { transcripts: vec![("a".into(), words(0.0)), ("b".into(), words(0.5))] }).unwrap();
    ed.timeline().clone()
}

fn name(c: &Command) -> &'static str {
    match c {
        Command::CutSource { .. } => "pauses",
        Command::SetLook { .. } => "look",
        Command::SetTransition { .. } => "transition",
        Command::SetCaptionStyle { .. } => "captions",
        Command::AddTitle { .. } => "hook",
        Command::AddOverlay { .. } => "ending",
        Command::Reframe { .. } => "framing",
        Command::DuckTracks { .. } => "duck",
        Command::AutoZoomEvery { .. } => "zoom",
        _ => "other",
    }
}

#[test]
fn every_preset_gives_the_commands_its_recipe_asks_for_and_undoes_in_one_step() {
    let tl = talking();
    let all = all_parts();
    for p in presets() {
        let commands = plan_apply(&tl, &p, Strength::Match, &all);
        let names: Vec<&str> = commands.iter().map(name).collect();
        let captions_change = p.captions.as_ref().is_some_and(|c| {
            c.place != CaptionPlace::Bottom || (c.size - 1.0).abs() > 1e-3 || c.animation != CaptionAnimation::None || c.highlight.is_some() || c.font.is_some()
        });
        let expected = [
            ("pauses", true),
            ("look", !p.look.is_plain()),
            ("transition", p.transition.is_some()),
            ("captions", captions_change),
            ("hook", p.hook_title),
            ("ending", p.ending.is_some()),
            ("framing", p.framing.shape != Shape::Vertical),
            ("duck", p.music.is_some_and(|m| m.duck)),
            ("zoom", p.zoom.is_some()),
        ];
        let want: Vec<&str> = expected.iter().filter(|(_, on)| *on).map(|(n, _)| *n).collect();
        assert_eq!(names, want, "{}", p.id);

        // What each command carries matches the recipe.
        let mut cut = Editor::new(tl.clone());
        cut.execute(&commands[0]).unwrap();
        let pieces: Vec<Id> = cut.timeline().tracks[0].clips.iter().map(|c| c.id.clone()).collect();
        assert!(pieces.len() > tl.tracks[0].clips.len(), "{}: pauses split the clips", p.id);
        for c in &commands {
            match c {
                Command::SetLook { look: Some(l), clips, .. } => {
                    assert_eq!((l.warmth, l.contrast), (p.look.warmth, p.look.contrast), "{}", p.id);
                    assert_eq!(clips, &pieces, "{}: the cut pieces get the look too", p.id);
                }
                Command::SetTransition { transition: Some(t), clips } => {
                    assert_eq!(t.kind, p.transition.unwrap().kind);
                    assert_eq!(clips.len(), 2, "{}: the two real cuts, not the jump cuts", p.id);
                }
                Command::AutoZoomEvery { gap, scale } => {
                    let z = p.zoom.unwrap();
                    assert!((*gap - z.every_seconds as f64).abs() < 1e-6 && (*scale - z.scale).abs() < 1e-6);
                }
                Command::AddOverlay { overlay } => {
                    assert_eq!(Some(&overlay.item), p.ending.as_ref());
                    overlay.validate().unwrap();
                }
                Command::AddTitle { title } => assert_eq!(title.text, "Today I tried five coffee shops."),
                _ => {}
            }
        }

        // One step, and one undo puts everything back exactly.
        let mut ed = Editor::new(tl.clone());
        ed.execute_all(APPLY_LABEL, &commands).unwrap();
        assert_eq!(ed.undo_depth(), 1);
        assert_eq!(ed.undo_label(), Some("Apply style"));
        assert_ne!(ed.timeline(), &tl, "{} changed something", p.id);
        assert!(ed.timeline().tracks[0].end() < tl.tracks[0].end(), "{}: pauses came out", p.id);
        assert!(ed.undo());
        assert_eq!(ed.timeline(), &tl, "{}", p.id);
    }
}

#[test]
fn the_engine_applies_a_style_with_its_music_as_one_undo_step() {
    // Without the made-up song, so the new music is what the beat is found in.
    let mut tl = talking();
    tl.tracks.retain(|t| t.kind == TrackKind::Video);
    tl.assets.remove(&Id::from("song"));
    let dir = std::env::temp_dir().join("qassa-style-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let music = dir.join("qassa-music-upbeat-test.wav");
    if !music.exists() {
        std::fs::write(&music, qassa_music::wav(&qassa_music::compose(qassa_music::Mood::Upbeat, 40.0, 1, 44_100), 44_100)).unwrap();
    }
    let whoosh = dir.join("whoosh-test.wav");
    if !whoosh.exists() {
        let e = qassa_music::sfx::Effect::Whoosh;
        std::fs::write(&whoosh, qassa_music::wav(&qassa_music::sfx::effect(e, 44_100), 44_100)).unwrap();
    }
    let mut engine = Engine::new(tl.clone());
    let style = preset("fast-hype").unwrap();
    let beats = Some(qassa_engine::beats::file_beats(&music).unwrap());
    let files = ApplyFiles { music: Some(music), whoosh: Some((whoosh, 0.3)), beats };
    let done = apply(&mut engine, &style, Strength::Strong, &all_parts(), &files).unwrap();
    assert!(done.commands >= 7 && done.music && done.on_beat, "{done:?}");
    assert!(done.whooshes >= 1, "{done:?}");
    assert_eq!(engine.editor().undo_depth(), 1);
    assert_eq!(engine.editor().undo_label(), Some("Apply style"));
    let after = engine.timeline();
    assert!(after.tracks.iter().any(|t| t.name == "Music" && t.duck));
    assert!(after.tracks.iter().any(|t| t.name == "Sound effects"));
    assert!(engine.undo());
    assert_eq!(engine.timeline(), &tl);
}

#[test]
fn only_the_parts_left_on_are_applied_and_strength_scales_them() {
    let tl = talking();
    let style = preset("meme-edit").unwrap();
    let only_look = plan_apply(&tl, &style, Strength::Match, &["look"]);
    assert_eq!(only_look.iter().map(name).collect::<Vec<_>>(), ["look"]);
    assert!(plan_apply(&tl, &style, Strength::Match, &[] as &[&str]).is_empty());
    let zoom = |st| match plan_apply(&tl, &style, st, &["zoom"]).pop() {
        Some(Command::AutoZoomEvery { gap, scale }) => (gap, scale),
        other => panic!("{other:?}"),
    };
    let (light, strong) = (zoom(Strength::Light), zoom(Strength::Strong));
    assert!(light.0 > strong.0 && light.1 < strong.1, "{light:?} {strong:?}");
    assert!(look_at(&style, Strength::Light).contrast < look_at(&style, Strength::Strong).contrast);
    // Lines switched off on the card are left out.
    let mut lines = describe(&style, "en");
    lines.iter_mut().filter(|l| l.id == "zoom").for_each(|l| l.on = false);
    let parts = parts_on(&lines);
    assert!(!plan_apply(&tl, &style, Strength::Match, &parts).iter().any(|c| matches!(c, Command::AutoZoomEvery { .. })));
}

#[test]
fn style_files_round_trip_and_bad_ones_are_refused() {
    for p in presets() {
        let text = p.to_json();
        assert_eq!(read_style(&text).unwrap(), p);
    }
    let mut copied = StyleRecipe { zoom: Some(Zoom { every_seconds: 3.2, scale: 1.12 }), ending: Some("cta-follow".into()), ..StyleRecipe::default() };
    copied.captions =
        Some(StyleCaptions { place: CaptionPlace::Middle, size: 1.4, highlight: Some("#ffd60a".into()), animation: CaptionAnimation::Words, font: None });
    let text = copied.to_json();
    assert!(text.contains("\"everySeconds\"") && text.contains("\"9:16\""), "{text}");
    assert_eq!(read_style(&text).unwrap(), copied);
    let newer = text.replace("\"version\": 1", "\"version\": 99");
    assert!(read_style(&newer).unwrap_err().to_string().contains("newer Qassa"));
    let bad = text.replace("cta-follow", "../../secret");
    assert!(read_style(&bad).is_err());
    let huge = text.replace("\"scale\": 1.12", "\"scale\": 9.0");
    assert!(read_style(&huge).is_err());
    assert!(read_style("not json").is_err());
}

#[test]
fn presets_are_named_by_what_they_are() {
    let p = presets();
    let ids: Vec<&str> = p.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, PRESET_IDS);
    let names: Vec<&str> = p.iter().map(|r| r.name.en.as_str()).collect();
    assert_eq!(
        names,
        [
            "Fast hype",
            "Calm vlog",
            "Podcast clip",
            "Explainer",
            "Documentary",
            "Gulf storytelling",
            "Breaking news",
            "Meme edit",
            "Product ad",
            "Cinematic travel",
            "Tutorial",
            "Motivational"
        ]
    );
    let gulf = preset("gulf-storytelling").unwrap();
    assert_eq!(gulf.name.ar, "حكواتي");
    assert_eq!(gulf.music.unwrap().mood, qassa_music::Mood::Arabic);
    assert!(gulf.look.warmth > 0.2 && gulf.language.as_deref() == Some("ar"));
    assert!(p.iter().all(|r| !r.name.ar.is_empty()));
    for r in &p {
        if let Some(e) = &r.ending {
            assert!(library::is_ending(e), "{e} is an outro or a call to action");
        }
    }
}

#[test]
fn the_style_card_reads_in_both_languages() {
    let mut full = preset("fast-hype").unwrap();
    full.on_beat.on = true;
    full.ending = Some("cta-shop-now".into());
    let mut styles = presets();
    styles.push(full);
    styles.push(StyleRecipe::default());
    for r in &styles {
        let en = describe(r, "en");
        let ar = describe(r, "ar");
        assert_eq!(en.len(), ar.len());
        for (e, a) in en.iter().zip(&ar) {
            assert_eq!(e.id, a.id);
            assert!(PARTS.contains(&e.id.as_str()));
            assert!(!e.text.trim().is_empty() && !a.text.trim().is_empty(), "{}: {e:?} {a:?}", r.id);
            assert!(a.text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)), "{a:?}");
            assert!(!a.text.chars().any(|c| ('\u{0660}'..='\u{0669}').contains(&c)), "Western digits: {a:?}");
        }
    }
    let fast = describe(&preset("fast-hype").unwrap(), "en");
    let text = |id: &str| fast.iter().find(|l| l.id == id).map(|l| l.text.clone()).unwrap();
    assert_eq!(text("pace"), "New shot every 1.5 s, pauses over 0.4 s cut");
    assert_eq!(text("captions"), "Big centred captions, yellow highlight, popping in");
    assert_eq!(text("zoom"), "Push-in zoom every 3 s");
    assert_eq!(text("sfx"), "Whoosh on cuts");
    assert_eq!(text("music"), "Upbeat music near 120 BPM, quieter under the voice");
    assert_eq!(text("look"), "Warm, punchy colour");
    let ar = describe(&StyleRecipe { shot_seconds: 1.8, ..StyleRecipe::default() }, "ar");
    assert!(ar[0].text.starts_with("لقطة جديدة كل 1.8 ث"), "{}", ar[0].text);
}

#[test]
fn suggestions_fit_the_video() {
    assert_eq!(suggest(&Signals { speech: true, face: true, product: false }), ["fast-hype", "explainer", "podcast-clip"]);
    let quiet = suggest(&Signals::default());
    assert_eq!(&quiet[..2], ["cinematic-travel", "meme-edit"]);
    assert_eq!(suggest(&Signals { product: true, ..Signals::default() })[0], "product-ad");
    for s in [Signals::default(), Signals { speech: true, ..Signals::default() }] {
        let picks = suggest(&s);
        assert_eq!(picks.len(), 3);
        assert!(picks.iter().all(|id| preset(id).is_some()));
    }
    assert_eq!(Signals::from_timeline(&talking()), Signals { speech: true, face: true, product: false });
}
