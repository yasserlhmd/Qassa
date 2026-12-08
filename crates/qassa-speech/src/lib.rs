//! # qassa-speech
//!
//! Turns speech in a media file into timed words, entirely on the user's own
//! computer with whisper.cpp. The model is downloaded once, on first use,
//! and checked against its published checksum. [`align`] lines the heard
//! words up with a script read from the teleprompter.

pub mod align;
mod download;
mod voice;
pub use voice::fit_to_voice;
#[cfg(feature = "whisper")]
mod whisper;

pub use download::{download_model, tls_config, DownloadError};
#[cfg(feature = "whisper")]
pub use whisper::{gpu_allowed, WhisperTranscriber};

use qassa_media::AudioDecoder;
use qassa_timeline::{AudioSetup, Time, Transcript, Word, TICKS_PER_SECOND};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Whisper listens at 16 kHz mono.
pub const SAMPLE_RATE: u32 = 16_000;

/// A speech model that can be downloaded.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeechModel {
    /// File name in the models folder.
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    /// SHA-1 as published next to the model.
    pub sha1: &'static str,
}

/// Whisper large-v3-turbo, 5-bit: the best balance of Arabic accuracy, speed
/// and size on an ordinary laptop. MIT licence.
pub const TURBO: SpeechModel = SpeechModel {
    file: "ggml-large-v3-turbo-q5_0.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
    bytes: 574_041_195,
    sha1: "e050f7970618a659205450ad97eb95a18d69c9ee",
};

/// Whisper small, 5-bit: a third of the size and several times faster, for
/// computers with little memory. Less accurate, most of all in Arabic. MIT.
pub const SMALL: SpeechModel = SpeechModel {
    file: "ggml-small-q5_1.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
    bytes: 190_085_487,
    sha1: "6fe57ddcfdd1c6b07cdcc73aaf620810ce5fc771",
};

/// Whisper base, 5-bit: the smallest that still makes usable captions, for
/// computers with little memory. Least accurate of the three. MIT.
pub const BASE: SpeechModel = SpeechModel {
    file: "ggml-base-q5_1.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin",
    bytes: 59_707_625,
    sha1: "a3733eda680ef76256db5fc5dd9de8629e62c5e7",
};

impl SpeechModel {
    pub fn path_in(&self, dir: &Path) -> PathBuf {
        dir.join(self.file)
    }

    /// Whether a complete copy is already in `dir`. Size only: the checksum
    /// was checked when it was downloaded.
    pub fn is_ready_in(&self, dir: &Path) -> bool {
        std::fs::metadata(self.path_in(dir)).is_ok_and(|m| m.len() == self.bytes)
    }
}

#[derive(Debug, Error)]
pub enum SpeechError {
    #[error("could not read the sound: {0}")]
    Media(#[from] qassa_media::MediaError),
    #[error("speech recognition failed: {0}")]
    Model(String),
    #[error("cancelled")]
    Cancelled,
}

pub type SpeechResult<T> = Result<T, SpeechError>;

/// Something that turns 16 kHz mono sound into words.
pub trait Transcriber: Send {
    /// `language` is an ISO 639-1 code, or `None` to detect it. `progress`
    /// gets 0..1 and returns false to cancel. Returns the language heard.
    fn transcribe(&mut self, pcm: &[f32], language: Option<&str>, progress: &mut dyn FnMut(f32) -> bool) -> SpeechResult<(String, Vec<Word>)>;
    /// Words to spell this way (names, the person's word notes), given to
    /// the model as part of its prompt. Empty clears it.
    fn set_hint(&mut self, _hint: &str) {}
    /// Whether its word times should be moved onto the voice afterwards
    /// ([`fit_to_voice`]): true for Whisper, whose times drift.
    fn fits_voice(&self) -> bool {
        false
    }
}

/// The sound of a media file as Whisper wants it.
pub fn load_pcm(path: impl AsRef<Path>) -> SpeechResult<Vec<f32>> {
    load_pcm_with(path, AudioSetup::default())
}

/// As [`load_pcm`], from the sound track `setup` picks.
pub fn load_pcm_with(path: impl AsRef<Path>, setup: AudioSetup) -> SpeechResult<Vec<f32>> {
    let mut dec = AudioDecoder::open_with(path, SAMPLE_RATE, setup)?;
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 8192 * 2];
    let mut pos = 0i64;
    while !dec.at_end() {
        dec.read(pos, &mut buf)?;
        out.extend(buf.as_chunks::<2>().0.iter().map(|p| (p[0] + p[1]) * 0.5));
        pos += (buf.len() / 2) as i64;
    }
    // Drop the silence padding after the end.
    while out.last() == Some(&0.0) {
        out.pop();
    }
    Ok(out)
}

