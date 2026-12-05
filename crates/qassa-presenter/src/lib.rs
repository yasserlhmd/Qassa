//! # qassa-presenter
//!
//! "Your presenter": a talking clip of a person whose lips are moved to
//! match new words (their copied voice reading text, a new recording, or a
//! fixed word), on the user's own computer, only for a person who said on
//! camera, with a code shown at that moment, that they agree.
//!
//! - [`protocol`]: the JSON lines Qassa and the helper exchange.
//! - [`install`]: the optional "Presenter pack" (a pinned `uv`, its own
//!   Python, PyTorch for the graphics card, the helper, the model files),
//!   planned from what the computer can do and installed into Qassa's data
//!   folder.
//! - [`backend`]: what makes the video: the helper program, or a stand-in
//!   for tests ([`backend::FakePresenter`]).
//! - [`faces`]: a face's fingerprint (SFace, Apache-2.0) and whether the
//!   face in a clip is the person who gave consent.
//! - [`person`]: the people who gave consent, kept on this computer only.
//! - [`placement`]: the edits that put the result on the timeline.

pub mod backend;
pub mod faces;
pub mod install;
pub mod person;
pub mod placement;
pub mod protocol;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PresenterError {
    #[error("could not download: {0}")]
    Network(String),
    #[error("the download was damaged; please try again")]
    Damaged,
    #[error("{0}")]
    Disk(#[from] std::io::Error),
    #[error("the face model failed: {0}")]
    Model(String),
    #[error("the presenter helper: {code}: {message}")]
    Helper { code: String, message: String },
    #[error("setting up the presenter pack failed: {0}")]
    Install(String),
    #[error("could not read or write the video: {0}")]
    Media(String),
    #[error("that person is not on this computer")]
    NoPerson,
    #[error("cancelled")]
    Cancelled,
}

impl From<qassa_clone::CloneError> for PresenterError {
    fn from(e: qassa_clone::CloneError) -> PresenterError {
        match e {
            qassa_clone::CloneError::Network(m) => PresenterError::Network(m),
            qassa_clone::CloneError::Damaged => PresenterError::Damaged,
            qassa_clone::CloneError::Disk(e) => PresenterError::Disk(e),
            qassa_clone::CloneError::Cancelled => PresenterError::Cancelled,
            e => PresenterError::Model(e.to_string()),
        }
    }
}

impl From<qassa_media::MediaError> for PresenterError {
    fn from(e: qassa_media::MediaError) -> PresenterError {
        PresenterError::Media(e.to_string())
    }
}

impl PresenterError {
    /// The helper's own code ("outOfMemory", "noModel", ...), or a short
    /// one for the rest, for the app to word.
    pub fn code(&self) -> &str {
        match self {
            PresenterError::Helper { code, .. } => code,
            PresenterError::Network(_) => "network",
            PresenterError::Damaged => "damaged",
            PresenterError::Disk(_) => "disk",
            PresenterError::Model(_) => "faceModel",
            PresenterError::Install(_) => "install",
            PresenterError::Media(_) => "media",
            PresenterError::NoPerson => "noPerson",
            PresenterError::Cancelled => "cancelled",
        }
    }
}

pub type PresenterResult<T> = Result<T, PresenterError>;
