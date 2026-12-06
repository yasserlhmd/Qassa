//! Placing a device in a tier and saying what each feature does there.

use qassa_engine::device::*;

fn facts(ram: f32, card: Option<f32>) -> Facts {
    Facts {
        os: "linux".into(),
        cpu: "Test CPU".into(),
        cores: 8,
        memory_gb: ram,
        gpus: card.map(|m| vec![Gpu { name: "Card".into(), vendor: "nvidia".into(), discrete: true, memory_gb: Some(m) }]).unwrap_or_default(),
        ..Facts::default()
    }
}

fn fast() -> Speed {
    Speed { encode_fps: 60.0, decode_fps: 120.0 }
}

fn profile(f: Facts, speed: Speed, encoder: &str) -> Profile {
    let tier = tier_of(&f, &speed);
    Profile { version: PROFILE_VERSION, fingerprint: f.fingerprint(), facts: f, speed, tier: Some(tier), encoder: encoder.into(), ..Profile::default() }
}

#[test]
fn tiers_follow_memory_and_graphics_card() {
    assert_eq!(tier_of(&facts(4.0, None), &fast()), Tier::Basic);
    assert_eq!(tier_of(&facts(8.0, None), &fast()), Tier::Light);
    assert_eq!(tier_of(&facts(16.0, None), &fast()), Tier::Standard);
    assert_eq!(tier_of(&facts(16.0, Some(8.0)), &fast()), Tier::Strong);
    assert_eq!(tier_of(&facts(32.0, Some(16.0)), &fast()), Tier::Workstation);
    // A big card with little memory is not a workstation.
    assert_eq!(tier_of(&facts(16.0, Some(16.0)), &fast()), Tier::Strong);
}

#[test]
fn a_slow_speed_test_drops_one_tier() {
    let slow = Speed { encode_fps: 8.0, decode_fps: 30.0 };
    assert_eq!(tier_of(&facts(16.0, Some(8.0)), &slow), Tier::Standard);
    assert_eq!(tier_of(&facts(4.0, None), &slow), Tier::Basic);
}

#[test]
fn macs_apple_silicon_and_intel() {
    let m = Facts { os: "macos".into(), arm: true, gpus: vec![], ..facts(16.0, None) };
    assert_eq!(tier_of(&m, &fast()), Tier::Strong);
    let intel = Facts { arm: false, ..m };
    assert_eq!(tier_of(&intel, &fast()), Tier::Light);
}

#[test]
fn model_sizes_by_tier() {
    assert_eq!(whisper_for(Tier::Basic), "base");
    assert_eq!(whisper_for(Tier::Light), "small");
    assert_eq!(whisper_for(Tier::Strong), "turbo");
    assert_eq!(llm_for(Tier::Basic), "0.6b");
    assert_eq!(llm_for(Tier::Light), "1.7b");
    assert_eq!(llm_for(Tier::Workstation), "4b");
}

#[test]
fn every_feature_gets_a_row() {
    let strong = verdicts(&profile(facts(32.0, Some(16.0)), fast(), "nvenc"));
    assert_eq!(strong.len(), 11);
    assert!(strong.iter().all(|v| v.level == Level::Fast), "{strong:?}");
    let basic = verdicts(&profile(facts(4.0, None), Speed { encode_fps: 5.0, decode_fps: 10.0 }, "x264"));
    let level = |f: &str| basic.iter().find(|v| v.feature == f).unwrap().level;
    assert_eq!(level("captions"), Level::Lighter);
    assert_eq!(level("presenter"), Level::NotHere);
    assert_eq!(level("export"), Level::Slower);
    assert_eq!(basic.iter().find(|v| v.feature == "captions").unwrap().model.as_deref(), Some("base"));
    // Times are rounded to half minutes and never zero.
    assert!(basic.iter().filter_map(|v| v.minutes_per_10).all(|m| m >= 1.0 && (m * 2.0).fract() == 0.0));
}

fn phone(ram: f32) -> Facts {
    Facts { os: "android".into(), arm: true, on_battery: Some(true), ..facts(ram, None) }
}

#[test]
fn phones_are_basic_or_light() {
    assert_eq!(tier_of(&phone(4.0), &fast()), Tier::Basic);
    assert_eq!(tier_of(&phone(8.0), &fast()), Tier::Light);
    // Even a phone with a lot of memory is not placed with desktop computers.
    assert_eq!(tier_of(&phone(16.0), &fast()), Tier::Light);
    assert_eq!(tier_of(&phone(12.0), &Speed { encode_fps: 6.0, decode_fps: 20.0 }), Tier::Basic);
    assert!(phone(8.0).phone() && !facts(8.0, None).phone());
}

