//! # sard-timeline
//!
//! The project document of the Sard video editor, with no dependency on any
//! media engine. A [`Timeline`] holds assets and tracks of clips; it only
//! ever changes through typed [`Op`]s, usually produced by a [`Command`] and
//! applied by an [`Editor`], which makes every change validated, atomic and
//! undoable. The UI and the AI assistant use exactly the same commands.

mod command;
mod editor;
mod model;
mod ops;
mod time;

pub use command::{Command, Edge};
pub use editor::{Editor, Transaction};
pub use model::{Asset, AssetKind, Clip, Id, Settings, Timeline, Track, TrackKind, FORMAT_VERSION};
pub use ops::{EditError, EditResult, Op};
pub use time::{Rational, Time, TICKS_PER_SECOND};
