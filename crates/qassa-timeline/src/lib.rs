//! # qassa-timeline
//!
//! The project document of the Qassa video editor, with no dependency on any
//! media engine. A [`Timeline`] holds assets and tracks of clips; it only
//! ever changes through typed [`Op`]s, usually produced by a [`Command`] and
//! applied by an [`Editor`], which makes every change validated, atomic and
//! undoable. The UI and the AI assistant use exactly the same commands.

mod captions;
mod command;
mod crossing;
mod cuts;
mod editor;
mod excerpt;
mod framing;
mod graphics;
// Try two hooks
pub mod hooks;
mod model;
mod ops;
pub mod search;
mod series;
pub mod stage;
mod story;
mod takes;
mod time;
mod zooms;
pub use zooms::{emoji_for, emphasis, emphasis_spaced, is_key_word, Emphasis, ZOOM_GAP, ZOOM_MIN_GAP, ZOOM_SCALE};

pub use captions::{
    decode_subtitle_bytes, group_pages, guess_language, page_at, parse_subtitles, retime_line, transcript_from_cues, CaptionAnimation, CaptionLook,
    CaptionPage, CaptionPlace, CaptionStyle, Cue, SubtitleFormat, TimedWord, Transcript, Word,
};
pub use command::{Command, Edge};
pub use crossing::{crossing_at, crossings, Crossing};
pub use cuts::{
    find_fillers, find_pauses, is_filler, keep_after_cuts, merge_ranges, word_cut, words_cut, AssetCuts, CutEffect, CutReason, MIN_PIECE, PAUSE_MIN, PAUSE_PAD,
};
pub use editor::{Editor, Transaction};
pub use stage::{hex_rgb, CameraMove, Figure, FigureKind, FigureLook, Gesture, HairStyle, HeadCover, Move, Prop, Shot, Stage, StageStyle};
pub use takes::{find_takes, Take};
mod grade;
mod group;
mod mix;
mod motion;
mod particles;
mod pin;
mod plugin;
mod ramp;
pub use framing::{cover_crop, steady_framing, FocusKey, Framing, DEAD_ZONE};
pub use grade::{hsl, run_nodes, GradeNode, Pick, PickPreset, MAX_NODES};
pub use graphics::{
    is_library_path, Animate, Backdrop, BarPlace, Brand, Corner, GreenScreen, Layout, Look, Marker, Overlay, OverlayField, Picture, Place, ProgressBar,
    Sticker, Title, TitleLook, TitleMotion, Transition, TransitionKind, DEFAULT_ACCENT, MAX_TRANSITION,
};
pub use group::{group_path, unfold_groups, Group, MAX_DEPTH as MAX_GROUP_DEPTH};
pub use mix::{Blend, GainKey, Layer, Mask, MaskShape, Sound, MAX_EQ_DB, MAX_FADE};
pub use model::{
    AiKind, AiMade, Asset, AssetKind, AudioSetup, Clip, Credit, Ears, Id, Settings, Timeline, Track, TrackKind, VoicePreset, FORMAT_VERSION, MAX_SPEED,
    MIN_SPEED,
};
pub use motion::{Ease, Motion, MotionKey, MAX_SCALE, MIN_SCALE};
pub use ops::{EditError, EditResult, Op};
pub use particles::{ParticleKind, Particles};
pub use pin::{PathKey, Pin};
pub use plugin::{validate_plugins, PluginUse, MAX_PLUGINS};
pub use ramp::{Ramp, RampPreset, SpeedKey, MAX_RAMP, MIN_RAMP};
pub use series::{arabic_digits, episode_title, Episode};
pub use time::{Rational, Time, TICKS_PER_SECOND};
