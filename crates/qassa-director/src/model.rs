//! The language model file: downloaded once, resuming if interrupted, and
//! kept only if its size and SHA-256 match what was published.

use crate::llm::ThinkError;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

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

/// A model that sees pictures: its language part and its vision projector.
#[derive(Clone, Debug, PartialEq)]
pub struct VisionModel {
    pub model: LanguageModel,
    pub projector: LanguageModel,
}

/// Qwen3-VL-4B, 4-bit, with its 8-bit projector (about 3 GB together):
/// reads product photos, the words on a pack and the setting. Apache-2.0.
/// Hugging Face shows only rounded sizes, so the files are checked by
/// SHA-256.
pub const QWEN3_VL_4B: VisionModel = VisionModel {
    model: LanguageModel {
        file: "Qwen3VL-4B-Instruct-Q4_K_M.gguf",
        url: "https://huggingface.co/Qwen/Qwen3-VL-4B-Instruct-GGUF/resolve/main/Qwen3VL-4B-Instruct-Q4_K_M.gguf",
        bytes: 0,
        sha256: "66358cb18bb6b3b1b6675aa412c7a88ef01d228f481184d13668e5201c730a0a",
    },
    projector: LanguageModel {
        file: "mmproj-Qwen3VL-4B-Instruct-Q8_0.gguf",
        url: "https://huggingface.co/Qwen/Qwen3-VL-4B-Instruct-GGUF/resolve/main/mmproj-Qwen3VL-4B-Instruct-Q8_0.gguf",
        bytes: 0,
        sha256: "30ba2c7dd3127a4561b6cba9d13d0f711c91bdb38742e2f56d73c8cb596bd06d",
    },
};

/// Qwen3-VL-2B, 4-bit, with its 8-bit projector (about 1.6 GB): the
/// lighter choice for computers with 8 GB of memory. Apache-2.0.
pub const QWEN3_VL_2B: VisionModel = VisionModel {
    model: LanguageModel {
        file: "Qwen3VL-2B-Instruct-Q4_K_M.gguf",
        url: "https://huggingface.co/Qwen/Qwen3-VL-2B-Instruct-GGUF/resolve/main/Qwen3VL-2B-Instruct-Q4_K_M.gguf",
        bytes: 0,
        sha256: "089d75c52f4b7ffc56ba998ffc50aae89fcafc755f9e7208aacca281dca6c2ae",
    },
    projector: LanguageModel {
        file: "mmproj-Qwen3VL-2B-Instruct-Q8_0.gguf",
        url: "https://huggingface.co/Qwen/Qwen3-VL-2B-Instruct-GGUF/resolve/main/mmproj-Qwen3VL-2B-Instruct-Q8_0.gguf",
        bytes: 0,
        sha256: "f9a68fabba69c3b81e153367b2c7521030b0fa8bb0de400c9599c8e6725f9c82",
    },
};

impl LanguageModel {
    pub fn path_in(&self, dir: &Path) -> PathBuf {
        dir.join(self.file)
    }

    /// Whether a complete copy is in `dir` (checked when it was downloaded).
    /// A model published without its exact size (`bytes` 0) is checked by
    /// its SHA-256 before it gets its name, so being there is enough.
    pub fn is_ready_in(&self, dir: &Path) -> bool {
        fs::metadata(self.path_in(dir)).is_ok_and(|m| m.len() == self.bytes || (self.bytes == 0 && m.len() > 0))
    }
}

/// The `.part` files being written right now, so that two jobs (photos and
/// Shorts, or two taps) never append to the same file at once.
static DOWNLOADING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Holds a `.part` file for one download; lets it go when dropped.
struct PartLock(PathBuf);

impl PartLock {
    fn take(part: &Path) -> Option<PartLock> {
        let mut busy = DOWNLOADING.lock().unwrap_or_else(PoisonError::into_inner);
        if busy.iter().any(|p| p == part) {
            return None;
        }
        busy.push(part.to_owned());
        Some(PartLock(part.to_owned()))
    }
}

