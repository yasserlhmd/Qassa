//! The language model file: downloaded once, resuming if interrupted, and
//! kept only if its size and SHA-256 match what was published.

use crate::llm::ThinkError;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct LanguageModel {
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// Qwen3-4B, 4-bit: writes well in Arabic and English, fits in 4 GB of
/// memory, and runs on an ordinary laptop. Apache-2.0 licence.
pub const QWEN3_4B: LanguageModel = LanguageModel {
    file: "Qwen3-4B-Q4_K_M.gguf",
    url: "https://huggingface.co/Qwen/Qwen3-4B-GGUF/resolve/main/Qwen3-4B-Q4_K_M.gguf",
    bytes: 2_497_280_256,
    sha256: "7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5",
};

/// Qwen3-1.7B, 4-bit (Unsloth's build): less than half the size and about
/// twice as fast, for computers with 8 GB of memory or less. Its hooks are
/// plainer. Apache-2.0 licence. No published SHA-256 could be read, so the
/// file is checked by its exact size and the GGUF header instead.
pub const QWEN3_1_7B: LanguageModel = LanguageModel {
    file: "Qwen3-1.7B-Q4_K_M.gguf",
    url: "https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/main/Qwen3-1.7B-Q4_K_M.gguf",
    bytes: 1_107_409_472,
    sha256: "",
};

/// Qwen3-0.6B, 4-bit (Unsloth's build): for computers with little memory.
/// Picks Shorts well enough; hooks are plainer. Apache-2.0.
pub const QWEN3_0_6B: LanguageModel = LanguageModel {
    file: "Qwen3-0.6B-Q4_K_M.gguf",
    url: "https://huggingface.co/unsloth/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q4_K_M.gguf",
    bytes: 396_705_472,
    sha256: "",
};

impl LanguageModel {
    pub fn path_in(&self, dir: &Path) -> PathBuf {
        dir.join(self.file)
    }

    /// Whether a complete copy is in `dir` (checked when it was downloaded).
    pub fn is_ready_in(&self, dir: &Path) -> bool {
        fs::metadata(self.path_in(dir)).is_ok_and(|m| m.len() == self.bytes)
    }
}

/// Downloads `model` from `url` into `dir`. `progress(done, total)` returns
/// false to stop; a stopped download resumes next time.
pub fn download_model(model: &LanguageModel, url: &str, dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<PathBuf, ThinkError> {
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
        let mut resp = req.call().map_err(|e| ThinkError::Network(e.to_string()))?;
        if have > 0 && resp.status().as_u16() != 206 {
            have = 0;
        }
        let mut file = if have > 0 { OpenOptions::new().append(true).open(&part)? } else { File::create(&part)? };
        let mut body = resp.body_mut().with_config().limit(model.bytes + 1).reader();
        let mut buf = vec![0u8; 1 << 16];
        let mut done = have;
        loop {
            let n = body.read(&mut buf).map_err(|e| ThinkError::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            done += n as u64;
            if !progress(done, model.bytes) {
                file.flush()?;
                return Err(ThinkError::Cancelled);
            }
        }
        file.sync_all()?;
    }
    let good = fs::metadata(&part)?.len() == model.bytes && if model.sha256.is_empty() { is_gguf(&part)? } else { sha256_of(&part)? == model.sha256 };
    if !good {
        fs::remove_file(&part)?;
        return Err(ThinkError::Damaged);
    }
    fs::rename(&part, &target)?;
    Ok(target)
}

/// Whether the file starts like a GGUF model.
fn is_gguf(path: &Path) -> std::io::Result<bool> {
    let mut head = [0u8; 4];
    File::open(path)?.read_exact(&mut head)?;
    Ok(&head == b"GGUF")
}

fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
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

/// An HTTP client that also trusts the computer's own certificates, so
/// downloads work behind company networks and antivirus that check HTTPS.
fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    ureq::Agent::config_builder().tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build()).build().new_agent()
}
