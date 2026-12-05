//! One sync between two devices over any byte stream (a QUIC stream between
//! devices, or an in-memory pipe in tests).
//!
//! Both sides run the same three rounds, each reading and writing at once so
//! neither can stall the other:
//! 1. hello and the whole index (items are small; media are listed by hash);
//! 2. the blobs each side is missing;
//! 3. the blobs themselves, checked against their BLAKE3 hash as they arrive.
//!
//! Then each side applies the other's versions with the rules in `item.rs`.

use crate::item::Item;
use crate::store::{Applied, Store, Want};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const PROTOCOL: u32 = 1;
const MAX_MESSAGE: u32 = 64 << 20;
const CHUNK: usize = 256 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("connection problem: {0}")]
    Io(#[from] std::io::Error),
    #[error("the other device sent something unexpected: {0}")]
    Protocol(String),
    #[error("the other device runs a newer Qassa; update this one to keep syncing")]
    TooNew,
    #[error("that device is not one of yours")]
    NotMember,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum Msg {
    Hello { proto: u32, device: String, name: String, circle: Option<String> },
    Index { items: Vec<Item>, open: Vec<String> },
    Want { wants: Vec<Want> },
    Blob { hash: String, size: u64 },
    NoBlob { hash: String },
    Done,
}

pub async fn write_msg<W: AsyncWrite + Unpin>(w: &mut W, msg: &Msg) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(msg).map_err(std::io::Error::other)?;
    w.write_u32(bytes.len() as u32).await?;
    w.write_all(&bytes).await
}

pub async fn read_msg<R: AsyncRead + Unpin>(r: &mut R) -> Result<Msg, SyncError> {
    let len = r.read_u32().await?;
    if len > MAX_MESSAGE {
        return Err(SyncError::Protocol(format!("message of {len} bytes")));
    }
    let mut buf = vec![0; len as usize];
    r.read_exact(&mut buf).await?;
    serde_json::from_slice(&buf).map_err(|e| SyncError::Protocol(e.to_string()))
}

/// Bytes moved so far, for a progress bar.
#[derive(Debug, Default)]
pub struct Progress {
    pub to_get: AtomicU64,
    pub got: AtomicU64,
    pub sent: AtomicU64,
}

/// Who we talked to and what came of it.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub device: String,
    pub name: String,
    /// Keys the other device has open right now.
    pub open: Vec<String>,
    pub applied: Applied,
}

fn lock(store: &Mutex<Store>) -> std::sync::MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs one sync. `remote` is the device id the connection proved, if any;
/// `name` is this device's name.
pub async fn run<R, W>(
    store: &Arc<Mutex<Store>>,
    name: &str,
    recv: &mut R,
    send: &mut W,
    remote: Option<&str>,
    progress: &Progress,
) -> Result<Outcome, SyncError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let (hello, index) = {
        let s = lock(store);
        let hello = Msg::Hello { proto: PROTOCOL, device: s.me().to_owned(), name: name.to_owned(), circle: s.circle().map(str::to_owned) };
        (hello, Msg::Index { items: s.items(), open: s.locked_keys() })
    };

    // Round 1: hello and index.
    let (w, r) = tokio::join!(
        async {
            write_msg(send, &hello).await?;
            write_msg(send, &index).await?;
            send.flush().await
        },
        async {
            let Msg::Hello { proto, device, name, circle } = read_msg(recv).await? else { return Err(SyncError::Protocol("no hello".into())) };
            let Msg::Index { items, open } = read_msg(recv).await? else { return Err(SyncError::Protocol("no index".into())) };
            Ok((proto, device, name, circle, items, open))
        }
    );
    w?;
    let (proto, device, peer_name, circle, theirs, open) = r?;
    if proto > PROTOCOL {
        return Err(SyncError::TooNew);
    }
    if remote.is_some_and(|r| r != device) {
        return Err(SyncError::Protocol("the device is not who it says".into()));
    }
    {
        let s = lock(store);
        if let (Some(a), Some(b)) = (s.circle(), circle.as_deref()) {
            if a != b {
                return Err(SyncError::NotMember);
            }
        }
    }

    // Round 2: what each side is missing.
    let ours: Vec<Want> = lock(store).wants(&theirs);
    progress.to_get.fetch_add(ours.iter().map(|w| w.size).sum(), Ordering::Relaxed);
    let (w, r) = tokio::join!(
        async {
            write_msg(send, &Msg::Want { wants: ours.clone() }).await?;
            send.flush().await
        },
        async {
            match read_msg(recv).await? {
                Msg::Want { wants } => Ok(wants),
                _ => Err(SyncError::Protocol("no want list".into())),
            }
        }
    );
    w?;
    let their_wants = r?;

    // Round 3: blobs both ways.
    let (w, r) = tokio::join!(serve(store, send, &their_wants, progress), receive(store, recv, &ours, progress));
    w?;
    r?;
    // Close our side, then read theirs to the end: once both are done,
    // every byte has arrived and the connection can go.
    send.shutdown().await?;
    tokio::io::copy(recv, &mut tokio::io::sink()).await?;

    let applied = {
        let mut s = lock(store);
        // Edits made here while files were travelling count before theirs.
        s.scan();
        let applied = s.apply(theirs);
        s.save()?;
        applied
    };
    Ok(Outcome { device, name: peer_name, open, applied })
}

