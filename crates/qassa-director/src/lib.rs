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
mod llm;
mod remote;
mod model;
mod moments;
mod outline;
pub mod postkit;
pub mod translate;

pub use llm::{grammar, messages, parse_reply, prompt, Thinker, ThinkError, CHUNK_WORDS};
pub use remote::Remote;
pub use model::{download_model, LanguageModel, QWEN3_1_7B, QWEN3_4B};
pub use outline::{outline, Part};
pub use moments::{assess, quick_moments, sentences, Moment, PickedBy, Sentence, ShortLength, Signal, Sure};
