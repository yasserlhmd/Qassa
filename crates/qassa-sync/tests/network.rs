//! Real iroh endpoints on this machine's loopback: pairing with a code,
//! then a file syncing across, and an unpaired device turned away.

use qassa_sync::node::{Config, Event, Network, Node};
use qassa_sync::{Collection, Policy};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("qassa-net-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("brand")).unwrap();
    d
}

async fn node(root: &Path, name: &str, tx: Option<tokio::sync::mpsc::UnboundedSender<Event>>) -> Node {
    let cfg = Config {
        dir: root.join("sync"),
        name: name.into(),
        platform: "linux".into(),
        collections: vec![Collection::new("brand", root.join("brand"), Policy::LastWins)],
        network: Network::Test,
        interval: Duration::from_secs(3600),
    };
    Node::start(cfg, move |e| {
        if let Some(tx) = &tx {
            let _ = tx.send(e);
        }
    })
    .await
    .unwrap()
}

async fn wait_for(path: &Path, text: &str) -> bool {
    for _ in 0..100 {
        if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn pair_with_a_code_then_sync() {
    let (ra, rb, rc) = (temp("a"), temp("b"), temp("c"));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let a = node(&ra, "Desk", Some(tx)).await;
    let b = node(&rb, "Laptop", None).await;
    a.add_hint(b.addr());
    b.add_hint(a.addr());

    let invite = a.invite().await.unwrap();
    assert_eq!(invite.code.len(), 11);
    assert!(invite.qr.contains("<svg"));
    // The desk's person says yes when the laptop asks to join.
    let answer = {
        let a = a.clone();
        tokio::spawn(async move {
            while let Some(e) = rx.recv().await {
                if let Event::JoinRequest { device } = e {
                    assert_eq!(device.name, "Laptop");
                    a.answer(true);
                    return;
                }
            }
        })
    };
    let wrong = b.join_at("000 000 000", a.invite_addr()).await;
    assert!(wrong.is_err(), "a wrong code does not pair");
    let host = b.join_at(&invite.code, a.invite_addr()).await.unwrap();
    assert_eq!(host, "Desk");
    answer.await.unwrap();
    let names: Vec<String> = b.status().devices.iter().map(|d| d.name.clone()).collect();
    assert_eq!(names, vec!["Laptop".to_string(), "Desk".to_string()], "this device first, then the others");
    assert!(a.status().invite.is_none(), "a code works once");

    std::fs::write(ra.join("brand/brand.json"), r#"{"handle":"@yaser"}"#).unwrap();
    b.sync_with(&a.id()).await.unwrap();
    assert!(wait_for(&rb.join("brand/brand.json"), r#"{"handle":"@yaser"}"#).await);

    // And the other way, started by the desk.
    std::fs::write(rb.join("brand/kit-note.txt"), "hello").unwrap();
    a.sync_with(&b.id()).await.unwrap();
    assert!(wait_for(&ra.join("brand/kit-note.txt"), "hello").await);

    // A device that never paired is turned away.
    let c = node(&rc, "Stranger", None).await;
    c.add_hint(a.addr());
    assert!(c.sync_with(&a.id()).await.is_err());
    assert!(!rc.join("brand/brand.json").exists());

    // Removing the laptop stops it syncing.
    a.remove(&b.id());
    assert_eq!(a.status().devices.len(), 1);
    assert!(b.sync_with(&a.id()).await.is_err(), "a removed device is turned away");
    // A rename on the removed laptop does not bring it back.
    b.rename("Laptop 2");
    std::fs::write(rb.join("brand/after.txt"), "x").unwrap();
    assert!(b.sync_with(&a.id()).await.is_err());
    assert!(!ra.join("brand/after.txt").exists());

    // Adding it again with a new code works.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
    let invite = a.invite().await.unwrap();
    let a2 = a.clone();
    let yes = tokio::spawn(async move {
        for _ in 0..200 {
            if a2.answer_pending() {
                a2.answer(true);
                let _ = tx.send(());
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    b.join_at(&invite.code, a.invite_addr()).await.unwrap();
    yes.await.unwrap();
    assert!(rx.recv().await.is_some());
    assert_eq!(a.status().devices.len(), 2, "back in the list");
    assert_eq!(b.status().devices.len(), 2);
    b.sync_with(&a.id()).await.unwrap();
    assert!(wait_for(&ra.join("brand/after.txt"), "x").await, "and syncing again");
    for n in [a, b, c] {
        n.shutdown().await;
    }
    for r in [ra, rb, rc] {
        let _ = std::fs::remove_dir_all(r);
    }
}

/// The desk says yes to whoever asks next.
fn allow_next(a: &Node) -> tokio::task::JoinHandle<()> {
    let a = a.clone();
    tokio::spawn(async move {
        for _ in 0..400 {
            if a.answer_pending() {
                a.answer(true);
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scanned_code_joins_only_after_the_person_says_join() {
    let (ra, rb) = (temp("ask-a"), temp("ask-b"));
    let a = node(&ra, "Someone's desk", None).await;
    let b = node(&rb, "My phone", None).await;
    a.add_hint(b.addr());
    b.add_hint(a.addr());
    std::fs::write(rb.join("brand/brand.json"), r#"{"handle":"@me"}"#).unwrap();

    // "No": the phone learns the other device's name, and nothing changes.
    let invite = a.invite().await.unwrap();
    let yes = allow_next(&a);
    let host = b.ask_join_at(&invite.code, a.invite_addr()).await.unwrap();
    yes.await.unwrap();
    assert_eq!(host.name, "Someone's desk");
    assert!(b.join_pending(), "waiting for the person's answer");
    assert!(!b.status().enabled, "not in any group before the answer");
    assert!(!b.status().devices.iter().any(|d| d.name == "Someone's desk"), "the other device is not listed");
    assert!(b.sync_with(&a.id()).await.is_err(), "nothing syncs before the answer");
    assert_eq!(b.finish_join(false).unwrap(), "Someone's desk");
    assert!(!b.join_pending());
    assert!(!b.status().enabled);
    assert!(b.finish_join(true).is_err(), "a no is final: the code has to be scanned again");
    assert!(!ra.join("brand/brand.json").exists(), "nothing was copied to the other device");

    // "Join": now the phone is in the group and syncs.
    let invite = a.invite().await.unwrap();
    let yes = allow_next(&a);
    b.ask_join_at(&invite.code, a.invite_addr()).await.unwrap();
    yes.await.unwrap();
    assert_eq!(b.finish_join(true).unwrap(), "Someone's desk");
    assert!(b.status().enabled);
    assert_eq!(b.status().devices.len(), 2);
    b.sync_with(&a.id()).await.unwrap();
    assert!(wait_for(&ra.join("brand/brand.json"), r#"{"handle":"@me"}"#).await);
    for n in [a, b] {
        n.shutdown().await;
    }
    for r in [ra, rb] {
        let _ = std::fs::remove_dir_all(r);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_node_no_longer_scans_or_writes() {
    let r = temp("stop");
    let cfg = |interval| Config {
        dir: r.join("sync"),
        name: "Desk".into(),
        platform: "linux".into(),
        collections: vec![Collection::new("brand", r.join("brand"), Policy::LastWins)],
        network: Network::Test,
        interval,
    };
    // Already in a group, so the loop really scans.
    {
        let mut s = qassa_sync::Store::open(r.join("sync"), "x", vec![]).unwrap();
        s.set_circle("c");
        s.save().unwrap();
    }
    let old = Node::start(cfg(Duration::from_millis(50)), |_| {}).await.unwrap();
    assert!(old.status().enabled);
    let _ = old.invite().await;
    old.shutdown().await;
    let index = r.join("sync/index.json");
    let before = std::fs::read(&index).ok();
    std::fs::write(r.join("brand/new.txt"), "x").unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(std::fs::read(&index).ok(), before, "the old node left the index alone");
    // A new node on the same folder takes over.
    let new = Node::start(cfg(Duration::from_secs(3600)), |_| {}).await.unwrap();
    assert!(new.store().lock().unwrap().scan().contains(&"brand/new.txt".to_string()));
    new.shutdown().await;
    let _ = std::fs::remove_dir_all(r);
}
