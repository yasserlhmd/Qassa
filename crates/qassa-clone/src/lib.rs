//! # qassa-clone
//!
//! "Your voice": a copy of a person's own voice, made on their computer
//! from a reading they record live, after they read a consent sentence with
//! a code shown on screen (and the speech model hears that code). Another
//! person's voice needs that person's own recorded consent the same way.
//! There is no way in to make a voice from a file.
//!
//! - [`consent`]: the code, the sentence, and checking it was heard.
//! - [`notes`]: "how I say this word" notes, applied before any voice reads
//!   text and given to the speech model so captions spell names right.
//! - [`profile`]: voices kept on this computer only, and deleted on request.
//! - [`backend`]: what a voice maker and a voice changer must do, with
//!   stand-ins for tests ([`backend::FakeCloner`], [`backend::FakeConverter`]).
//! - [`audar`]: the real voice maker, Audar-TTS V1 Flash (llama.cpp) with the
//!   NeuCodec speech codec (ONNX).
//! - [`openvoice`]: the real voice changer, OpenVoice V2's tone converter (ONNX).
//! - [`audio`]: WAV files, loudness, fitting a word into its place.
//! - [`models`]: the files each needs, downloaded on first use.

pub mod audar;
pub mod audio;
pub mod backend;
pub mod consent;
pub mod models;
pub mod notes;
pub mod openvoice;
pub mod profile;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CloneError {
    #[error("could not download: {0}")]
    Network(String),
    #[error("the download was damaged; please try again")]
    Damaged,
    /// A model file whose digest this build does not know yet: never downloaded.
    #[error("this version of Qassa can't check {0} yet; please update Qassa")]
    Unpinned(String),
    #[error("the voice model failed: {0}")]
    Model(String),
    #[error("{0}")]
    Disk(#[from] std::io::Error),
    #[error("write some words first")]
    NoText,
    #[error("that voice is not on this computer")]
    NoProfile,
    #[error("cancelled")]
    Cancelled,
}

pub type CloneResult<T> = Result<T, CloneError>;
