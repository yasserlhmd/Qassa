//! # qassa-style
//!
//! "Copy a style": Qassa studies a video whose editing the creator likes
//! and measures how it is edited (how often it cuts, whether cuts land on
//! the beat, how it zooms, its transitions, captions, colour, shape, music
//! and ending), then applies the same choices to the creator's own video
//! in one undo step. Only numbers are kept: the reference's picture, music
//! and words are never reused, and its frames are never written to disk.
//! No AI model is needed.
//!
//! - [`analyse`] turns a video file into a [`StyleRecipe`].
//! - [`presets`] are twelve ready-made recipes (the same file format).
//! - [`describe`] writes the style card, one sentence per choice.
//! - [`suggest`] picks three presets that fit a video.
//! - [`plan_apply`] turns a recipe into timeline commands; [`apply`] runs
//!   them (with music, beat cutting and whooshes) as one undo step.

mod analyse;
mod apply;
mod colour;
mod describe;
pub mod library;
mod motion;
mod recipe;
mod shots;
mod sound;
mod text;

pub use analyse::{analyse, study, Study};
pub use apply::{all_parts, apply, look_at, parts_on, plan_apply, Applied, ApplyFiles, Strength, APPLY_LABEL};
pub use describe::{describe, StyleLine, PARTS};
pub use recipe::{
    Names, OnBeat, Shape, StyleCaptions, StyleFraming, StyleLook, StyleMusic, StyleRecipe, StyleTransition, Zoom, RECIPE_VERSION, STYLE_EXTENSION,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq)]
pub enum StyleError {
    #[error("This file has no moving picture, so there is no editing style to learn from it. Pick a video file.")]
    NoVideo,
    #[error("This video is too short to learn a style from. Pick one that is a few seconds long or more.")]
    TooShort,
    #[error("Qassa could not read this video ({0}). Try another file.")]
    Unreadable(String),
    #[error("This is not a style file Qassa can use: {0}.")]
    BadStyle(String),
    #[error("The style could not be applied: {0}")]
    Edit(String),
    #[error("Stopped.")]
    Cancelled,
}

/// The preset ids, in the order they are shown.
pub const PRESET_IDS: [&str; 12] = [
    "fast-hype",
    "calm-vlog",
    "podcast-clip",
    "explainer",
    "documentary",
    "gulf-storytelling",
    "breaking-news",
    "meme-edit",
    "product-ad",
    "cinematic-travel",
    "tutorial",
    "motivational",
];

const PRESET_FILES: [&str; 12] = [
    include_str!("../../../assets/styles/fast-hype.json"),
    include_str!("../../../assets/styles/calm-vlog.json"),
    include_str!("../../../assets/styles/podcast-clip.json"),
    include_str!("../../../assets/styles/explainer.json"),
    include_str!("../../../assets/styles/documentary.json"),
    include_str!("../../../assets/styles/gulf-storytelling.json"),
    include_str!("../../../assets/styles/breaking-news.json"),
    include_str!("../../../assets/styles/meme-edit.json"),
    include_str!("../../../assets/styles/product-ad.json"),
    include_str!("../../../assets/styles/cinematic-travel.json"),
    include_str!("../../../assets/styles/tutorial.json"),
    include_str!("../../../assets/styles/motivational.json"),
];

/// The twelve ready-made styles, named by what they are.
pub fn presets() -> Vec<StyleRecipe> {
    PRESET_FILES.iter().map(|text| StyleRecipe::from_json(text).expect("built-in styles are valid")).collect()
}

/// One preset by id.
pub fn preset(id: &str) -> Option<StyleRecipe> {
    presets().into_iter().find(|p| p.id == id)
}

/// Reads a shared `.qassastyle` file's text.
pub fn read_style(text: &str) -> Result<StyleRecipe, StyleError> {
    StyleRecipe::from_json(text).map_err(StyleError::BadStyle)
}

/// What kind of video the creator is editing, for suggestions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Signals {
    /// Someone talks.
    pub speech: bool,
    /// A face is on screen most of the time (a talking head).
    pub face: bool,
    /// It shows a product.
    pub product: bool,
}

impl Signals {
    /// What the timeline itself says: words mean speech, and words on a
    /// video track mean someone talking to camera. Products can't be told
    /// from the timeline: the app sets that from what the creator said.
    pub fn from_timeline(tl: &qassa_timeline::Timeline) -> Signals {
        let speech = !tl.transcripts.is_empty();
        let face = speech
            && tl.tracks.iter().filter(|t| t.kind == qassa_timeline::TrackKind::Video).flat_map(|t| &t.clips).any(|c| tl.transcripts.contains_key(&c.asset));
        Signals { speech, face, product: false }
    }
}

/// Three preset ids that fit a video, best first.
pub fn suggest(signals: &Signals) -> Vec<&'static str> {
    if signals.product {
        vec!["product-ad", "fast-hype", "explainer"]
    } else if signals.speech && signals.face {
        vec!["fast-hype", "explainer", "podcast-clip"]
    } else if signals.speech {
        vec!["explainer", "documentary", "calm-vlog"]
    } else {
        vec!["cinematic-travel", "meme-edit", "fast-hype"]
    }
}
