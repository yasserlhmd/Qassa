//! The files the voice tools (and the Presenter pack) need, downloaded once
//! on first use (after the person agreed to the size shown), resuming an
//! interrupted download.
//!
//! Every file is pinned: its address names a fixed revision of the model's
//! repository (never a branch that can move), and it carries the digest of
//! its bytes ([`Digest`]). A download is checked before it is put in place;
//! one that does not match is thrown away. A file that passed leaves a small
//! note next to it ("<file>.verified"), so the check is not repeated on every
//! start; a file without that note (from an older version, or copied in by
//! hand) is checked again before it is used.

use crate::{CloneError, CloneResult};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// What a file's bytes must hash to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Digest {
    /// SHA-256 of the file, lower-case hex. Model repositories publish it
    /// for every large (Git LFS) file.
    Sha256(&'static str),
    /// Git's own SHA-1 of the file ("blob <size>\0" then the bytes), the
    /// only digest Hugging Face publishes for small files kept directly in
    /// Git (a model's config JSON). With the revision pinned, it names the
    /// exact bytes just the same.
    GitBlobSha1(&'static str),
    /// Not known to this build yet: such a file is never downloaded or used
    /// (see the TODO next to it).
    Unknown,
}

impl Digest {
    /// The note kept next to a checked file.
    fn note(&self) -> String {
        match self {
            Digest::Sha256(h) => format!("sha256:{h}"),
            Digest::GitBlobSha1(h) => format!("gitsha1:{h}"),
            Digest::Unknown => String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelFile {
    /// Name in the models folder (inside "voice-maker").
    pub file: &'static str,
    /// Its address, at a fixed revision.
    pub url: &'static str,
    /// About how big it is, to show before downloading.
    pub approx_bytes: u64,
    pub digest: Digest,
}

/// An address on Hugging Face pinned to one revision of its repository.
#[macro_export]
macro_rules! hf {
    ($repo:literal, $rev:literal, $path:literal) => {
        concat!("https://huggingface.co/", $repo, "/resolve/", $rev, "/", $path)
    };
}

impl ModelFile {
    pub fn path_in(&self, dir: &Path) -> PathBuf {
        dir.join(self.file)
    }
    fn note_in(&self, dir: &Path) -> PathBuf {
        let mut name = self.path_in(dir).into_os_string();
        name.push(".verified");
        PathBuf::from(name)
    }
    /// Here, and checked against its digest when it came.
    pub fn is_ready_in(&self, dir: &Path) -> bool {
        self.digest != Digest::Unknown
            && fs::metadata(self.path_in(dir)).is_ok_and(|m| m.len() > 0)
            && fs::read_to_string(self.note_in(dir)).is_ok_and(|n| n.trim() == self.digest.note())
    }
    /// Where to download it from. In debug builds (the tests),
    /// `QASSA_MODEL_MIRROR` (an https base address) replaces Hugging Face's;
    /// the app people install always uses the pinned address (the digest is
    /// checked either way).
    pub fn source(&self) -> String {
        let mirror = if cfg!(debug_assertions) { std::env::var("QASSA_MODEL_MIRROR").ok() } else { None };
        match mirror.as_deref().map(str::trim).filter(|m| m.starts_with("https://")) {
            Some(m) => mirrored(self.url, m),
            None => self.url.to_owned(),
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
    // Never follow a redirect from https to plain http.
    ureq::Agent::config_builder().tls_config(qassa_speech::tls_config()).https_only(true).build().new_agent()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether the file at `path` has `digest`.
pub fn matches(path: &Path, digest: Digest) -> CloneResult<bool> {
    use sha1::Digest as _;
    let mut f = File::open(path)?;
    let mut buf = vec![0u8; 1 << 16];
    let got = match digest {
        Digest::Unknown => return Ok(false),
        Digest::Sha256(_) => {
            let mut h = sha2::Sha256::new();
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
            }
            hex(&h.finalize())
        }
        Digest::GitBlobSha1(_) => {
            let mut h = sha1::Sha1::new();
            h.update(format!("blob {}\0", f.metadata()?.len()).as_bytes());
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
            }
            hex(&h.finalize())
        }
    };
    Ok(match digest {
        Digest::Sha256(want) | Digest::GitBlobSha1(want) => got == want,
        Digest::Unknown => false,
    })
}

/// Checks a file that is here but has no note (from an older version):
/// kept with a note when it matches, deleted when not.
fn check_unnoted(f: &ModelFile, dir: &Path) -> CloneResult<bool> {
    let path = f.path_in(dir);
    if !path.is_file() || f.digest == Digest::Unknown {
        return Ok(false);
    }
    if matches(&path, f.digest)? {
        fs::write(f.note_in(dir), f.digest.note())?;
        return Ok(true);
    }
    let _ = fs::remove_file(&path);
    Ok(false)
}

/// Downloads whatever of `files` is missing into `dir`. `progress(done,
/// total)` (rounded bytes over all files) returns false to stop; a stopped
/// download goes on from where it was next time. A file whose digest this
/// build does not know is refused before anything is downloaded.
pub fn prepare(files: &[ModelFile], dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> CloneResult<()> {
    fs::create_dir_all(dir)?;
    if let Some(f) = files.iter().find(|f| f.digest == Digest::Unknown) {
        return Err(CloneError::Unpinned(f.file.to_owned()));
    }
    let total = missing_bytes(files, dir).max(1);
    let mut base = 0u64;
    for f in files.iter().filter(|f| !f.is_ready_in(dir)) {
        if !check_unnoted(f, dir)? {
            if let Some(parent) = f.path_in(dir).parent() {
                fs::create_dir_all(parent)?;
            }
            fetch(&f.source(), f, dir, &mut |d| progress((base + d).min(total), total))?;
        }
        base += f.approx_bytes;
    }
    Ok(())
}

/// The first byte a "206 Partial Content" answer starts at.
fn range_start(content_range: Option<&str>) -> Option<u64> {
    content_range?.trim().strip_prefix("bytes ")?.split('-').next()?.trim().parse().ok()
}

/// One file, resumed from its ".download" part when there is one, checked
/// against its digest before it takes its name.
fn fetch(url: &str, f: &ModelFile, dir: &Path, progress: &mut dyn FnMut(u64) -> bool) -> CloneResult<()> {
    let target = f.path_in(dir);
    let mut part = target.clone().into_os_string();
    part.push(".download");
    let part = PathBuf::from(part);
    let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    // All of it may be here already (stopped just before it was checked):
    // asking for more would only get "416 Range Not Satisfiable".
    if have >= f.approx_bytes && matches(&part, f.digest)? {
        return finish(&part, f, dir);
    }
    let mut req = agent().get(url);
    if have > 0 {
        req = req.header("Range", &format!("bytes={have}-"));
    }
    let mut resp = match req.call() {
        Ok(r) => r,
        // Nothing past what is here: it is whole (checked), or it is wrong
        // and goes, so the next try starts again instead of stopping here.
        Err(ureq::Error::StatusCode(416)) if have > 0 => return finish(&part, f, dir),
        Err(e) => return Err(CloneError::Network(e.to_string())),
    };
    let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
    if have > 0 && (resp.status().as_u16() != 206 || range_start(header("content-range").as_deref()) != Some(have)) {
        have = 0;
    }
    // The length must be known, so a download cut short is never kept.
    let length: u64 =
        header("content-length").and_then(|v| v.parse().ok()).ok_or_else(|| CloneError::Network("the server did not say how big the file is".into()))?;
    let want = length + have;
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
    if done != want {
        // Cut short: what came is kept for the next try (resumed from there).
        return Err(CloneError::Network("the download stopped early".into()));
    }
    finish(&part, f, dir)
}

/// Puts a finished download in place if it has the file's digest; throws it
/// away if not.
fn finish(part: &Path, f: &ModelFile, dir: &Path) -> CloneResult<()> {
    if !matches(part, f.digest)? {
        let _ = fs::remove_file(part);
        return Err(CloneError::Damaged);
    }
    fs::rename(part, f.path_in(dir))?;
    fs::write(f.note_in(dir), f.digest.note())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_part_file_is_checked_and_kept_or_thrown_away() {
        use sha2::Digest as _;
        let dir = temp("whole-part");
        let body = b"all of the model".to_vec();
        let sum: String = sha2::Sha256::digest(&body).iter().map(|b| format!("{b:02x}")).collect();
        let sum: &'static str = Box::leak(sum.into_boxed_str());
        let f = ModelFile { file: "m.bin", url: "https://127.0.0.1:9/never", approx_bytes: body.len() as u64, digest: Digest::Sha256(sum) };
        let part = dir.join("m.bin.download");
        // Whole and right: put in place without asking the server for more.
        fs::write(&part, &body).unwrap();
        fetch(f.url, &f, &dir, &mut |_| true).unwrap();
        assert!(f.is_ready_in(&dir) && !part.exists());
        // Whole but wrong (416 from the server): thrown away, so the next try starts again.
        let _ = fs::remove_file(f.path_in(&dir));
        fs::write(&part, b"something else, as long").unwrap();
        assert!(matches!(finish(&part, &f, &dir), Err(CloneError::Damaged)));
        assert!(!part.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("qassa-clone-models-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    // SHA-256 and Git blob SHA-1 of "abc".
    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const ABC_GIT: &str = "f2ba8f84ab5c1bce84a7b441cb1959cfc7093b7f";

    #[test]
    fn missing_files_are_counted_and_mirrors_keep_the_path() {
        let dir = temp("count");
        let a = ModelFile { file: "a.onnx", url: hf!("x/y", "0123abc", "a.onnx"), approx_bytes: 100, digest: Digest::Sha256(ABC_SHA256) };
        let b = ModelFile { file: "b.gguf", url: "https://example.org/b.gguf", approx_bytes: 50, digest: Digest::GitBlobSha1(ABC_GIT) };
        assert_eq!(a.url, "https://huggingface.co/x/y/resolve/0123abc/a.onnx");
        assert_eq!(missing_bytes(&[a, b], &dir), 150);
        // Here but never checked: still missing until checked.
        fs::write(a.path_in(&dir), b"abc").unwrap();
        assert_eq!(missing_bytes(&[a, b], &dir), 150);
        // Checked on the way (no network needed: it matches).
        prepare(&[a], &dir, &mut |_, _| panic!("no download")).unwrap();
        assert!(a.is_ready_in(&dir));
        assert_eq!(missing_bytes(&[a, b], &dir), 50);
        assert_eq!(mirrored(a.url, "https://files.example.com/m/"), "https://files.example.com/m/x/y/resolve/0123abc/a.onnx");
        assert_eq!(mirrored(b.url, "https://m"), b.url, "only Hugging Face addresses move");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn files_are_checked_by_their_digest_before_they_are_used() {
        let dir = temp("digest");
        let p = dir.join("x");
        fs::write(&p, b"abc").unwrap();
        assert!(matches(&p, Digest::Sha256(ABC_SHA256)).unwrap());
        assert!(matches(&p, Digest::GitBlobSha1(ABC_GIT)).unwrap());
        assert!(!matches(&p, Digest::Sha256(ABC_GIT)).unwrap());
        assert!(!matches(&p, Digest::Unknown).unwrap());
        // A file from an older version that does not match is deleted, not used.
        let f = ModelFile { file: "old.onnx", url: "https://example.org/old.onnx", approx_bytes: 3, digest: Digest::Sha256(ABC_SHA256) };
        fs::write(f.path_in(&dir), b"abd").unwrap();
        assert!(!check_unnoted(&f, &dir).unwrap());
        assert!(!f.path_in(&dir).exists());
        // A finished download that does not match never takes the file's name.
        let part = dir.join("old.onnx.download");
        fs::write(&part, b"tampered").unwrap();
        assert!(matches!(finish(&part, &f, &dir), Err(CloneError::Damaged)));
        assert!(!part.exists() && !f.path_in(&dir).exists());
        fs::write(&part, b"abc").unwrap();
        finish(&part, &f, &dir).unwrap();
        assert!(f.is_ready_in(&dir));
        // A changed note (another digest) means checking again.
        fs::write(f.note_in(&dir), "sha256:0000").unwrap();
        assert!(!f.is_ready_in(&dir));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_with_no_known_digest_is_never_fetched() {
        let dir = temp("unknown");
        let f = ModelFile { file: "u.onnx", url: "https://example.org/u.onnx", approx_bytes: 3, digest: Digest::Unknown };
        fs::write(f.path_in(&dir), b"abc").unwrap();
        assert!(!f.is_ready_in(&dir), "never counted as ready");
        assert!(matches!(prepare(&[f], &dir, &mut |_, _| panic!("no download")), Err(CloneError::Unpinned(_))));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_resumed_download_must_start_where_ours_stopped() {
        assert_eq!(range_start(Some("bytes 100-199/200")), Some(100));
        assert_eq!(range_start(Some("bytes */200")), None);
        assert_eq!(range_start(None), None);
    }

    #[test]
    fn every_model_file_is_pinned_to_a_revision() {
        for f in crate::audar::FILES.iter().chain(crate::openvoice::FILES.iter()) {
            assert!(!f.url.contains("/resolve/main/"), "{}", f.url);
            assert!(f.url.starts_with("https://"), "{}", f.url);
        }
    }

    /// Run by hand (or in CI with network): downloads each pinned file and
    /// checks it has the digest written here. `cargo test -p qassa-clone --
    /// --ignored pinned`.
    #[test]
    #[ignore]
    fn pinned_files_have_the_digests_written_here() {
        let dir = temp("pinned");
        for f in crate::audar::FILES.iter().chain(crate::openvoice::FILES.iter()) {
            if f.digest == Digest::Unknown {
                eprintln!("TODO: no digest yet for {}", f.url);
                continue;
            }
            prepare(&[*f], &dir, &mut |_, _| true).unwrap_or_else(|e| panic!("{}: {e}", f.url));
            let _ = fs::remove_file(f.path_in(&dir));
        }
        let _ = fs::remove_dir_all(dir);
    }
}