/// Transcribes one media file into a [`Transcript`] in its own time.
pub fn transcribe_file(
    path: impl AsRef<Path>,
    transcriber: &mut dyn Transcriber,
    language: Option<&str>,
    progress: &mut dyn FnMut(f32) -> bool,
) -> SpeechResult<Transcript> {
    transcribe_file_with(path, AudioSetup::default(), transcriber, language, progress)
}

/// As [`transcribe_file`], listening to the sound track `setup` picks.
pub fn transcribe_file_with(
    path: impl AsRef<Path>,
    setup: AudioSetup,
    transcriber: &mut dyn Transcriber,
    language: Option<&str>,
    progress: &mut dyn FnMut(f32) -> bool,
) -> SpeechResult<Transcript> {
    let pcm = load_pcm_with(path, setup)?;
    if !progress(0.0) {
        return Err(SpeechError::Cancelled);
    }
    // A clip with a silent sound track (B-roll, a photo made into a video)
    // has nothing to hear: no words, instead of failing every caption run.
    if pcm.len() < SAMPLE_RATE as usize / 10 {
        return Ok(Transcript { language: language.unwrap_or_default().to_owned(), words: Vec::new() });
    }
    let (language, words) = transcriber.transcribe(&pcm, language, progress)?;
    let words = tidy(words);
    // Whisper's word times drift off the voice, closing the pauses between
    // words; put them back on it so "Remove pauses" finds them all.
    let words = if transcriber.fits_voice() { fit_to_voice(words, &pcm) } else { words };
    Ok(Transcript { language, words })
}

/// Hundredths of a second, as whisper.cpp counts, to timeline time.
pub fn from_centis(cs: i64) -> Time {
    Time(cs * (TICKS_PER_SECOND / 100))
}

/// Joins word pieces (a piece not starting with a space belongs to the word
/// before), drops empty and bracketed non-speech like "[Music]", and keeps
/// times in order.
pub fn tidy(pieces: Vec<Word>) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    for p in pieces {
        let glued = !p.text.starts_with(' ') && !out.is_empty();
        let text = p.text.trim();
        if text.is_empty() || (text.starts_with('[') && text.ends_with(']')) || (text.starts_with('(') && text.ends_with(')')) {
            continue;
        }
        match out.last_mut() {
            Some(last) if glued => {
                last.text.push_str(text);
                last.end = last.end.max(p.end);
            }
            _ => {
                let start = out.last().map_or(p.start, |l| p.start.max(l.start));
                out.push(Word::new(text, start, p.end.max(start)));
            }
        }
    }
    out
}

/// A prompt written with hesitations, which makes Whisper write them down
/// instead of tidying them away. Only for a known language: a prompt in the
/// wrong one could pull detection the wrong way.
pub fn filler_prompt(language: Option<&str>) -> Option<&'static str> {
    match language {
        Some("en") => Some("Umm, so, uh, I was like, hmm... Okay, um, let me think."),
        Some("ar") => Some("امم، يعني، آآ، كنت أقول... اه، خلني أفكر."),
        _ => None,
    }
}

/// The prompt Whisper starts from: the hesitations for a known language
/// (see [`filler_prompt`]) and then the spellings in `hint`, cut to about
/// 220 characters since Whisper's prompt is short. None when both are empty.
pub fn initial_prompt(language: Option<&str>, hint: &str) -> Option<String> {
    let hint: String = hint.trim().chars().take(220).collect();
    match (filler_prompt(language), hint.is_empty()) {
        (None, true) => None,
        (None, false) => Some(hint),
        (Some(f), true) => Some(f.to_owned()),
        (Some(f), false) => Some(format!("{f} {hint}")),
    }
}

/// A stand-in that "hears" one numbered word every half second of sound
/// above a whisper, with an "um" as every fourth. For tests and for trying
/// the captions flow without a model.
#[derive(Default)]
pub struct FakeTranscriber;

impl Transcriber for FakeTranscriber {
    fn transcribe(&mut self, pcm: &[f32], language: Option<&str>, progress: &mut dyn FnMut(f32) -> bool) -> SpeechResult<(String, Vec<Word>)> {
        let step = SAMPLE_RATE as usize / 2;
        let mut words = Vec::new();
        for (i, chunk) in pcm.chunks(step).enumerate() {
            if !progress(i as f32 * step as f32 / pcm.len().max(1) as f32) {
                return Err(SpeechError::Cancelled);
            }
            let loud = chunk.iter().any(|s| s.abs() > 0.01);
            if loud && chunk.len() == step {
                let start = from_centis(i as i64 * 50);
                // Every fourth word is a hesitation, so filler removal has something to find.
                let n = words.len() + 1;
                let text = if n % 4 == 0 { " um".to_string() } else { format!(" word{n}") };
                words.push(Word::new(text, start, start + from_centis(40)));
            }
        }
        progress(1.0);
        Ok((language.unwrap_or("en").to_string(), words))
    }
}
