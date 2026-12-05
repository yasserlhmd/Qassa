use qassa_handoff::{to_fcpxml, to_mlt, to_otio};
use qassa_timeline::{Asset, AssetKind, AudioSetup, Clip, Rational, Time, Timeline, Track, TrackKind};
use serde_json::Value;

const FPS: Rational = Rational::new(30000, 1001);
const ARABIC: &str = "/home/u/فيديو 1.mp4";
const ARABIC_URL: &str = "file:///home/u/%D9%81%D9%8A%D8%AF%D9%8A%D9%88%201.mp4";

fn f(n: i64) -> Time {
    Time::from_frame(n, FPS)
}

fn asset(id: &str, kind: AssetKind, path: &str, frames: i64, has_audio: bool) -> Asset {
    Asset { id: id.into(), kind, path: path.into(), duration: f(frames), width: 1920, height: 1080, has_audio, audio: AudioSetup::default() }
}

/// Main (bottom) video track: a clip, an empty stretch, a trimmed clip, a
/// clip at double speed. A video track over it with one clip, and an audio
/// track with music. Qassa draws the first track of the list on top.
fn timeline() -> Timeline {
    let mut tl = Timeline::default();
    tl.settings.fps = FPS;
    tl.settings.width = 1080;
    tl.settings.height = 1920;
    for a in [
        asset("a1", AssetKind::Video, ARABIC, 1800, true),
        asset("a2", AssetKind::Video, "/home/u/broll & <more>.mov", 900, false),
        asset("a3", AssetKind::Audio, "/home/u/music.wav", 3600, false),
    ] {
        tl.assets.insert(a.id.clone(), a);
    }
    let mut v1 = Track::new("v1", TrackKind::Video);
    v1.name = "Video 1".into();
    v1.clips.push(Clip::new("c1", "a1", f(0), f(0), f(90)));
    v1.clips.push(Clip::new("c2", "a1", f(120), f(300), f(60)));
    let mut fast = Clip::new("c3", "a2", f(180), f(0), f(60));
    fast.speed = 2.0;
    v1.clips.push(fast);
    let mut v2 = Track::new("v2", TrackKind::Video);
    v2.name = "B-roll".into();
    v2.clips.push(Clip::new("c4", "a2", f(30), f(10), f(45)));
    let mut a = Track::new("m", TrackKind::Audio);
    a.name = "Music".into();
    let mut music = Clip::new("c5", "a3", f(0), f(0), f(300));
    music.volume = 0.5;
    a.clips.push(music);
    tl.tracks = vec![v2, v1, a];
    tl
}

fn parse(xml: &str) -> roxmltree::Document<'_> {
    let opts = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    roxmltree::Document::parse_with_options(xml, opts).expect("well-formed XML")
}

fn xmllint(xml: &str, file: &str) {
    if std::process::Command::new("xmllint").arg("--version").output().is_err() {
        return;
    }
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(file);
    std::fs::write(&path, xml).unwrap();
    let out = std::process::Command::new("xmllint").arg("--noout").arg(&path).output().unwrap();
    assert!(out.status.success(), "xmllint: {}", String::from_utf8_lossy(&out.stderr));
}

fn kids<'a, 'i>(n: roxmltree::Node<'a, 'i>, tag: &str) -> Vec<roxmltree::Node<'a, 'i>> {
    n.children().filter(|c| c.has_tag_name(tag)).collect()
}

