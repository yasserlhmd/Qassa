//! Two devices syncing over an in-memory pipe: files, media, edits,
//! conflicts, deletions and files held open.

use qassa_sync::session::{run, Progress};
use qassa_sync::{Collection, Policy, Store};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

struct Device {
    root: PathBuf,
    store: Arc<Mutex<Store>>,
    name: String,
}

impl Device {
    fn new(root: &Path, id: &str, name: &str) -> Device {
        let root = root.join(name);
        for d in ["brand", "projects", "sync", "clips"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let collections = vec![
            Collection::new("brand", root.join("brand"), Policy::LastWins),
            Collection::new("projects", root.join("projects"), Policy::KeepBoth).only(&["qassa"]).with_media().depth(0),
        ];
        let mut store = Store::open(root.join("sync"), id, collections).unwrap();
        store.set_circle("c1");
        Device { root, store: Arc::new(Mutex::new(store)), name: name.into() }
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.path(rel), text).unwrap();
        // Make sure the change is seen even within one clock tick.
        let f = std::fs::File::options().write(true).open(self.path(rel)).unwrap();
        f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(rand_secs())).unwrap();
    }
    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.path(rel)).unwrap()
    }
    fn scan(&self) -> Vec<String> {
        self.store.lock().unwrap().scan()
    }
}

