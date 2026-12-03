//! # sard-director
//!
//! Finds the moments of a long talking video that would make good shorts,
//! and suggests a title and an opening hook for each.
//!
//! Two ways, same answer shape:
//! - [`quick_moments`] scores the transcript with simple rules. Instant, no
//!   download, used when the language model isn't there.
//! - [`Thinker`] asks a local open language model (Qwen3-4B through
//!   llama.cpp, in the `sard-think` helper program) to choose, and checks
//!   what it says against the transcript.

mod llm;
mod model;
mod moments;
mod outline;

pub use llm::{grammar, parse_reply, prompt, Thinker, ThinkError, CHUNK_WORDS};
pub use model::{download_model, LanguageModel, QWEN3_4B};
pub use outline::{outline, Part};
pub use moments::{assess, quick_moments, sentences, Moment, PickedBy, Sentence, ShortLength, Signal, Sure};
