//! Subtitles written inside the MP4 as a track players can turn on.

use qassa_media::*;
use qassa_timeline::Time;

#[test]
fn subtitles_go_inside_the_video_and_read_back() {
    let dir = std::env::temp_dir().join("qassa-media-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("soft-subs.mp4");
    let (w, h) = (320u32, 180u32);
    let mut writer = Mp4Writer::create(&path, w, h, (30, 1), 48_000, VideoQuality { hardware: false, ..VideoQuality::default() }).unwrap();
    for i in 0..60 {
        writer.write_video(&RgbaFrame { width: w, height: h, data: vec![(i * 4) as u8; (w * h * 4) as usize], time: Time::ZERO }, i).unwrap();
        writer.write_audio(&vec![0.0; 1600 * 2]).unwrap();
    }
    writer.finish().unwrap();
    let before = probe(&path).unwrap();

    let cues =
        vec![(Time::from_seconds(0.2), Time::from_seconds(0.9), "Hello".to_string()), (Time::from_seconds(1.1), Time::from_seconds(1.8), "مرحبا".to_string())];
    add_soft_subtitles(&path, &cues, "ar").unwrap();

    let after = probe(&path).unwrap();
    assert_eq!((after.width, after.height, after.has_audio), (before.width, before.height, true));
    assert!((after.duration.as_seconds() - before.duration.as_seconds()).abs() < 0.1);
    assert!(!path.with_extension("subs.part").exists());

    ffmpeg_next::init().unwrap();
    let mut input = ffmpeg_next::format::input(&path).unwrap();
    let stream = input.streams().find(|s| s.parameters().medium() == ffmpeg_next::media::Type::Subtitle).expect("a subtitle track");
    assert_eq!(stream.parameters().id(), ffmpeg_next::codec::Id::MOV_TEXT);
    assert_eq!(stream.metadata().get("language"), Some("ara"));
    let index = stream.index();
    let texts: Vec<String> = input
        .packets()
        .filter(|(s, _)| s.index() == index)
        .filter_map(|(_, p)| p.data().map(|d| String::from_utf8_lossy(&d[2..]).to_string()))
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(texts, ["Hello", "مرحبا"]);
}

#[test]
fn no_cues_leaves_the_file_alone() {
    let path = std::env::temp_dir().join("qassa-media-tests").join("does-not-exist.mp4");
    add_soft_subtitles(&path, &[], "en").unwrap();
}
