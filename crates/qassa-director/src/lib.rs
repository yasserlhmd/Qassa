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
//!
//! In the browser (WebAssembly) only the word rules of [`chat`] and
//! [`diagnose`] are built: no models, no helper programs, no network.

pub mod chat;
pub mod diagnose;
#[cfg(not(target_arch = "wasm32"))]
mod llm;
#[cfg(not(target_arch = "wasm32"))]
mod model;
#[cfg(not(target_arch = "wasm32"))]
mod moments;
#[cfg(not(target_arch = "wasm32"))]
mod outline;
#[cfg(not(target_arch = "wasm32"))]
pub mod points;
#[cfg(not(target_arch = "wasm32"))]
pub mod postkit;
// Post pack folder
#[cfg(not(target_arch = "wasm32"))]
pub mod postpack;
#[cfg(not(target_arch = "wasm32"))]
mod remote;
#[cfg(not(target_arch = "wasm32"))]
pub mod see;
pub mod tips;
#[cfg(not(target_arch = "wasm32"))]
pub mod translate;

#[cfg(not(target_arch = "wasm32"))]
pub use llm::{grammar, messages, parse_reply, prompt, ThinkError, Thinker, CHUNK_WORDS};
#[cfg(not(target_arch = "wasm32"))]
pub use model::{download_model, LanguageModel, VisionModel, QWEN3_0_6B, QWEN3_1_7B, QWEN3_4B, QWEN3_VL_2B, QWEN3_VL_4B};
#[cfg(not(target_arch = "wasm32"))]
pub use moments::{assess, quick_moments, sentences, Moment, PickedBy, Sentence, ShortLength, Signal, Sure};
#[cfg(not(target_arch = "wasm32"))]
pub use outline::{outline, Part};
#[cfg(not(target_arch = "wasm32"))]
pub use remote::Remote;
#[cfg(not(target_arch = "wasm32"))]
pub use see::{fake_see, parse_photo, photo_grammar, photo_prompt, PhotoFacts};
