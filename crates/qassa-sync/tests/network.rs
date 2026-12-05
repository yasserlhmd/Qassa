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
    for n in [a, b, c] {
        n.shutdown().await;
    }
    for r in [ra, rb, rc] {
        let _ = std::fs::remove_dir_all(r);
    }
}
