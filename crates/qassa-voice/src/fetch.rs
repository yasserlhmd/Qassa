//! Downloads one file, resuming where an interrupted download stopped, and
//! keeps it only when its size (and checksum, when one is published) match.

use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FetchError {
    #[error("{0}")]
    Network(String),
    #[error("could not save it: {0}")]
    Disk(#[from] std::io::Error),
    #[error("the download was damaged; please try again")]
    Damaged,
    #[error("cancelled")]
    Cancelled,
}

/// An HTTP client that trusts the computer's own certificates as well, so
/// downloads work behind company networks and antivirus that check HTTPS.
pub fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    // Android's own certificate check needs its Java side set up first:
    // there the built-in list is used.
    let roots = if cfg!(target_os = "android") { RootCerts::WebPki } else { RootCerts::PlatformVerifier };
    ureq::Agent::config_builder().tls_config(TlsConfig::builder().root_certs(roots).build()).build().new_agent()
}

/// Downloads `url` to `target` (`bytes` long). `progress(done, total)`
/// returns false to stop.
pub fn fetch(url: &str, target: &Path, bytes: u64, sha256: Option<&str>, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<(), FetchError> {
    if fs::metadata(target).is_ok_and(|m| m.len() == bytes) {
        return Ok(());
    }
    let part = target.with_extension("download");
    let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if have > bytes {
        fs::remove_file(&part)?;
        have = 0;
    }
    if have < bytes {
        let mut req = agent().get(url);
        if have > 0 {
            req = req.header("Range", &format!("bytes={have}-"));
        }
        let mut resp = req.call().map_err(|e| FetchError::Network(e.to_string()))?;
        if have > 0 && resp.status().as_u16() != 206 {
            have = 0;
        }
        let mut file = if have > 0 { OpenOptions::new().append(true).open(&part)? } else { File::create(&part)? };
        let mut body = resp.body_mut().with_config().limit(bytes + 1).reader();
        let mut buf = vec![0u8; 1 << 16];
        let mut done = have;
        loop {
            let n = body.read(&mut buf).map_err(|e| FetchError::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            done += n as u64;
            if !progress(done, bytes) {
                return Err(FetchError::Cancelled);
            }
        }
        file.flush()?;
    }
    if fs::metadata(&part)?.len() != bytes {
        let _ = fs::remove_file(&part);
        return Err(FetchError::Damaged);
    }
    if let Some(want) = sha256 {
        let mut hash = Sha256::new();
        let mut f = File::open(&part)?;
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != want {
            let _ = fs::remove_file(&part);
            return Err(FetchError::Damaged);
        }
    }
    fs::rename(&part, target)?;
    Ok(())
}
