//! # qassa-voice
//!
//! Text to speech on the user's own computer, with [Piper](https://github.com/rhasspy/piper)
//! (MIT; its phonemizer espeak-ng is GPL-3.0). The Piper program for this
//! computer and each voice are downloaded once, on first use. Arabic text
//! gets its short vowels added first (Piper's built-in tashkeel model), so
//! words without diacritics are read correctly.
//!
//! Nothing leaves the computer: the text goes to the Piper program on stdin
//! and comes back as a WAV file.

mod fetch;

pub use fetch::{fetch, FetchError};

use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VoiceError {
    #[error("could not download the voice: {0}")]
    Fetch(#[from] FetchError),
    #[error("the voice program failed: {0}")]
    Piper(String),
    #[error("there is no voice program for this computer")]
    Unsupported,
    #[error("write some words first")]
    NoText,
    #[error("{0}")]
    Disk(#[from] std::io::Error),
    #[error("cancelled")]
    Cancelled,
}

/// One Piper release for one kind of computer.
#[derive(Clone, Copy, Debug)]
pub struct PiperBuild {
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    /// Name of the program inside the unpacked folder.
    pub program: &'static str,
}

const RELEASE: &str = "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/";

/// The Piper program for the computer this was built for.
pub fn piper_build() -> Option<PiperBuild> {
    let (file, bytes, sha256) = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        ("piper_linux_x86_64.tar.gz", 26_460_462, "a50cb45f355b7af1f6d758c1b360717877ba0a398cc8cbe6d2a7a3a26e225992")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        ("piper_linux_aarch64.tar.gz", 26_004_717, "fea0fd2d87c54dbc7078d0f878289f404bd4d6eea6e7444a77835d1537ab88eb")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        ("piper_macos_aarch64.tar.gz", 19_146_957, "6b1eb03b3735946cb35216e063e7eebcc33a6bbf5dd96ec0217959bf1cdcb0cc")
    } else if cfg!(target_os = "macos") {
        ("piper_macos_x64.tar.gz", 19_146_927, "ced85c0a3df13945b1e623b878a48fdc2854d5c485b4b67f62857cf551deaf8b")
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        ("piper_windows_amd64.zip", 22_477_236, "f3c58906402b24f3a96d92145f58acba6d86c9b5db896d207f78dc80811efcea")
    } else {
        return None;
    };
    // Built from the name so each build only carries its own.
    let url: &'static str = Box::leak(format!("{RELEASE}{file}").into_boxed_str());
    Some(PiperBuild { url, bytes, sha256, program: if cfg!(windows) { "piper.exe" } else { "piper" } })
}

/// A voice that can be downloaded.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub id: &'static str,
    /// The speaker's name as shown.
    pub name: &'static str,
    /// ISO 639-1 language code.
    pub language: &'static str,
    pub female: bool,
    #[serde(skip)]
    pub url: &'static str,
    pub bytes: u64,
    /// Where the recordings came from, and whether a finished video may use
    /// the voice anywhere ("free"), or the licence should be checked first.
    pub licence: &'static str,
    pub free: bool,
}

const HF: &str = "https://huggingface.co/";

/// Voices offered, two per language. English voices are public domain;
/// the Arabic ones are the best open Arabic voices for Piper, with
/// licences shown so people can decide.
pub const VOICES: &[Voice] = &[
    Voice {
        id: "ar-kareem",
        name: "Kareem",
        language: "ar",
        female: false,
        url: "rhasspy/piper-voices/resolve/main/ar/ar_JO/kareem/medium/ar_JO-kareem-medium.onnx",
        bytes: 63_201_294,
        licence: "Arabic TTS training set by Ali Mokhammad (licence on its page)",
        free: false,
    },
    Voice {
        id: "ar-emirati",
        name: "Mariam",
        language: "ar",
        female: true,
        url: "vadimbelsky/arabic-emirati-female-piper/resolve/main/arabic-emirati-female-model.onnx",
        bytes: 63_516_686,
        licence: "MIT (as published by its author)",
        free: false,
    },
    Voice {
        id: "en-norman",
        name: "Norman",
        language: "en",
        female: false,
        url: "rhasspy/piper-voices/resolve/main/en/en_US/norman/medium/en_US-norman-medium.onnx",
        bytes: 63_531_379,
        licence: "Public domain (LibriVox recordings)",
        free: true,
    },
    Voice {
        id: "en-linda",
        name: "Linda",
        language: "en",
        female: true,
        url: "rhasspy/piper-voices/resolve/main/en/en_US/ljspeech/medium/en_US-ljspeech-medium.onnx",
        bytes: 63_531_379,
        licence: "Public domain (LJ Speech)",
        free: true,
    },
];

pub fn voice(id: &str) -> Option<&'static Voice> {
    VOICES.iter().find(|v| v.id == id)
}

impl Voice {
    pub fn model_url(&self) -> String {
        if self.url.starts_with("https://") {
            self.url.to_owned()
        } else {
            format!("{HF}{}", self.url)
        }
    }
    pub fn path_in(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.onnx", self.id))
    }
    pub fn config_in(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.onnx.json", self.id))
    }
    pub fn is_ready_in(&self, dir: &Path) -> bool {
        std::fs::metadata(self.path_in(dir)).is_ok_and(|m| m.len() == self.bytes) && self.config_in(dir).is_file()
    }
}

/// Where Piper and the voices live, inside the app's models folder.
#[derive(Clone, Debug)]
pub struct Voices {
    pub dir: PathBuf,
}

impl Voices {
    pub fn new(models_dir: &Path) -> Voices {
        Voices { dir: models_dir.join("voices") }
    }

    fn piper_dir(&self) -> PathBuf {
        self.dir.join("piper")
    }