impl Drop for PartLock {
    fn drop(&mut self) {
        DOWNLOADING.lock().unwrap_or_else(PoisonError::into_inner).retain(|p| p != &self.0);
    }
}

/// Downloads `model` from `url` into `dir`. `progress(done, total)` returns
/// false to stop; a stopped download resumes next time. While one download
/// of a file runs, another of the same file gets [`ThinkError::Busy`].
pub fn download_model(model: &LanguageModel, url: &str, dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<PathBuf, ThinkError> {
    fs::create_dir_all(dir)?;
    let target = model.path_in(dir);
    if model.is_ready_in(dir) {
        return Ok(target);
    }
    let part = dir.join(format!("{}.part", model.file));
    let _lock = PartLock::take(&part).ok_or(ThinkError::Busy)?;
    if model.is_ready_in(dir) {
        return Ok(target);
    }
    let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if model.bytes > 0 && have > model.bytes {
        fs::remove_file(&part)?;
        have = 0;
    }
    if model.bytes == 0 || have < model.bytes {
        let mut req = agent().get(url);
        if have > 0 {
            req = req.header("Range", &format!("bytes={have}-"));
        }
        let mut resp = match req.call() {
            // Already whole (size not known beforehand): nothing more to send.
            Err(ureq::Error::StatusCode(416)) if model.bytes == 0 && have > 0 => None,
            Err(e) => return Err(ThinkError::Network(e.to_string())),
            Ok(r) => Some(r),
        };
        if let Some(resp) = resp.as_mut() {
            if have > 0 && resp.status().as_u16() != 206 {
                have = 0;
            }
            let left: u64 = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0);
            let total = if model.bytes > 0 { model.bytes } else { have + left };
            let mut file = if have > 0 { OpenOptions::new().append(true).open(&part)? } else { File::create(&part)? };
            let limit = if model.bytes > 0 { model.bytes + 1 } else { 64 << 30 };
            let mut body = resp.body_mut().with_config().limit(limit).reader();
            let mut buf = vec![0u8; 1 << 16];
            let mut done = have;
            loop {
                let n = body.read(&mut buf).map_err(|e| ThinkError::Network(e.to_string()))?;
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n])?;
                done += n as u64;
                if !progress(done, total.max(done)) {
                    file.flush()?;
                    return Err(ThinkError::Cancelled);
                }
            }
            file.sync_all()?;
        }
    }
    let size_ok = model.bytes == 0 || fs::metadata(&part)?.len() == model.bytes;
    let good = size_ok && if model.sha256.is_empty() { is_gguf(&part)? } else { sha256_of(&part)? == model.sha256 };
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
    // Android's own certificate check needs its Java side set up first:
    // there the built-in list is used.
    let roots = if cfg!(target_os = "android") { RootCerts::WebPki } else { RootCerts::PlatformVerifier };
    ureq::Agent::config_builder().tls_config(TlsConfig::builder().root_certs(roots).build()).build().new_agent()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_download_of_a_file_at_a_time() {
        let dir = std::env::temp_dir().join(format!("qassa-part-lock-{}", std::process::id()));
        let model = LanguageModel { file: "lock-test.gguf", url: "http://127.0.0.1:9/never", bytes: 10, sha256: "" };
        let part = dir.join("lock-test.gguf.part");
        let held = PartLock::take(&part).expect("free at first");
        assert!(PartLock::take(&part).is_none(), "a second download of the same file");
        // Refused before any request is made.
        let second = download_model(&model, model.url, &dir, &mut |_, _| true);
        assert!(matches!(second, Err(ThinkError::Busy)), "{second:?}");
        drop(held);
        assert!(PartLock::take(&part).is_some(), "free again once the first is done");
        let _ = fs::remove_dir_all(&dir);
    }
}
