//! # qassa-director
//!
//! Finds the moments of a long talking video that would make good shorts,
//! and suggests a title and an opening hook for each.
//!
//! Two ways, same answer shape:
//! - [`quick_moments`] scores the transcript with simple rules. Instant, no
//!   download, used when the language model isn't there.
//! - [`Thinker`] asks a local open language model (Qwen3-4B through
//!   llama.cpp, in the `qassa-think` helper program) to choose, and checks
//!   what it says against the transcript.

pub mod chat;
pub mod diagnose;
mod llm;
mod model;
mod moments;
mod outline;
pub mod postkit;
// Post pack folder
pub mod postpack;
mod remote;
pub mod see;
pub mod translate;

pub use llm::{grammar, messages, parse_reply, prompt, ThinkError, Thinker, CHUNK_WORDS};
pub use model::{download_model, LanguageModel, VisionModel, QWEN3_0_6B, QWEN3_1_7B, QWEN3_4B, QWEN3_VL_2B, QWEN3_VL_4B};
pub use moments::{assess, quick_moments, sentences, Moment, PickedBy, Sentence, ShortLength, Signal, Sure};
pub use outline::{outline, Part};
pub use remote::Remote;
pub use see::{fake_see, parse_photo, photo_grammar, photo_prompt, PhotoFacts};
