//! # qassa-media
//!
//! Reading media files. On computers and phones FFmpeg does it (`native`):
//! `probe` describes a file, and `VideoDecoder` returns the RGBA frame shown
//! at any time, scaled for preview; `AudioDecoder` returns stereo samples
//! the same way.
//!
//! In the browser (WebAssembly) there is no FFmpeg: `web` has the same
//! names, fed with the pictures and sound the page decoded with the
//! browser's own tools, so the engine compiles for the browser unchanged.

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;

/// The browser backend is also built (and tested) on computers, so its
/// tests run with the rest; the browser build uses it as the crate itself.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(dead_code)]
#[path = "web.rs"]
mod web_tests;
