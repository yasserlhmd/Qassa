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