#[test]
fn fcpxml_spine_lanes_and_times() {
    let xml = to_fcpxml(&timeline(), "حلقة \"1\" & co");
    xmllint(&xml, "handoff.fcpxml");
    let doc = parse(&xml);
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "fcpxml");
    assert_eq!(root.attribute("version"), Some("1.9"));

    let format = doc.descendants().find(|n| n.has_tag_name("format")).unwrap();
    assert_eq!(format.attribute("frameDuration"), Some("1001/30000s"));
    assert_eq!(format.attribute("width"), Some("1080"));

    let assets: Vec<_> = doc.descendants().filter(|n| n.has_tag_name("asset")).collect();
    assert_eq!(assets.len(), 3);
    let srcs: Vec<&str> = doc.descendants().filter(|n| n.has_tag_name("media-rep")).filter_map(|n| n.attribute("src")).collect();
    assert!(srcs.contains(&ARABIC_URL), "{srcs:?}");
    assert!(srcs.contains(&"file:///home/u/broll%20%26%20%3Cmore%3E.mov"), "{srcs:?}");

    let project = doc.descendants().find(|n| n.has_tag_name("project")).unwrap();
    assert_eq!(project.attribute("name"), Some("حلقة \"1\" & co"));
    let seq = doc.descendants().find(|n| n.has_tag_name("sequence")).unwrap();
    assert_eq!(seq.attribute("duration"), Some("300300/30000s"));
    assert_eq!(seq.attribute("tcFormat"), Some("DF"));

    let spine = doc.descendants().find(|n| n.has_tag_name("spine")).unwrap();
    let items: Vec<_> = spine.children().filter(|n| n.is_element()).collect();
    let tags: Vec<&str> = items.iter().map(|n| n.tag_name().name()).collect();
    assert_eq!(tags, ["asset-clip", "gap", "asset-clip", "asset-clip", "gap"]);
    let offsets: Vec<&str> = items.iter().map(|n| n.attribute("offset").unwrap()).collect();
    assert_eq!(offsets, ["0s", "90090/30000s", "120120/30000s", "180180/30000s", "240240/30000s"]);
    let durations: Vec<&str> = items.iter().map(|n| n.attribute("duration").unwrap()).collect();
    assert_eq!(durations, ["90090/30000s", "30030/30000s", "60060/30000s", "60060/30000s", "60060/30000s"]);

    // The Arabic name survives; the trimmed clip starts 300 frames into the file.
    assert_eq!(items[0].attribute("name"), Some("فيديو 1"));
    assert_eq!(items[2].attribute("start"), Some("300300/30000s"));

    // Double speed: 60 timeline frames play 120 frames of media.
    let pts: Vec<_> = items[3].descendants().filter(|n| n.has_tag_name("timept")).collect();
    assert_eq!(pts.len(), 2);
    assert_eq!((pts[0].attribute("time"), pts[0].attribute("value")), (Some("0s"), Some("0s")));
    assert_eq!((pts[1].attribute("time"), pts[1].attribute("value")), (Some("60060/30000s"), Some("120120/30000s")));

    // Connected clips: the B-roll over the main track and the music under
    // it, both hanging from the first clip.
    let connected = kids(items[0], "asset-clip");
    assert_eq!(connected.len(), 2);
    let broll = connected.iter().find(|n| n.attribute("lane") == Some("1")).expect("video lane");
    assert_eq!(broll.attribute("offset"), Some("30030/30000s"));
    assert_eq!(broll.attribute("start"), Some("10010/30000s"));
    assert_eq!(broll.attribute("duration"), Some("45045/30000s"));
    let music = connected.iter().find(|n| n.attribute("lane") == Some("-1")).expect("audio lane");
    assert_eq!(music.attribute("offset"), Some("0s"));
    assert_eq!(music.attribute("duration"), Some("300300/30000s"));
    let vol = music.children().find(|n| n.has_tag_name("adjust-volume")).unwrap();
    assert_eq!(vol.attribute("amount"), Some("-6.02dB"));
    assert_eq!(doc.descendants().filter(|n| n.has_tag_name("asset-clip")).count(), 5);
}

#[test]
fn fcpxml_connects_to_gaps_and_stacks_lanes() {
    // A clip that starts in an empty stretch of the main track hangs from the
    // gap; a third video track on top gets the next lane up.
    let mut tl = timeline();
    let mut top = Track::new("top", TrackKind::Video);
    top.clips.push(Clip::new("t1", "a2", f(100), f(0), f(10)));
    tl.tracks.insert(0, top);
    let xml = to_fcpxml(&tl, "x");
    let doc = parse(&xml);
    let gap = doc.descendants().find(|n| n.has_tag_name("gap")).unwrap();
    let t1 = kids(gap, "asset-clip");
    assert_eq!(t1.len(), 1);
    assert_eq!(t1[0].attribute("lane"), Some("2"));
    assert_eq!(t1[0].attribute("offset"), Some("10010/30000s"));
}

