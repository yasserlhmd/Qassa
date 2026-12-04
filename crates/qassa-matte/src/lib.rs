//! # qassa-matte
//!
//! Background removal, entirely on the user's own computer. Robust Video
//! Matting (RVM, MobileNetV3, GPL-3.0) finds the person in every frame,
//! remembering the frames before so edges don't flicker. It runs through
//! tract, a pure-Rust ONNX runtime, so nothing native needs installing.
//!
//! Finding the person is slow (a few frames a second), so it is
//! done once per file, in the background, and the result is kept as a
//! "mask track" in a cache folder. Preview and export then only read it.

mod model;
mod track;

pub use model::{download_model, MatteModel, Matter, RVM_MOBILENET};
pub use track::{mask_path, prepare, set_cache_dir, Mask, MaskTrack};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum MatteError {
    #[error("could not download the background model: {0}")]
    Network(String),
    #[error("could not read or write {0}")]
    Disk(String),
    #[error("the downloaded background model was damaged; please try again")]
    Damaged,
    #[error("the background model failed: {0}")]
    Model(String),
    #[error(transparent)]
    Media(#[from] qassa_media::MediaError),
    #[error("stopped")]
    Cancelled,
}

pub type MatteResult<T> = Result<T, MatteError>;

impl From<std::io::Error> for MatteError {
    fn from(e: std::io::Error) -> Self {
        MatteError::Disk(e.to_string())
    }
}
