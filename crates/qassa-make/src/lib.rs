//! # qassa-make
//!
//! The optional "Make new things" pack (v1.11, No filming): things made
//! from words or from a still photo, entirely on the person's own computer,
//! each off until it is downloaded from the AI models screen:
//!
//! - **Pictures from words**: Z-Image-Turbo (Apache-2.0), run by
//!   stable-diffusion.cpp (MIT), a pinned release build checked by SHA-256.
//! - **Short clips from words**: Wan 2.1 text-to-video 1.3B (Apache-2.0),
//!   the same runtime. Graphics cards only.
//! - **Depth motion**: Depth Anything V2 Small (Apache-2.0) finds how far
//!   each part of a photo is, through tract (pure Rust, already in Qassa);
//!   [`parallax`] then moves a camera through the photo. Runs on any computer.
//! - **Music from words**: ACE-Step 1.5 (MIT) through acestep.cpp (MIT). Its
//!   weights are pinned; its runtime has no release build to pin yet, so
//!   that part is not offered until an update brings one ([`catalog`]).
//!
//! Everything made is marked as AI-made in the project and carries the
//! model's name and licence ([`record`]). In an ad, a picture is never of
//! the product itself: only a background or a mood ([`prompt`]).
//!
//! [`install`] sets a pack up through a [`install::Runner`], so the steps
//! are tested without a network; [`run`] builds the runtime's command lines
//! and runs them through a [`run::Maker`], which tests replace with a fake.

pub mod catalog;
pub mod child;
pub mod depth;
pub mod fit;
pub mod install;
pub mod parallax;
pub mod prompt;
pub mod record;
pub mod run;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The four things the pack makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Picture,
    Clip,
    Depth,
    Music,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Picture, Kind::Clip, Kind::Depth, Kind::Music];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Picture => "picture",
            Kind::Clip => "clip",
            Kind::Depth => "depth",
            Kind::Music => "music",
        }
    }

    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }
}

#[derive(Debug, Error)]
pub enum MakeError {
    #[error("could not download: {0}")]
    Network(String),
    #[error("the download was damaged; please try again")]
    Damaged,
    #[error("this computer can't run it")]
    NotHere,
    #[error("this version of Qassa can't set it up yet")]
    NotReady,
    #[error("set it up first")]
    NotInstalled,
    #[error("ads show the real product only")]
    Product,
    #[error("write some words first")]
    NoWords,
    #[error("it could not be made: {0}")]
    Failed(String),
    #[error("{0}")]
    Disk(#[from] std::io::Error),
    #[error("stopped")]
    Cancelled,
    /// The program was set up but does not start on this computer (a
    /// system library it needs is missing or too old).
    #[error("the program does not start on this computer: {0}")]
    Runtime(String),
}

pub type MakeResult<T> = Result<T, MakeError>;

impl From<qassa_clone::CloneError> for MakeError {
    fn from(e: qassa_clone::CloneError) -> Self {
        use qassa_clone::CloneError as C;
        match e {
            C::Network(m) => MakeError::Network(m),
            C::Damaged => MakeError::Damaged,
            C::Unpinned(_) => MakeError::NotReady,
            C::Cancelled => MakeError::Cancelled,
            C::Disk(d) => MakeError::Disk(d),
            other => MakeError::Failed(other.to_string()),
        }
    }
}

impl From<qassa_media::MediaError> for MakeError {
    fn from(e: qassa_media::MediaError) -> Self {
        MakeError::Failed(e.to_string())
    }
}