fn rand_secs() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(1);
    N.fetch_add(1, Ordering::Relaxed)
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("qassa-sync-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

async fn sync(a: &Device, b: &Device) -> (qassa_sync::Applied, qassa_sync::Applied) {
    a.scan();
    b.scan();
    let (x, y) = tokio::io::duplex(16 * 1024);
    let (mut xr, mut xw) = tokio::io::split(x);
    let (mut yr, mut yw) = tokio::io::split(y);
    let (pa, pb) = (Progress::default(), Progress::default());
    let (ra, rb) = tokio::join!(run(&a.store, &a.name, &mut xr, &mut xw, None, &pa), run(&b.store, &b.name, &mut yr, &mut yw, None, &pb));
    (ra.unwrap().applied, rb.unwrap().applied)
}

fn names(a: &Device, b: &Device) {
    for d in [a, b] {
        let mut s = d.store.lock().unwrap();
        s.put_data("devices/a", serde_json::json!({"name": "Desk"}));
        s.put_data("devices/b", serde_json::json!({"name": "Laptop"}));
    }
}

#[tokio::test]
async fn brand_kit_and_projects_with_media_reach_the_other_device() {
    let t = temp("media");
    let (a, b) = (Device::new(&t, "a", "desk"), Device::new(&t, "b", "laptop"));
    let clip = a.path("clips/talk.mp4");
    let video: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&clip, &video).unwrap();
    a.write("brand/brand.json", r##"{"handle":"@yaser","accent":"#12b886"}"##);
    a.write("projects/Trip.qassa", &serde_json::json!({"assets": [{"path": clip.to_string_lossy()}]}).to_string());

    let (_, got) = sync(&a, &b).await;
    assert!(got.changed.contains(&"projects/Trip.qassa".to_string()));
    assert_eq!(b.read("brand/brand.json"), a.read("brand/brand.json"));
    let project: serde_json::Value = serde_json::from_str(&b.read("projects/Trip.qassa")).unwrap();
    let there = project["assets"][0]["path"].as_str().unwrap().to_owned();
    // Both test devices share one disk, so the original path is valid here too and is kept.
    assert_eq!(std::fs::read(&there).unwrap(), video, "media bytes arrive intact");

    // Nothing changed: a second sync moves nothing and makes no new versions.
    let (x, y) = sync(&a, &b).await;
    assert!(x.is_empty() && y.is_empty());
    assert!(b.scan().is_empty(), "the swapped file is not mistaken for a local edit");

    // An edit on the laptop comes back pointing at the original clip.
    let edited = serde_json::json!({"assets": [{"path": there}], "title": "Trip 2"}).to_string();
    b.write("projects/Trip.qassa", &edited);
    let (got, _) = sync(&a, &b).await;
    assert_eq!(got.changed, vec!["projects/Trip.qassa".to_string()]);
    let back: serde_json::Value = serde_json::from_str(&a.read("projects/Trip.qassa")).unwrap();
    assert_eq!(back["title"], "Trip 2");
    assert_eq!(back["assets"][0]["path"], clip.to_string_lossy().as_ref());
    std::fs::remove_dir_all(&t).unwrap();
}

#[tokio::test]
async fn both_devices_editing_a_project_keeps_both_versions() {
    let t = temp("conflict");
    let (a, b) = (Device::new(&t, "a", "desk"), Device::new(&t, "b", "laptop"));
    names(&a, &b);
    a.write("projects/Trip.qassa", r#"{"v":0}"#);
    sync(&a, &b).await;
    a.write("projects/Trip.qassa", r#"{"v":"desk"}"#);
    a.scan();
    b.write("projects/Trip.qassa", r#"{"v":"laptop"}"#);
    let (ga, gb) = sync(&a, &b).await;
    assert_eq!(ga.conflicts.len() + gb.conflicts.len(), 2, "each side files the losing version as a copy");
    // The laptop changed last, so its version keeps the name on both devices.
    for d in [&a, &b] {
        assert_eq!(d.read("projects/Trip.qassa"), r#"{"v":"laptop"}"#, "{}", d.name);
        assert_eq!(d.read("projects/Trip (Desk).qassa"), r#"{"v":"desk"}"#, "{}", d.name);
    }
    let (x, y) = sync(&a, &b).await;
    assert!(x.is_empty() && y.is_empty(), "the copies do not conflict again: {x:?} {y:?}");
    std::fs::remove_dir_all(&t).unwrap();
}

#[tokio::test]
async fn settings_take_the_latest_change_and_deleted_projects_go_to_trash() {
    let t = temp("lastwins");
    let (a, b) = (Device::new(&t, "a", "desk"), Device::new(&t, "b", "laptop"));
    a.write("brand/brand.json", r#"{"handle":"one"}"#);
    a.write("projects/Old.qassa", r#"{"v":1}"#);
    sync(&a, &b).await;
    a.write("brand/brand.json", r#"{"handle":"desk"}"#);
    a.scan();
    b.write("brand/brand.json", r#"{"handle":"laptop"}"#);
    let (ga, gb) = sync(&a, &b).await;
    assert!(ga.conflicts.is_empty() && gb.conflicts.is_empty());
    assert_eq!(a.read("brand/brand.json"), b.read("brand/brand.json"));
    assert_eq!(a.read("brand/brand.json"), r#"{"handle":"laptop"}"#);

    std::fs::remove_file(a.path("projects/Old.qassa")).unwrap();
    sync(&a, &b).await;
    assert!(!b.path("projects/Old.qassa").exists());
    let trash: Vec<_> = std::fs::read_dir(b.path("sync/trash")).unwrap().flatten().collect();
    assert_eq!(trash.len(), 1, "a project deleted elsewhere can still be got back");
    std::fs::remove_dir_all(&t).unwrap();
}

#[tokio::test]
async fn an_edit_beats_a_deletion() {
    let t = temp("editdelete");
    let (a, b) = (Device::new(&t, "a", "desk"), Device::new(&t, "b", "laptop"));
    a.write("projects/Trip.qassa", r#"{"v":0}"#);
    sync(&a, &b).await;
    a.write("projects/Trip.qassa", r#"{"v":"kept"}"#);
    a.scan();
    std::fs::remove_file(b.path("projects/Trip.qassa")).unwrap();
    sync(&a, &b).await;
    assert_eq!(a.read("projects/Trip.qassa"), r#"{"v":"kept"}"#);
    assert_eq!(b.read("projects/Trip.qassa"), r#"{"v":"kept"}"#);
    std::fs::remove_dir_all(&t).unwrap();
}

#[tokio::test]
async fn changes_to_an_open_project_wait_until_it_closes() {
    let t = temp("open");
    let (a, b) = (Device::new(&t, "a", "desk"), Device::new(&t, "b", "laptop"));
    names(&a, &b);
    a.write("projects/Trip.qassa", r#"{"v":0}"#);
    sync(&a, &b).await;
    let open = b.path("projects/Trip.qassa");
    b.store.lock().unwrap().lock(&open).unwrap();
    a.write("projects/Trip.qassa", r#"{"v":"desk"}"#);
    let (_, gb) = sync(&a, &b).await;
    assert_eq!(gb.waiting, vec!["projects/Trip.qassa".to_string()]);
    assert_eq!(b.read("projects/Trip.qassa"), r#"{"v":0}"#, "the open file is left alone");
    // The laptop saved its own edit meanwhile: both are kept on close.
    b.write("projects/Trip.qassa", r#"{"v":"laptop"}"#);
    let applied = b.store.lock().unwrap().unlock(&open);
    assert_eq!(applied.conflicts.len(), 1, "{applied:?}");
    sync(&a, &b).await;
    let mut a_files: Vec<String> = std::fs::read_dir(a.path("projects")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    let mut b_files: Vec<String> = std::fs::read_dir(b.path("projects")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    a_files.sort();
    b_files.sort();
    assert_eq!(a_files, b_files);
    assert_eq!(a_files.len(), 2);
    std::fs::remove_dir_all(&t).unwrap();
}

#[tokio::test]
async fn devices_in_different_circles_refuse_to_sync() {
    let t = temp("circle");
    let (a, b) = (Device::new(&t, "a", "desk"), Device::new(&t, "b", "laptop"));
    b.store.lock().unwrap().set_circle("someone-else");
    let (x, y) = tokio::io::duplex(16 * 1024);
    let (mut xr, mut xw) = tokio::io::split(x);
    let (mut yr, mut yw) = tokio::io::split(y);
    let (pa, pb) = (Progress::default(), Progress::default());
    let (ra, rb) = tokio::join!(run(&a.store, "a", &mut xr, &mut xw, None, &pa), run(&b.store, "b", &mut yr, &mut yw, None, &pb));
    assert!(ra.is_err() && rb.is_err());
    std::fs::remove_dir_all(&t).unwrap();
}

#[tokio::test]
async fn media_missing_here_is_downloaded_and_the_project_points_at_it() {
    let t = temp("download");
    let (a, b) = (Device::new(&t, "a", "desk"), Device::new(&t, "b", "laptop"));
    let clip = a.path("clips/talk.mp4");
    let video: Vec<u8> = (0..500_000u32).map(|i| (i % 13) as u8).collect();
    std::fs::write(&clip, &video).unwrap();
    a.write("projects/Trip.qassa", &serde_json::json!({"assets": [{"path": clip.to_string_lossy()}]}).to_string());
    a.scan();
    // The desk keeps the clip only in its sync media folder, so the
    // laptop cannot find it at the old path and must download it.
    let hash = qassa_sync::store::hash_file(&clip).unwrap();
    let kept = a.path(&format!("sync/blobs/{hash}"));
    std::fs::rename(&clip, &kept).unwrap();
    let (_, got) = sync(&a, &b).await;
    assert_eq!(got.changed, vec!["projects/Trip.qassa".to_string()]);
    let project: serde_json::Value = serde_json::from_str(&b.read("projects/Trip.qassa")).unwrap();
    let there = project["assets"][0]["path"].as_str().unwrap().to_owned();
    assert_eq!(there, b.path(&format!("sync/media/{hash}.mp4")).to_string_lossy());
    assert_eq!(std::fs::read(&there).unwrap(), video);
    std::fs::remove_dir_all(&t).unwrap();
}

#[tokio::test]
async fn a_missing_projects_folder_is_not_taken_as_deleting_everything() {
    let t = temp("missing");
    let (a, b) = (Device::new(&t, "a", "Desk"), Device::new(&t, "b", "Laptop"));
    a.write("projects/One.qassa", r#"{"v":1}"#);
    a.write("projects/Two.qassa", r#"{"v":2}"#);
    sync(&a, &b).await;
    assert!(b.path("projects/One.qassa").exists());
    // The drive with the projects is unplugged on the desk.
    std::fs::rename(a.path("projects"), a.path("unplugged")).unwrap();
    sync(&a, &b).await;
    assert!(b.path("projects/One.qassa").exists() && b.path("projects/Two.qassa").exists(), "nothing deleted on the laptop");
    // Emptied in one go (a fresh drive mounted there): still not deletions.
    std::fs::create_dir_all(a.path("projects")).unwrap();
    sync(&a, &b).await;
    assert!(b.path("projects/One.qassa").exists(), "an empty folder is not 'delete all'");
    // Deleting one of several is a normal deletion.
    std::fs::remove_dir(a.path("projects")).unwrap();
    std::fs::rename(a.path("unplugged"), a.path("projects")).unwrap();
    std::fs::remove_file(a.path("projects/Two.qassa")).unwrap();
    sync(&a, &b).await;
    assert!(b.path("projects/One.qassa").exists() && !b.path("projects/Two.qassa").exists());
}

#[tokio::test]
async fn deleting_the_last_voice_reaches_the_other_device() {
    let t = temp("voices");
    let device = |id: &str, name: &str| {
        let root = t.join(name);
        for d in ["voices/v1", "sync"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let collections = vec![Collection::new("voices", root.join("voices"), Policy::LastWins).depth(1).trust_empty()];
        let mut store = Store::open(root.join("sync"), id, collections).unwrap();
        store.set_circle("c1");
        Device { root, store: Arc::new(Mutex::new(store)), name: name.into() }
    };
    let (a, b) = (device("a", "Desk"), device("b", "Laptop"));
    a.write("voices/v1/profile.json", r#"{"id":"v1"}"#);
    a.write("voices/v1/consent.wav", "RIFF");
    sync(&a, &b).await;
    assert!(b.path("voices/v1/consent.wav").exists());
    // The person deletes their only voice on the desk: it goes everywhere.
    std::fs::remove_dir_all(a.path("voices/v1")).unwrap();
    sync(&a, &b).await;
    assert!(!b.path("voices/v1/consent.wav").exists() && !b.path("voices/v1/profile.json").exists(), "the copy on the laptop is deleted too");
    // A missing folder is still never taken as deleting everything.
    b.write("voices/v1/profile.json", r#"{"id":"v1","again":true}"#);
    b.write("voices/v1/consent.wav", "RIFF2");
    sync(&a, &b).await;
    assert!(a.path("voices/v1/consent.wav").exists());
    std::fs::rename(a.path("voices"), a.path("moved")).unwrap();
    sync(&a, &b).await;
    assert!(b.path("voices/v1/consent.wav").exists());
    std::fs::remove_dir_all(&t).unwrap();
}

#[test]
fn hashes_from_another_device_must_be_real_hashes() {
    use qassa_sync::{Item, Value};
    let t = temp("hash");
    let a = Device::new(&t, "a", "Desk");
    let bad = |hash: &str| Item {
        key: "projects/Evil.qassa".into(),
        stamp: qassa_sync::stamp::Stamp { ms: u64::MAX / 2, n: 0, dev: 9 },
        history: vec![],
        by: "b".into(),
        value: Value::File { hash: hash.into(), size: 1, media: vec![] },
    };
    let mut s = a.store.lock().unwrap();
    assert!(s.wants(&[bad("../../../../etc/x")]).is_empty());
    assert!(s.wants(&[bad("ABC")]).is_empty());
    assert_eq!(s.wants(&[bad(&"a".repeat(64))]).len(), 1);
}

#[tokio::test]
async fn a_newly_joined_device_takes_the_groups_brand_kit_and_settings() {
    let t = temp("join");
    let (a, b) = (Device::new(&t, "a", "Desk"), Device::new(&t, "b", "Laptop"));
    names(&a, &b);
    a.write("brand/brand.json", "desk kit");
    a.scan();
    a.store.lock().unwrap().put_data("prefs/qassa.lang", serde_json::json!("ar"));
    // The laptop was set up later, with its own defaults.
    b.write("brand/brand.json", "laptop default");
    b.write("brand/only-laptop.png", "logo");
    b.write("projects/Trip.qassa", r#"{"laptop":1}"#);
    a.write("projects/Trip.qassa", r#"{"desk":1}"#);
    b.store.lock().unwrap().put_data("prefs/qassa.lang", serde_json::json!("en"));
    b.store.lock().unwrap().yield_to_group();
    sync(&a, &b).await;
    for d in [&a, &b] {
        assert_eq!(d.read("brand/brand.json"), "desk kit");
        assert_eq!(d.read("brand/only-laptop.png"), "logo", "what only the laptop had still travels");
        assert_eq!(d.read("projects/Trip.qassa"), r#"{"desk":1}"#, "the group's video keeps its name");
        assert_eq!(d.read("projects/Trip (Laptop).qassa"), r#"{"laptop":1}"#);
        assert_eq!(d.store.lock().unwrap().data("prefs/qassa.lang"), Some(&serde_json::json!("ar")));
    }
}