async fn serve<W: AsyncWrite + Unpin>(store: &Mutex<Store>, send: &mut W, wants: &[Want], progress: &Progress) -> Result<(), SyncError> {
    for w in wants {
        let path = lock(store).blob_path(&w.hash);
        let file = match path {
            Some(p) => tokio::fs::File::open(&p).await.ok(),
            None => None,
        };
        let Some(mut file) = file else {
            write_msg(send, &Msg::NoBlob { hash: w.hash.clone() }).await?;
            continue;
        };
        let size = file.metadata().await?.len();
        write_msg(send, &Msg::Blob { hash: w.hash.clone(), size }).await?;
        let mut buf = vec![0u8; CHUNK];
        let mut left = size;
        while left > 0 {
            let n = file.read(&mut buf[..(left.min(CHUNK as u64) as usize)]).await?;
            if n == 0 {
                return Err(SyncError::Protocol("a file shrank while sending".into()));
            }
            send.write_all(&buf[..n]).await?;
            left -= n as u64;
            progress.sent.fetch_add(n as u64, Ordering::Relaxed);
        }
    }
    write_msg(send, &Msg::Done).await?;
    send.flush().await?;
    Ok(())
}

async fn receive<R: AsyncRead + Unpin>(store: &Mutex<Store>, recv: &mut R, wants: &[Want], progress: &Progress) -> Result<(), SyncError> {
    loop {
        match read_msg(recv).await? {
            Msg::Done => return Ok(()),
            Msg::NoBlob { .. } => {}
            Msg::Blob { hash, size } => {
                let want = wants.iter().find(|w| w.hash == hash).cloned().ok_or_else(|| SyncError::Protocol("a file nobody asked for".into()))?;
                if size != want.size {
                    return Err(SyncError::Protocol("a file of the wrong size".into()));
                }
                let staged = lock(store).staging_path(&hash);
                let mut out = tokio::fs::File::create(&staged).await?;
                let mut hasher = blake3::Hasher::new();
                let mut buf = vec![0u8; CHUNK];
                let mut left = size;
                while left > 0 {
                    let n = recv.read(&mut buf[..(left.min(CHUNK as u64) as usize)]).await?;
                    if n == 0 {
                        return Err(SyncError::Io(std::io::ErrorKind::UnexpectedEof.into()));
                    }
                    hasher.update(&buf[..n]);
                    out.write_all(&buf[..n]).await?;
                    left -= n as u64;
                    progress.got.fetch_add(n as u64, Ordering::Relaxed);
                }
                out.flush().await?;
                drop(out);
                if hasher.finalize().to_hex().as_str() != hash {
                    let _ = tokio::fs::remove_file(&staged).await;
                    return Err(SyncError::Protocol("a file arrived damaged".into()));
                }
                lock(store).accept_blob(&want, &staged)?;
            }
            other => return Err(SyncError::Protocol(format!("unexpected {other:?}"))),
        }
    }
}