#[test]
fn muted_and_hidden_tracks_are_switched_off() {
    let mut tl = timeline();
    tl.tracks[0].hidden = true;
    tl.tracks[2].muted = true;
    tl.tracks[1].muted = true;

    let xml = to_fcpxml(&tl, "x");
    let doc = parse(&xml);
    let connected: Vec<_> = doc.descendants().filter(|n| n.attribute("lane").is_some()).collect();
    assert!(connected.iter().all(|n| n.attribute("enabled") == Some("0")));
    let first = doc.descendants().find(|n| n.has_tag_name("spine")).unwrap().first_element_child().unwrap();
    assert_eq!(first.attribute("srcEnable"), Some("video"));

    let otio: Value = serde_json::from_str(&to_otio(&tl, "x")).unwrap();
    let tracks = otio["tracks"]["children"].as_array().unwrap();
    let enabled: Vec<bool> = tracks.iter().map(|t| t["enabled"].as_bool().unwrap()).collect();
    assert_eq!(enabled, [true, false, false]); // main, B-roll (hidden), music (muted)

    let mlt = to_mlt(&tl, "x");
    let doc = parse(&mlt);
    let hides: Vec<Option<&str>> = doc.descendants().filter(|n| n.has_tag_name("track")).map(|n| n.attribute("hide")).collect();
    assert_eq!(hides, [None, Some("both"), Some("audio"), Some("video")]);
}