    /// The Piper program, if it is already downloaded.
    pub fn program(&self) -> Option<PathBuf> {
        let b = piper_build()?;
        let p = self.piper_dir().join("piper").join(b.program);
        p.is_file().then_some(p)
    }

    /// Downloaded voices and Piper together, in bytes still to fetch.
    pub fn missing_bytes(&self, v: &Voice) -> u64 {
        let piper = if self.program().is_some() { 0 } else { piper_build().map_or(0, |b| b.bytes) };
        piper + if v.is_ready_in(&self.dir) { 0 } else { v.bytes }
    }

    /// Downloads whatever `v` still needs; `progress(done, total)` returns
    /// false to stop (a stopped download resumes next time).
    pub fn prepare(&self, v: &Voice, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<PathBuf, VoiceError> {
        std::fs::create_dir_all(&self.dir)?;
        let total = self.missing_bytes(v).max(1);
        let mut base = 0u64;
        if self.program().is_none() {
            let b = piper_build().ok_or(VoiceError::Unsupported)?;
            let archive = self.dir.join(if b.url.ends_with(".zip") { "piper.zip" } else { "piper.tar.gz" });
            fetch(b.url, &archive, b.bytes, Some(b.sha256), &mut |d, _| progress(d, total))?;
            unpack(&archive, &self.piper_dir())?;
            let _ = std::fs::remove_file(&archive);
            base = b.bytes;
        }
        if !v.is_ready_in(&self.dir) {
            let cfg_url = format!("{}.json", v.model_url());
            fetch_small(&cfg_url, &v.config_in(&self.dir))?;
            fetch(&v.model_url(), &v.path_in(&self.dir), v.bytes, None, &mut |d, _| progress(base + d, total))?;
        }
        self.program().ok_or_else(|| VoiceError::Piper("the voice program is missing after unpacking".into()))
    }

    /// Reads `text` aloud with voice `v` into `out` (a WAV file). `speed`
    /// 1.0 is the voice's own pace; 1.2 is a little faster.
    pub fn speak(&self, v: &Voice, text: &str, speed: f32, out: &Path) -> Result<(), VoiceError> {
        let text = clean_text(text);
        if text.is_empty() {
            return Err(VoiceError::NoText);
        }
        let program = self.program().ok_or_else(|| VoiceError::Piper("the voice program is not downloaded".into()))?;
        let part = out.with_extension("part.wav");
        let mut child = Command::new(&program)
            .arg("--model")
            .arg(v.path_in(&self.dir))
            .arg("--output_file")
            .arg(&part)
            .arg("--length_scale")
            .arg(format!("{:.3}", 1.0 / speed.clamp(0.5, 2.0)))
            .arg("--sentence_silence")
            .arg("0.25")
            .current_dir(program.parent().unwrap_or(Path::new(".")))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| VoiceError::Piper(format!("could not start: {e}")))?;
        // One paragraph per line: Piper reads each line as its own text.
        child.stdin.take().expect("stdin is piped").write_all(text.as_bytes())?;
        let output = child.wait_with_output()?;
        if !output.status.success() || !part.is_file() {
            let err = String::from_utf8_lossy(&output.stderr);
            let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no sound was made");
            let _ = std::fs::remove_file(&part);
            return Err(VoiceError::Piper(last.to_owned()));
        }
        std::fs::rename(&part, out)?;
        Ok(())
    }
}

/// Text as Piper should get it: one line, no symbols that would be read
/// out oddly, at most a few thousand characters.
pub fn clean_text(text: &str) -> String {
    let joined: String = text
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| if l.ends_with(['.', '!', '?', '؟', '…', ':', '،', ',']) { l.to_owned() } else { format!("{l}.") })
        .collect::<Vec<_>>()
        .join(" ");
    let kept: String = joined.chars().filter(|c| !matches!(c, '*' | '#' | '_' | '~' | '`' | '<' | '>' | '|')).collect();
    kept.chars().take(4000).collect::<String>().trim().to_owned()
}

/// Unpacks a .tar.gz or .zip with the system's tar (Windows 10 and later
/// ship one that also reads zip files).
fn unpack(archive: &Path, into: &Path) -> Result<(), VoiceError> {
    let _ = std::fs::remove_dir_all(into);
    std::fs::create_dir_all(into)?;
    let out = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .output()
        .map_err(|e| VoiceError::Piper(format!("could not unpack the voice program: {e}")))?;
    if !out.status.success() {
        return Err(VoiceError::Piper(format!("could not unpack the voice program: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    Ok(())
}

/// A small file (a voice's settings) in one go.
fn fetch_small(url: &str, target: &Path) -> Result<(), VoiceError> {
    let mut resp = fetch::agent().get(url).call().map_err(|e| FetchError::Network(e.to_string()))?;
    let text = resp.body_mut().with_config().limit(1 << 20).read_to_string().map_err(|e| FetchError::Network(e.to_string()))?;
    let part = target.with_extension("part");
    std::fs::write(&part, text)?;
    std::fs::rename(part, target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_tidied_for_reading() {
        assert_eq!(clean_text("  Hello there\n\nThis is **Qassa**  "), "Hello there. This is Qassa.");
        assert_eq!(clean_text("مرحبا بكم\nفي قصّة؟"), "مرحبا بكم. في قصّة؟");
        assert_eq!(clean_text(" \n "), "");
    }

    #[test]
    fn every_language_has_a_female_and_a_male_voice() {
        for lang in ["ar", "en"] {
            let vs: Vec<_> = VOICES.iter().filter(|v| v.language == lang).collect();
            assert!(vs.iter().any(|v| v.female) && vs.iter().any(|v| !v.female), "{lang}");
        }
        assert!(voice("en-linda").is_some_and(|v| v.free));
        assert!(piper_build().is_some(), "Piper exists for this computer");
    }
}
