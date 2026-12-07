use qassa_timeline::*;

fn voice_asset(id: &str) -> Asset {
    Asset {
        id: id.into(),
        kind: AssetKind::Audio,
        path: format!("/v/{id}.wav"),
        duration: Time::from_seconds(2.0),
        width: 0,
        height: 0,
        has_audio: true,
        audio: Default::default(),
    }
}

#[test]
fn a_cloned_voice_is_marked_and_the_mark_undoes_with_its_file() {
    let mut ed = Editor::new(Timeline::default());
    let mark = AiMade { kind: AiKind::ClonedVoice, voice: "Yaser".into() };
    ed.apply("Read text aloud", vec![Op::AddAsset { asset: voice_asset("a1") }, Op::SetAiMade { asset: "a1".into(), mark: Some(mark.clone()) }]).unwrap();
    assert_eq!(ed.timeline().ai_made.get(&Id::from("a1")), Some(&mark));
    // It is saved with the project and read back.
    let json = serde_json::to_string(ed.timeline()).unwrap();
    assert!(json.contains("clonedVoice"), "{json}");
    let back: Timeline = serde_json::from_str(&json).unwrap();
    assert_eq!(back.ai_made.len(), 1);
    assert!(ed.undo());
    assert!(ed.timeline().ai_made.is_empty());
    assert!(ed.timeline().assets.is_empty());
    // A file that is not there can't be marked.
    assert!(ed.apply("x", vec![Op::SetAiMade { asset: "nope".into(), mark: Some(mark) }]).is_err());
    // Old projects without marks still open.
    let old: Timeline = serde_json::from_str(r#"{"formatVersion":1}"#).unwrap();
    assert!(old.ai_made.is_empty());
}

#[test]
fn moved_lips_and_talking_photos_are_picture_marks_saved_by_name() {
    for (kind, name) in [(AiKind::LipSync, "lipSync"), (AiKind::TalkingPhoto, "talkingPhoto")] {
        let json = serde_json::to_string(&AiMade { kind, voice: "Sara".into() }).unwrap();
        assert!(json.contains(name), "{json}");
        assert!(kind.is_picture());
    }
    assert!(!AiKind::ClonedVoice.is_picture() && !AiKind::ConvertedVoice.is_picture());
}

#[test]
fn a_mark_from_a_newer_qassa_is_kept_as_ai_and_the_project_is_not_saved() {
    let mut ed = Editor::new(Timeline::default());
    let mark = AiMade { kind: AiKind::ClonedVoice, voice: "Sara".into() };
    ed.apply("x", vec![Op::AddAsset { asset: voice_asset("a1") }, Op::SetAiMade { asset: "a1".into(), mark: Some(mark) }]).unwrap();
    // A newer version wrote a kind this one doesn't know.
    let json = ed.timeline().to_json().replace("clonedVoice", "faceSwap").replace(&format!("\"formatVersion\": {FORMAT_VERSION}"), "\"formatVersion\": 99");
    assert!(json.contains("faceSwap") && json.contains("99"), "{json}");
    let tl = Timeline::from_json(&json).unwrap();
    let mark = &tl.ai_made[&Id::from("a1")];
    assert_eq!(mark.kind, AiKind::Unknown);
    assert!(mark.kind.is_picture(), "an unknown kind asks for the stricter label");
    assert!(tl.newer_format());
    // Older files are raised to this version and can be saved.
    let old = Timeline::from_json(r#"{"formatVersion":1}"#).unwrap();
    assert_eq!(old.format_version, FORMAT_VERSION);
    assert!(!old.newer_format());
    assert!(!Timeline::default().newer_format());
}

#[test]
fn made_things_are_saved_by_name_and_read_by_older_versions_as_ai() {
    for (kind, name) in
        [(AiKind::MadePicture, "madePicture"), (AiKind::MadeClip, "madeClip"), (AiKind::MadeMusic, "madeMusic"), (AiKind::DepthMotion, "depthMotion")]
    {
        let json = serde_json::to_string(&AiMade { kind, voice: String::new() }).unwrap();
        assert!(json.contains(&format!("\"{name}\"")), "{json}");
        let back: AiMade = serde_json::from_str(&json).unwrap();
        assert_eq!(back.kind, kind);
        assert!(kind.is_made() && !kind.is_picture(), "{kind:?}: made, no face changed");
    }
    assert!(!AiKind::ClonedVoice.is_made() && !AiKind::Unknown.is_made());
}
