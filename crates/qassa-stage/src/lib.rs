//! # qassa-stage
//!
//! 3D scenes for videos made without filming: characters that talk and
//! move, everyday objects, and places around them, all drawn in one chosen
//! style by a small software renderer, so it works the same on every
//! computer and phone. A scene is the `Stage` data of the project; this
//! crate turns it into pictures, understands scene requests in plain words,
//! offers ready scenes, and moves scenes in and out of 3D apps like Blender.

pub mod animate;
pub mod blender;
pub mod figure;
pub mod lipsync;
pub mod math;
pub mod mesh;
pub mod model;
pub mod photo;
pub mod places;
pub mod props;
pub mod raster;
pub mod ready;
pub mod scene;
pub mod words;

pub use animate::VoiceNow;
pub use lipsync::{envelope, VoiceTrack, ENVELOPE_RATE};
pub use mesh::Texture;
pub use model::Model;
pub use raster::Picture;
pub use scene::{render, Inputs};
