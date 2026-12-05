//! The files the voice tools need, downloaded once on first use (after the
//! person agreed to the size shown), resuming an interrupted download.
//!
//! Only rounded sizes are published for these files, so a download is kept
//! when it is as long as the server said (its Content-Length) rather than
//! against a size written here; `approx_bytes` is for showing.

use crate::{CloneError, CloneResult};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelFile {
    /// Name in the models folder (inside "voice-maker").
    pub file: &'static str,
    pub url: &'static str,
    /// About how big it is, to show before downloading.
    pub approx_bytes: u64,
}

impl ModelFile {
    pub fn path_in(&self, dir: &Path) -> PathBuf {
        dir.join(self.file)
    }
    pub fn is_ready_in(&self, dir: &Path) -> bool {
        fs::metadata(self.path_in(dir)).is_ok_and(|m| m.len() > 0)
    }
    /// `QASSA_MODEL_MIRROR` (a base address) replaces Hugging Face's, for a
    /// copy of the files kept elsewhere (the NeuCodec files ask for a
    /// sign-in on Hugging Face).
    pub fn source(&self) -> String {
        match std::env::var("QASSA_MODEL_MIRROR") {
            Ok(m) if !m.trim().is_empty() => mirrored(self.url, m.trim()),
            _ => self.url.to_owned(),
        }
    }
}

/// `url` on Hugging Face moved to `mirror` (same path after the host).
pub fn mirrored(url: &str, mirror: &str) -> String {
    match url.strip_prefix("https://huggingface.co/") {
        Some(rest) => format!("{}/{}", mirror.trim_end_matches('/'), rest),
        None => url.to_owned(),
    }
}

/// Bytes still to download of `files` (rounded sizes).
pub fn missing_bytes(files: &[ModelFile], dir: &Path) -> u64 {
    files.iter().filter(|f| !f.is_ready_in(dir)).map(|f| f.approx_bytes).sum()
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    // Android's own certificate check needs its Java side set up first:
    // there the built-in list is used.
    let roots = if cfg!(target_os = "android") { RootCerts::WebPki } else { RootCerts::PlatformVerifier };
    ureq::Agent::config_builder().tls_config(TlsConfig::builder().root_certs(roots).build()).build().new_agent()
}

/// Downloads whatever of `files` is missing into `dir`. `progress(done,
/// total)` (rounded bytes over all files) returns false to stop; a stopped
/// download goes on from where it was next time.
pub fn prepare(files: &[ModelFile], dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> CloneResult<()> {
    fs::create_dir_all(dir)?;
    let total = missing_bytes(files, dir).max(1);
    let mut base = 0u64;
    for f in files.iter().filter(|f| !f.is_ready_in(dir)) {
        fetch(&f.source(), &f.path_in(dir), &mut |d| progress((base + d).min(total), total))?;
        base += f.approx_bytes;
    }
    Ok(())
}

/// One file, resumed from its ".download" part when there is one.
fn fetch(url: &str, target: &Path, progress: &mut dyn FnMut(u64) -> bool) -> CloneResult<()> {
    let part = target.with_extension("download");
    let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let mut req = agent().get(url);
    if have > 0 {
        req = req.header("Range", &format!("bytes={have}-"));
    }
    let mut resp = req.call().map_err(|e| CloneError::Network(e.to_string()))?;
    if have > 0 && resp.status().as_u16() != 206 {
        have = 0;
    }
    let length: Option<u64> = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    let want = length.map(|l| l + have);
    let mut file = if have > 0 { OpenOptions::new().append(true).open(&part)? } else { File::create(&part)? };
    let mut body = resp.body_mut().with_config().limit(u64::MAX).reader();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = have;
    loop {
        let n = body.read(&mut buf).map_err(|e| CloneError::Network(e.to_string()))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        done += n as u64;
        if !progress(done) {
            return Err(CloneError::Cancelled);
        }
    }
    file.sync_all()?;
    drop(file);
    if done == 0 || want.is_some_and(|w| w != done) {
        let _ = fs::remove_file(&part);
        return Err(CloneError::Damaged);
    }
    fs::rename(&part, target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_files_are_counted_and_mirrors_keep_the_path() {
        let dir = std::env::temp_dir().join(format!("qassa-clone-models-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = ModelFile { file: "a.onnx", url: "https://huggingface.co/x/y/resolve/main/a.onnx", approx_bytes: 100 };
        let b = ModelFile { file: "b.gguf", url: "https://example.org/b.gguf", approx_bytes: 50 };
        assert_eq!(missing_bytes(&[a, b], &dir), 150);
        fs::write(a.path_in(&dir), b"x").unwrap();
        assert_eq!(missing_bytes(&[a, b], &dir), 50);
        assert_eq!(mirrored(a.url, "https://files.example.com/m/"), "https://files.example.com/m/x/y/resolve/main/a.onnx");
        assert_eq!(mirrored(b.url, "https://m"), b.url, "only Hugging Face addresses move");
        // Nothing missing: nothing is fetched (no network needed).
        prepare(&[a], &dir, &mut |_, _| panic!("no download")).unwrap();
        let _ = fs::remove_dir_all(dir);
    }
}
