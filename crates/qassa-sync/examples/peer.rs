//! A headless Qassa device for end-to-end tests: syncs a folder, shows or
//! types a pairing code, and says yes to every device that asks to join.
//!
//!   peer <dir> <name> join <code> [--open <project file>] [--seconds N]
//!   peer <dir> <name> invite       (prints "CODE 123 456 789")
//!
//! Uses the loopback test network; set QASSA_SYNC_TEST_BOOK to the same
//! folder as the app so they find each other.

use qassa_sync::node::{Config, Event, Network, Node};
use qassa_sync::{Collection, Policy};
use std::path::PathBuf;
use std::time::Duration;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (dir, name, mode) = (PathBuf::from(&args[1]), args[2].clone(), args[3].clone());
    let flag = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let seconds: u64 = flag("--seconds").and_then(|s| s.parse().ok()).unwrap_or(120);
    for d in ["projects", "brand"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let cfg = Config {
        dir: dir.join("sync"),
        name,
        platform: "linux".into(),
        collections: vec![
            Collection::new("brand", dir.join("brand"), Policy::LastWins).depth(0),
            Collection::new("projects", dir.join("projects"), Policy::KeepBoth).only(&["qassa"]).with_media().depth(0),
        ],
        network: Network::Test,
        interval: Duration::from_secs(2),
    };
    let node = Node::start(cfg, move |e| {
        let _ = tx.send(e);
    })
    .await
    .expect("sync starts");
    let n = node.clone();
    tokio::spawn(async move {
        while let Some(e) = rx.recv().await {
            match e {
                Event::JoinRequest { .. } => n.answer(true),
                Event::Changed { applied, .. } => println!("CHANGED {}", applied.changed.join(",")),
                Event::Status | Event::JoinEnded => {}
            }
        }
    });
    match mode.as_str() {
        "invite" => {
            let i = node.invite().await.expect("a code");
            println!("CODE {}", i.code);
        }
        "join" => {
            let host = node.join(&args[4]).await.expect("joined");
            println!("JOINED {host}");
        }
        _ => panic!("mode is join or invite"),
    }
    if let Some(open) = flag("--open") {
        let path = dir.join("projects").join(open);
        node.opened(&path);
    }
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    node.shutdown().await;
}
