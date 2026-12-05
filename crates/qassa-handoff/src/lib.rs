//! # qassa-handoff
//!
//! Hand-off to a professional editor: the current timeline written as a
//! project file that Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive
//! or Shotcut can open. The files reference the original media where it is;
//! nothing is copied or rendered.
//!
//! - [`to_fcpxml`]: FCPXML 1.9, for Final Cut Pro, DaVinci Resolve and Premiere Pro.
//! - [`to_otio`]: OpenTimelineIO JSON, for Resolve, Premiere and pipeline tools.
//! - [`to_mlt`]: MLT XML, for Kdenlive and Shotcut.
//!
//! What goes over: every track and clip, with its place on the timeline, its
//! trim (in point in the media), its speed and its volume. All times are
//! snapped to the timeline's frame grid. Muted and hidden tracks are kept,
//! marked as switched off where the format can say so.
//!
//! What does not: titles, captions, stickers, the brand mark, the progress
//! bar, transitions, and clip effects (framing, colour, background removal,
//! cleaned voice, motion keyframes and the like). The other editor sees the
//! plain cut. Captions can be handed over separately as an SRT file.

mod common;
mod fcpxml;
mod mlt;
mod otio;

pub use fcpxml::to_fcpxml;
pub use mlt::to_mlt;
pub use otio::to_otio;
