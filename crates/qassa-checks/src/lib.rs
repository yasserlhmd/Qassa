//! # qassa-checks
//!
//! Two friendly checks that never block:
//!
//! - **Clip check** ([`clip`]): when clips come in, a quick look at a few
//!   frames and a little of the sound finds what is easy to miss on a small
//!   screen: too dark, shaky, sideways, too quiet, distorted sound, a face
//!   cut off at the edge. Each problem comes with the tool that fixes it, or
//!   a note on filming it again.
//! - **Ready to post** ([`post`]): before export, text inside the apps'
//!   safe area, Arabic punctuation and direction, text that stands out from
//!   the picture, captions clear of faces, loudness, lengths per platform
//!   and an AI label where a computer voice was used.
//!
//! The decisions are pure functions over measured facts (unit-tested on
//! synthetic frames and sound); [`measure`] gathers the facts from real
//! files and rendered frames.

pub mod clip;
pub mod measure;
pub mod post;
pub mod text;

pub use clip::{clip_issues, ClipFacts, ClipFix, ClipIssue, ClipReport};
pub use measure::{check_clip, measure_post, PostFacts};
pub use post::{post_check, PostFix, PostItem, PostReport, Seen, SeenKind};
