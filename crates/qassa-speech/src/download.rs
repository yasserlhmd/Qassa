//! Downloads a model once, resuming if interrupted, and only keeps it if
//! its size and checksum match what was published.

use crate::SpeechModel;
use sha1::{Digest, Sha1};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("could not download the speech model: {0}")]
    Network(String),
    #[error("could not save the speech model: {0}")]
    Disk(#[from] std::io::Error),
    #[error("the downloaded speech model was damaged; please try again")]
    Damaged,
    #[error("cancelled")]
    Cancelled,
}

/// Downloads `model` from `url` (normally `model.url`) into `dir`.
/// `progress(done, total)` returns false to stop; a stopped download resumes
/// next time. Returns the model's path.
pub fn download_model(model: &SpeechModel, url: &str, dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<PathBuf, DownloadError> {
    fs::create_dir_all(dir)?;
    let target = model.path_in(dir);
    if model.is_ready_in(dir) {
        return Ok(target);
    }
    let part = dir.join(format!("{}.part", model.file));
    let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if have > model.bytes {
        fs::remove_file(&part)?;
        have = 0;
    }
    if have < model.bytes {
        let mut req = agent().get(url);
        if have > 0 {
            req = req.header("Range", &format!("bytes={have}-"));
        }
        let mut resp = req.call().map_err(|e| DownloadError::Network(e.to_string()))?;
        // A server that ignores the range sends everything again.
        if have > 0 && resp.status().as_u16() != 206 {
            have = 0;
        }
        let mut file = if have > 0 { OpenOptions::new().append(true).open(&part)? } else { File::create(&part)? };
        let mut body = resp.body_mut().with_config().limit(model.bytes + 1).reader();
        let mut buf = vec![0u8; 1 << 16];
        let mut done = have;
        loop {
            let n = body.read(&mut buf).map_err(|e| DownloadError::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            done += n as u64;
            if !progress(done, model.bytes) {
                file.flush()?;
                return Err(DownloadError::Cancelled);
            }
        }
        file.sync_all()?;
    }
    if fs::metadata(&part)?.len() != model.bytes || sha1_of(&part)? != model.sha1 {
        fs::remove_file(&part)?;
        return Err(DownloadError::Damaged);
    }
    fs::rename(&part, &target)?;
    Ok(target)
}

fn sha1_of(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha1::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Certificates for model downloads: the computer's own as well, so
/// downloads work behind company networks and antivirus that check HTTPS.
/// Shared with the other model downloads (the voice and presenter models).
pub fn tls_config() -> ureq::tls::TlsConfig {
    use ureq::tls::{RootCerts, TlsConfig};
    // Android's own certificate check needs its Java side set up first:
    // there the built-in list is used.
    let roots = if cfg!(target_os = "android") { RootCerts::WebPki } else { RootCerts::PlatformVerifier };
    TlsConfig::builder().root_certs(roots).build()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().tls_config(tls_config()).build().new_agent()
}
