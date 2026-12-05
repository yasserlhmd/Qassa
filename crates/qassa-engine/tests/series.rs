//! An episode of a series: clips added get the series' look and go before
//! the ending, which stays last; an ending card moves to the new end.
use qassa_engine::Engine;
use qassa_timeline::{Episode, Look, Overlay, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn video(name: &str, secs: u32) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let mp4 = dir.join(format!("{name}.mp4"));
    if !mp4.exists() {
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &format!("testsrc2=s=160x120:d={secs}:r=10")])
            .args(["-vf", "format=yuv420p", "-c:v", "libx264"])
            .arg(&mp4)
            .status()
            .unwrap()
            .success());
    }
    mp4
}

#[test]
fn clips_added_to_an_episode_get_the_look_and_go_before_the_ending() {
    let settings = qassa_timeline::Settings { width: 160, height: 120, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    let ids = engine.import(&[&video("series-intro", 1), &video("series-outro", 2)]).unwrap();
    let warm = Look { preset: Some("warm".into()), warmth: 0.5, grain: 0.2, ..Default::default() };
    let mut tl = engine.timeline().clone();
    tl.episode = Some(Episode { series: "Kitchen".into(), number: 2, look: Some(warm.clone()), outro: Some(ids[1].clone()) });
    let mut engine = Engine::new(tl);

    let new = engine.import(&[&video("series-body", 3)]).unwrap();
    let track = &engine.timeline().tracks[0];
    let order: Vec<_> = track.clips.iter().map(|c| c.id.clone()).collect();
    assert_eq!(order, vec![ids[0].clone(), new[0].clone(), ids[1].clone()], "the ending stays last");
    let body = &track.clips[1];
    assert_eq!(body.look.as_ref(), Some(&warm));
    assert_eq!(track.clips[2].start, body.start + body.duration);
    assert!(track.clips[0].look.is_none(), "clips already there are left as they were");

    // One undo takes the new clip away and puts the ending back.
    assert!(engine.undo());
    assert_eq!(engine.timeline().tracks[0].clips.len(), 2);
    assert_eq!(engine.timeline().tracks[0].clips[1].start, engine.timeline().tracks[0].clips[0].duration);
}

#[test]
fn an_ending_card_moves_to_the_end_as_clips_are_added() {
    let settings = qassa_timeline::Settings { width: 160, height: 120, ..Default::default() };
    let card = Overlay {
        id: "outro".into(),
        item: "outro-thanks-minimal".into(),
        file: "outros/thanks-minimal.json".into(),
        x: 0.5,
        y: 0.5,
        size: 1.0,
        start: Time::ZERO,
        duration: Time::from_seconds(1.0),
        texts: Default::default(),
        full: true,
        fixed_colours: false,
        fields: vec![],
        animate: None,
    };
    let tl = qassa_timeline::Timeline {
        settings,
        overlays: vec![card],
        episode: Some(Episode { series: "Kitchen".into(), number: 1, look: None, outro: Some("outro".into()) }),
        ..Default::default()
    };
    let mut engine = Engine::new(tl);
    engine.import(&[&video("series-body", 3)]).unwrap();
    let end = engine.timeline().duration();
    let o = &engine.timeline().overlays[0];
    assert_eq!(o.start + o.duration, end);
}