#[test]
fn otio_schema_and_ranges() {
    let json = to_otio(&timeline(), "حلقة");
    let v: Value = serde_json::from_str(&json).expect("valid JSON");
    assert_eq!(v["OTIO_SCHEMA"], "Timeline.1");
    assert_eq!(v["name"], "حلقة");
    assert_eq!(v["tracks"]["OTIO_SCHEMA"], "Stack.1");
    let tracks = v["tracks"]["children"].as_array().unwrap();
    assert_eq!(tracks.len(), 3);
    for t in tracks {
        assert_eq!(t["OTIO_SCHEMA"], "Track.1");
    }
    let kinds: Vec<&str> = tracks.iter().map(|t| t["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["Video", "Video", "Audio"]);
    let names: Vec<&str> = tracks.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Video 1", "B-roll", "Music"]);

    let schemas = |t: &Value| t["children"].as_array().unwrap().iter().map(|c| c["OTIO_SCHEMA"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(schemas(&tracks[0]), ["Clip.2", "Gap.1", "Clip.2", "Clip.2"]);
    assert_eq!(schemas(&tracks[1]), ["Gap.1", "Clip.2"]);
    assert_eq!(schemas(&tracks[2]), ["Clip.2"]);

    let main = tracks[0]["children"].as_array().unwrap();
    let rate = main[0]["source_range"]["duration"]["rate"].as_f64().unwrap();
    assert!((rate - 30000.0 / 1001.0).abs() < 1e-9);
    assert_eq!(main[0]["source_range"]["duration"]["OTIO_SCHEMA"], "RationalTime.1");
    assert_eq!(main[0]["source_range"]["duration"]["value"], 90.0);
    assert_eq!(main[1]["source_range"]["duration"]["value"], 30.0);
    assert_eq!(main[2]["source_range"]["start_time"]["value"], 300.0);
    assert_eq!(main[2]["source_range"]["duration"]["value"], 60.0);
    let r = &main[0]["media_references"]["DEFAULT_MEDIA"];
    assert_eq!(r["OTIO_SCHEMA"], "ExternalReference.1");
    assert_eq!(r["target_url"], ARABIC_URL);
    assert_eq!(r["available_range"]["duration"]["value"], 1800.0);
    assert_eq!(main[0]["active_media_reference_key"], "DEFAULT_MEDIA");
    assert_eq!(main[0]["name"], "فيديو 1");

    let warp = &main[3]["effects"][0];
    assert_eq!(warp["OTIO_SCHEMA"], "LinearTimeWarp.1");
    assert_eq!(warp["time_scalar"], 2.0);
    assert_eq!(main[3]["source_range"]["duration"]["value"], 60.0);

    let music = &tracks[2]["children"][0];
    assert_eq!(music["metadata"]["qassa"]["volume"], 0.5);
}

#[test]
fn mlt_playlists_and_producers() {
    let xml = to_mlt(&timeline(), "حلقة & co");
    xmllint(&xml, "handoff.mlt");
    let doc = parse(&xml);
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "mlt");
    assert_eq!(root.attribute("title"), Some("حلقة & co"));
    let profile = kids(root, "profile")[0];
    assert_eq!(profile.attribute("frame_rate_num"), Some("30000"));
    assert_eq!(profile.attribute("frame_rate_den"), Some("1001"));
    assert_eq!(profile.attribute("display_aspect_num"), Some("9"));
    assert_eq!(profile.attribute("display_aspect_den"), Some("16"));

    let prop = |n: roxmltree::Node, name: &str| {
        n.children().find(|c| c.has_tag_name("property") && c.attribute("name") == Some(name)).and_then(|c| c.text()).map(str::to_owned)
    };
    let producers = kids(root, "producer");
    // Three files, the B-roll once more at double speed, and the black background.
    assert_eq!(producers.len(), 5);
    let resources: Vec<String> = producers.iter().filter_map(|p| prop(*p, "resource")).collect();
    assert!(resources.contains(&ARABIC.to_owned()), "{resources:?}");
    assert!(resources.contains(&"2:/home/u/broll & <more>.mov".to_owned()), "{resources:?}");
    let warp = producers.iter().find(|p| prop(**p, "mlt_service").as_deref() == Some("timewarp")).unwrap();
    let warp_id = warp.attribute("id").unwrap();

    let playlist = |id: &str| kids(root, "playlist").into_iter().find(|p| p.attribute("id") == Some(id)).unwrap();
    let main = playlist("playlist1");
    let items: Vec<_> = main.children().filter(|n| n.has_tag_name("entry") || n.has_tag_name("blank")).collect();
    let tags: Vec<&str> = items.iter().map(|n| n.tag_name().name()).collect();
    assert_eq!(tags, ["entry", "blank", "entry", "entry"]);
    assert_eq!((items[0].attribute("in"), items[0].attribute("out")), (Some("0"), Some("89")));
    assert_eq!(items[1].attribute("length"), Some("30"));
    assert_eq!((items[2].attribute("in"), items[2].attribute("out")), (Some("300"), Some("359")));
    assert_eq!(items[3].attribute("producer"), Some(warp_id));
    assert_eq!((items[3].attribute("in"), items[3].attribute("out")), (Some("0"), Some("59")));

    let broll = playlist("playlist0");
    let items: Vec<_> = broll.children().filter(|n| n.is_element() && !n.has_tag_name("property")).collect();
    assert_eq!(items[0].attribute("length"), Some("30"));
    assert_eq!((items[1].attribute("in"), items[1].attribute("out")), (Some("10"), Some("54")));

    let music = playlist("playlist2");
    assert_eq!(prop(music, "kdenlive:audio_track").as_deref(), Some("1"));
    let filter = music.descendants().find(|n| n.has_tag_name("filter")).unwrap();
    assert_eq!(prop(filter, "mlt_service").as_deref(), Some("volume"));
    assert_eq!(prop(filter, "level").as_deref(), Some("-6.02"));

    let tractor = kids(root, "tractor")[0];
    assert_eq!(tractor.attribute("out"), Some("299"));
    let tracks: Vec<&str> = kids(tractor, "track").iter().map(|t| t.attribute("producer").unwrap()).collect();
    assert_eq!(tracks, ["background", "playlist2", "playlist1", "playlist0"]); // audio, main, B-roll
    assert_eq!(kids(tractor, "transition").len(), 3 + 2);
}

#[test]
fn empty_timeline_still_exports() {
    let tl = Timeline::default();
    parse(&to_fcpxml(&tl, "empty"));
    parse(&to_mlt(&tl, "empty"));
    let v: Value = serde_json::from_str(&to_otio(&tl, "empty")).unwrap();
    assert_eq!(v["tracks"]["children"].as_array().unwrap().len(), 0);
}
