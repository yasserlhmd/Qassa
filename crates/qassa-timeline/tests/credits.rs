use qassa_timeline::*;

fn picture(id: &str) -> Asset {
    Asset {
        id: id.into(),
        kind: AssetKind::Image,
        path: format!("/stock/{id}.jpg"),
        duration: Time::ZERO,
        width: 1280,
        height: 720,
        has_audio: false,
        audio: Default::default(),
    }
}

fn credit(licence: &str) -> Credit {
    Credit {
        source_url: "https://commons.wikimedia.org/wiki/File:Window.jpg".into(),
        author: "A. Maker".into(),
        licence: licence.into(),
        site: "Wikimedia Commons".into(),
        title: "Window".into(),
        licence_url: String::new(),
    }
}

#[test]
fn a_picture_found_online_keeps_its_credit_and_it_undoes_with_the_file() {
    let mut ed = Editor::new(Timeline::default());
    let c = credit("CC BY-SA 4.0");
    ed.apply("Add scenes", vec![Op::AddAsset { asset: picture("p1") }, Op::SetCredit { asset: "p1".into(), credit: Some(c.clone()) }]).unwrap();
    assert_eq!(ed.timeline().credits.get(&Id::from("p1")), Some(&c));
    let json = ed.timeline().to_json();
    assert!(json.contains("sourceUrl") && json.contains("CC BY-SA 4.0"), "{json}");
    assert_eq!(Timeline::from_json(&json).unwrap().credits.len(), 1);
    assert!(ed.undo());
    assert!(ed.timeline().credits.is_empty() && ed.timeline().assets.is_empty());
    assert!(ed.apply("x", vec![Op::SetCredit { asset: "nope".into(), credit: Some(c) }]).is_err());
    let old: Timeline = serde_json::from_str(r#"{"formatVersion":2}"#).unwrap();
    assert!(old.credits.is_empty());
    assert!(!old.to_json().contains("credits"), "nothing written when there are none");
}

#[test]
fn which_licences_ask_for_a_credit_and_which_share_alike() {
    assert!(credit("CC BY 4.0").needs_credit() && !credit("CC BY 4.0").share_alike());
    assert!(credit("CC BY-SA 3.0").needs_credit() && credit("CC BY-SA 3.0").share_alike());
    assert!(credit("cc-by-sa-4.0").share_alike());
    for free in ["CC0", "CC0 1.0", "Pexels License", "Pixabay Content License"] {
        assert!(!credit(free).needs_credit() && !credit(free).share_alike(), "{free}");
    }
}

#[test]
fn creative_commons_licences_have_a_page_to_read() {
    assert_eq!(Credit::cc_url("CC BY-SA 4.0").as_deref(), Some("https://creativecommons.org/licenses/by-sa/4.0/"));
    assert_eq!(Credit::cc_url("CC BY 2.0").as_deref(), Some("https://creativecommons.org/licenses/by/2.0/"));
    assert_eq!(Credit::cc_url("CC BY").as_deref(), Some("https://creativecommons.org/licenses/by/4.0/"));
    assert_eq!(Credit::cc_url("CC0").as_deref(), Some("https://creativecommons.org/publicdomain/zero/1.0/"));
    assert_eq!(Credit::cc_url("Pexels License"), None);
    assert_eq!(Credit::cc_url("CC BY-NC 4.0"), None);
}