#[test]
fn on_a_phone_the_heavy_ai_has_a_way_out() {
    let p = profile(phone(8.0), Speed { encode_fps: 40.0, decode_fps: 80.0 }, "x264");
    let v = verdicts(&p);
    assert_eq!(v.len(), 11, "the same rows as on a computer");
    let row = |v: &[Verdict], f: &str| v.iter().find(|r| r.feature == f).unwrap().clone();
    assert_eq!(row(&v, "captions").model.as_deref(), Some("small"));
    assert_eq!(row(&v, "captions").level, Level::Lighter);
    // Copied voices need the AI helper program, which phones do not have.
    for f in ["shorts", "translate", "readAloud", "yourVoice", "presenter"] {
        assert_eq!(row(&v, f).level, Level::NotHere, "{f}");
    }
    // With their own AI key, Shorts and translating work on the phone too.
    let mut own = p.clone();
    own.overrides.insert("shorts".into(), "own".into());
    let v = verdicts(&own);
    assert_eq!(row(&v, "shorts").level, Level::Fast);
    assert_eq!(row(&v, "translate").level, Level::Fast);
    // A small phone gets the smallest captions model and no background.
    let small = verdicts(&profile(phone(4.0), fast(), "x264"));
    assert_eq!(row(&small, "captions").model.as_deref(), Some("base"));
    assert_eq!(row(&small, "background").level, Level::NotHere);
    assert!(!tips(&profile(phone(4.0), fast(), "x264")).contains(&"freeMemory"));
}

#[test]
fn the_presenter_needs_a_graphics_card_that_can_run_it() {
    let nvidia = |gb: f32| presenter_fit(&facts(32.0, Some(gb)));
    assert_eq!((nvidia(16.0).accel, nvidia(16.0).level, nvidia(16.0).photo), (Accel::Cuda, Level::Fast, true));
    assert_eq!((nvidia(8.0).level, nvidia(8.0).photo, nvidia(8.0).seconds_per_second), (Level::Fast, false, 2.0));
    assert_eq!(nvidia(6.0).level, Level::Slower);
    assert_eq!((nvidia(4.0).accel, nvidia(4.0).reason), (Accel::None, Some("cardMemory")));
    // The processor alone is not offered, and a small computer is not either.
    assert_eq!(presenter_fit(&facts(32.0, None)).reason, Some("card"));
    assert_eq!(presenter_fit(&facts(8.0, Some(16.0))).reason, Some("memory"));
    // NVIDIA on the open driver has no CUDA.
    assert_eq!(presenter_fit(&Facts { nouveau: true, ..facts(32.0, Some(12.0)) }).reason, Some("driver"));
    // AMD on Linux: best effort, slower; not on Windows.
    let amd = |os: &str| {
        let mut f = facts(32.0, None);
        f.os = os.into();
        f.gpus = vec![Gpu { name: "Radeon".into(), vendor: "amd".into(), discrete: true, memory_gb: Some(16.0) }];
        presenter_fit(&f)
    };
    assert_eq!((amd("linux").accel, amd("linux").level, amd("linux").photo), (Accel::Rocm, Level::Slower, false));
    assert_eq!(amd("windows").accel, Accel::None);
    let mac = Facts { os: "macos".into(), arm: true, ..facts(16.0, None) };
    assert_eq!(presenter_fit(&mac).accel, Accel::Mps);
    // The device screen's row says how long ten minutes take.
    let v = verdicts(&profile(facts(32.0, Some(8.0)), fast(), "nvenc"));
    assert_eq!(v.iter().find(|v| v.feature == "presenter").unwrap().minutes_per_10, Some(20.0));
}

#[test]
fn a_chosen_model_shows_in_its_row() {
    let mut p = profile(facts(32.0, Some(16.0)), fast(), "nvenc");
    p.overrides.insert("captions".into(), "small".into());
    let v = verdicts(&p);
    let captions = v.iter().find(|v| v.feature == "captions").unwrap();
    assert_eq!((captions.level, captions.model.as_deref()), (Level::Lighter, Some("small")));
}

#[test]
fn tips_are_only_the_true_ones() {
    assert!(tips(&profile(facts(32.0, Some(16.0)), fast(), "nvenc")).is_empty());
    let f = Facts { on_battery: Some(true), nouveau: true, free_disk_gb: Some(4.0), ..facts(8.0, None) };
    assert_eq!(tips(&profile(f, fast(), "x264")), vec!["plugIn", "nvidiaDriver", "freeMemory", "lowDisk"]);
}

#[test]
fn a_new_graphics_card_makes_the_profile_stale() {
    let p = profile(facts(16.0, Some(8.0)), fast(), "nvenc");
    assert!(!p.stale(&facts(16.0, Some(8.0))));
    let mut other = facts(16.0, Some(8.0));
    other.gpus[0].name = "New card".into();
    assert!(p.stale(&other));
    assert!(Profile { version: 0, ..p.clone() }.stale(&facts(16.0, Some(8.0))));
    // Saved profiles read back the same.
    let back: Profile = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(back, p);
}

#[test]
fn the_speed_test_runs_and_builds_a_profile() {
    let dir = std::env::temp_dir().join("qassa-device-test");
    std::fs::create_dir_all(&dir).unwrap();
    let p = build(facts(16.0, None), &dir, 1).unwrap();
    assert!(p.speed.encode_fps > 0.0 && p.speed.decode_fps > 0.0, "{:?}", p.speed);
    assert!(!p.encoder.is_empty());
    assert!(p.tier.is_some());
    assert!(!dir.join("qassa-speed-test.mp4").exists());
}
