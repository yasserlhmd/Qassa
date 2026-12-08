//! Primitive edit operations.
//!
//! Every change to a [`Timeline`] is an [`Op`]. Applying an op validates it,
//! changes the document, and returns the op that exactly reverses it. Higher
//! level edits ([`crate::Command`]) expand into lists of ops, and
//! [`crate::Editor`] applies those lists atomically with undo and redo.

use crate::captions::{CaptionStyle, Transcript};
use crate::framing::Framing;
use crate::graphics::{Backdrop, Brand, Title};
use crate::model::{Asset, AssetKind, Clip, Id, Settings, Timeline, Track, TrackKind};
use crate::time::Time;
use serde::{Deserialize, Serialize};
use thiserror::Error;

// A clip is a few hundred bytes; ops are made a handful at a time, so
// boxing them would only make every call site noisier.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Op {
    AddAsset {
        asset: Asset,
    },
    RemoveAsset {
        asset: Id,
    },
    AddTrack {
        index: usize,
        track: Track,
    },
    RemoveTrack {
        track: Id,
    },
    SetTrackProps {
        track: Id,
        name: String,
        muted: bool,
        hidden: bool,
        locked: bool,
    },
    InsertClip {
        track: Id,
        clip: Clip,
    },
    RemoveClip {
        clip: Id,
    },
    /// Move a clip to `track` at `start`, keeping its source range.
    MoveClip {
        clip: Id,
        track: Id,
        start: Time,
    },
    /// Change which part of the source a clip shows and where it sits.
    SetClipRange {
        clip: Id,
        start: Time,
        source_in: Time,
        duration: Time,
    },
    SetClipVolume {
        clip: Id,
        volume: f32,
    },
    SetSettings {
        settings: Settings,
    },
    /// Set or clear what was said in an asset.
    SetTranscript {
        asset: Id,
        transcript: Option<Transcript>,
    },
    SetTranslation {
        asset: Id,
        transcript: Option<Transcript>,
    },
    SetCaptionStyle {
        style: CaptionStyle,
    },
    SetClipFraming {
        clip: Id,
        framing: Option<Framing>,
    },
    SetClipVoice {
        clip: Id,
        clean: bool,
        #[serde(default)]
        voice: crate::model::VoicePreset,
    },
    SetClipBackdrop {
        clip: Id,
        backdrop: Option<Backdrop>,
    },
    SetClipLook {
        clip: Id,
        look: Option<crate::graphics::Look>,
    },
    SetClipGreenScreen {
        clip: Id,
        key: Option<crate::graphics::GreenScreen>,
    },
    SetClipSteady {
        clip: Id,
        steady: bool,
    },
    /// Which sound track of the file plays, and in which ears.
    SetAssetAudio {
        asset: Id,
        audio: crate::model::AudioSetup,
    },
    SetClipMotion {
        clip: Id,
        motion: Option<crate::motion::Motion>,
    },
    SetClipPicture {
        clip: Id,
        picture: Option<crate::graphics::Picture>,
    },
    SetClipLayout {
        clip: Id,
        layout: Option<crate::graphics::Layout>,
    },
    SetClipSound {
        clip: Id,
        sound: Option<crate::mix::Sound>,
    },
    SetClipLayer {
        clip: Id,
        layer: Option<crate::mix::Layer>,
    },
    SetClipTransition {
        clip: Id,
        transition: Option<crate::graphics::Transition>,
    },
    SetTrackDuck {
        track: Id,
        duck: bool,
    },
    /// Replace every title (kept in time order).
    SetTitles {
        titles: Vec<Title>,
    },
    /// Replace every sticker (kept in time order).
    SetParticles {
        particles: Vec<crate::particles::Particles>,
    },
    SetClipPlugins {
        clip: Id,
        plugins: Vec<crate::plugin::PluginUse>,
    },
    /// Put in, change or (None) take out a group's clips.
    SetGroup {
        id: Id,
        group: Option<crate::group::Group>,
    },
    SetStickers {
        stickers: Vec<crate::graphics::Sticker>,
    },
    SetOverlays {
        overlays: Vec<crate::graphics::Overlay>,
    },
    SetMarkers {
        markers: Vec<crate::graphics::Marker>,
    },
    SetStages {
        stages: Vec<crate::stage::Stage>,
    },
    SetBrand {
        brand: Option<Brand>,
    },
    SetProgressBar {
        bar: Option<crate::graphics::ProgressBar>,
    },
    /// Marks a file as made with AI (or takes the mark off with None).
    SetAiMade {
        asset: Id,
        mark: Option<crate::model::AiMade>,
    },
    /// Records where a file found online came from (or takes it off with None).
    SetCredit {
        asset: Id,
        credit: Option<crate::model::Credit>,
    },
}

#[derive(Clone, Debug, PartialEq, Error)]
pub enum EditError {
    #[error("unknown asset {0}")]
    UnknownAsset(Id),
    #[error("asset {0} already exists")]
    DuplicateAsset(Id),
    #[error("asset {0} is still used by clip {1}")]
    AssetInUse(Id, Id),
    #[error("unknown track {0}")]
    UnknownTrack(Id),
    #[error("track {0} already exists")]
    DuplicateTrack(Id),
    #[error("track {0} is locked")]
    TrackLocked(Id),
    #[error("track index {0} is out of range")]
    BadTrackIndex(usize),
    #[error("unknown clip {0}")]
    UnknownClip(Id),
    #[error("clip {0} already exists")]
    DuplicateClip(Id),
    #[error("clip {clip} would overlap clip {other} on track {track}")]
    Overlap { clip: Id, other: Id, track: Id },
    #[error("clip {0} must have a positive duration")]
    EmptyClip(Id),
    #[error("clip {0} cannot start before zero")]
    NegativeTime(Id),
    #[error("clip {0} reaches past the end of its media")]
    BeyondMedia(Id),
    #[error("a {asset:?} asset cannot go on a {track:?} track")]
    WrongTrackKind { asset: AssetKind, track: TrackKind },
    #[error("volume must be between 0 and 4, got {0}")]
    BadVolume(f32),
    #[error("invalid settings: {0}")]
    BadSettings(&'static str),
    #[error("{0}")]
    Invalid(String),
}

pub type EditResult<T> = Result<T, EditError>;

impl Op {
    /// Applies the op and returns its inverse. On error the timeline is unchanged.
    pub fn apply(self, tl: &mut Timeline) -> EditResult<Op> {
        match self {
            Op::AddAsset { asset } => {
                if tl.assets.contains_key(&asset.id) {
                    return Err(EditError::DuplicateAsset(asset.id));
                }
                let id = asset.id.clone();
                tl.assets.insert(id.clone(), asset);
                Ok(Op::RemoveAsset { asset: id })
            }
            Op::RemoveAsset { asset } => {
                if let Some(c) = tl.tracks.iter().chain(tl.groups.values().flat_map(|g| &g.tracks)).flat_map(|t| &t.clips).find(|c| c.asset == asset) {
                    return Err(EditError::AssetInUse(asset, c.id.clone()));
                }
                let removed = tl.assets.remove(&asset).ok_or(EditError::UnknownAsset(asset))?;
                Ok(Op::AddAsset { asset: removed })
            }
            Op::AddTrack { index, track } => {
                if index > tl.tracks.len() {
                    return Err(EditError::BadTrackIndex(index));
                }
                if tl.track(&track.id).is_some() {
                    return Err(EditError::DuplicateTrack(track.id));
                }
                validate_track(tl, &track)?;
                let id = track.id.clone();
                tl.tracks.insert(index, track);
                Ok(Op::RemoveTrack { track: id })
            }
            Op::RemoveTrack { track } => {
                let index = tl.track_index(&track).ok_or(EditError::UnknownTrack(track))?;
                let removed = tl.tracks.remove(index);
                Ok(Op::AddTrack { index, track: removed })
            }
            Op::SetTrackProps { track, name, muted, hidden, locked } => {
                let index = tl.track_index(&track).ok_or_else(|| EditError::UnknownTrack(track.clone()))?;
                let t = &mut tl.tracks[index];
                let inverse = Op::SetTrackProps {
                    track,
                    name: std::mem::replace(&mut t.name, name),
                    muted: std::mem::replace(&mut t.muted, muted),
                    hidden: std::mem::replace(&mut t.hidden, hidden),
                    locked: std::mem::replace(&mut t.locked, locked),
                };
                Ok(inverse)
            }
            Op::InsertClip { track, clip } => {
                if tl.find_clip(&clip.id).is_some() {
                    return Err(EditError::DuplicateClip(clip.id));
                }
                let ti = tl.track_index(&track).ok_or_else(|| EditError::UnknownTrack(track.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                validate_clip(tl, &tl.tracks[ti], &clip, None)?;
                let id = clip.id.clone();
                insert_sorted(&mut tl.tracks[ti], clip);
                Ok(Op::RemoveClip { clip: id })
            }
            Op::RemoveClip { clip } => {
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let removed = tl.tracks[ti].clips.remove(ci);
                Ok(Op::InsertClip { track: tl.tracks[ti].id.clone(), clip: removed })
            }
            Op::MoveClip { clip, track, start } => {
                let (from_ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                let to_ti = tl.track_index(&track).ok_or_else(|| EditError::UnknownTrack(track.clone()))?;
                check_unlocked(&tl.tracks[from_ti])?;
                check_unlocked(&tl.tracks[to_ti])?;
                let mut moved = tl.tracks[from_ti].clips[ci].clone();
                let old_start = moved.start;
                moved.start = start;
                validate_clip(tl, &tl.tracks[to_ti], &moved, Some(&clip))?;
                tl.tracks[from_ti].clips.remove(ci);
                insert_sorted(&mut tl.tracks[to_ti], moved);
                Ok(Op::MoveClip { clip, track: tl.tracks[from_ti].id.clone(), start: old_start })
            }
            Op::SetClipRange { clip, start, source_in, duration } => {
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = tl.tracks[ti].clips[ci].clone();
                let mut changed = old.clone();
                changed.start = start;
                changed.source_in = source_in;
                changed.duration = duration;
                validate_clip(tl, &tl.tracks[ti], &changed, Some(&clip))?;
                tl.tracks[ti].clips.remove(ci);
                insert_sorted(&mut tl.tracks[ti], changed);
                Ok(Op::SetClipRange { clip, start: old.start, source_in: old.source_in, duration: old.duration })
            }
            Op::SetClipVolume { clip, volume } => {
                if !(0.0..=4.0).contains(&volume) || volume.is_nan() {
                    return Err(EditError::BadVolume(volume));
                }
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].volume, volume);
                Ok(Op::SetClipVolume { clip, volume: old })
            }
            Op::SetClipFraming { clip, framing } => {
                if framing.as_ref().is_some_and(|f| !f.is_valid()) {
                    return Err(EditError::Invalid("focus points must be inside the picture and in time order".into()));
                }
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].framing, framing);
                Ok(Op::SetClipFraming { clip, framing: old })
            }
            Op::SetClipVoice { clip, clean, voice } => {
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let c = &mut tl.tracks[ti].clips[ci];
                let old = std::mem::replace(&mut c.clean_voice, clean);
                let old_voice = std::mem::replace(&mut c.voice, voice);
                Ok(Op::SetClipVoice { clip, clean: old, voice: old_voice })
            }
            Op::SetClipBackdrop { clip, backdrop } => {
                if let Some(b) = &backdrop {
                    b.validate().map_err(EditError::Invalid)?;
                }
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].backdrop, backdrop);
                Ok(Op::SetClipBackdrop { clip, backdrop: old })
            }
            Op::SetClipGreenScreen { clip, key } => {
                if let Some(k) = &key {
                    k.validate().map_err(EditError::Invalid)?;
                }
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].green_screen, key);
                Ok(Op::SetClipGreenScreen { clip, key: old })
            }
            Op::SetClipSteady { clip, steady } => {
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].steady, steady);
                Ok(Op::SetClipSteady { clip, steady: old })
            }
            Op::SetAssetAudio { asset, audio } => {
                let a = tl.assets.get_mut(&asset).ok_or_else(|| EditError::UnknownAsset(asset.clone()))?;
                if a.audio.tracks > 1 && audio.track >= a.audio.tracks {
                    return Err(EditError::Invalid("that sound track is not in the file".into()));
                }
                let old = std::mem::replace(&mut a.audio, audio);
                Ok(Op::SetAssetAudio { asset, audio: old })
            }
            Op::SetClipLook { clip, look } => {
                if let Some(l) = &look {
                    l.validate().map_err(EditError::Invalid)?;
                }
                let look = look.filter(|l| !l.is_plain());
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].look, look);
                Ok(Op::SetClipLook { clip, look: old })
            }
            Op::SetClipMotion { clip, motion } => {
                if let Some(m) = &motion {
                    m.validate().map_err(EditError::Invalid)?;
                }
                let motion = motion.filter(|m| !m.is_still());
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].motion, motion);
                Ok(Op::SetClipMotion { clip, motion: old })
            }
            Op::SetClipPicture { clip, picture } => {
                if let Some(p) = &picture {
                    p.validate().map_err(EditError::Invalid)?;
                }
                let picture = picture.filter(|p| !p.is_plain());
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].picture, picture);
                Ok(Op::SetClipPicture { clip, picture: old })
            }
            Op::SetClipLayout { clip, layout } => {
                if let Some(l) = &layout {
                    l.validate().map_err(EditError::Invalid)?;
                }
                let layout = layout.filter(|l| !l.is_full());
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                if layout.is_some() && tl.tracks[ti].kind != crate::model::TrackKind::Video {
                    return Err(EditError::Invalid("only pictures can be placed in a box".into()));
                }
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].layout, layout);
                Ok(Op::SetClipLayout { clip, layout: old })
            }
            Op::SetClipSound { clip, sound } => {
                if let Some(s) = &sound {
                    s.validate().map_err(EditError::Invalid)?;
                }
                let sound = sound.filter(|s| !s.is_plain());
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].sound, sound);
                Ok(Op::SetClipSound { clip, sound: old })
            }
            Op::SetClipLayer { clip, layer } => {
                if let Some(l) = &layer {
                    l.validate().map_err(EditError::Invalid)?;
                }
                let layer = layer.filter(|l| !l.is_plain());
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                if layer.is_some() && tl.tracks[ti].kind != crate::model::TrackKind::Video {
                    return Err(EditError::Invalid("only pictures can be blended or masked".into()));
                }
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].layer, layer);
                Ok(Op::SetClipLayer { clip, layer: old })
            }
            Op::SetClipTransition { clip, transition } => {
                if let Some(x) = &transition {
                    x.validate().map_err(EditError::Invalid)?;
                }
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].transition, transition);
                Ok(Op::SetClipTransition { clip, transition: old })
            }
            Op::SetTrackDuck { track, duck } => {
                let ti = tl.track_index(&track).ok_or_else(|| EditError::UnknownTrack(track.clone()))?;
                let old = std::mem::replace(&mut tl.tracks[ti].duck, duck);
                Ok(Op::SetTrackDuck { track, duck: old })
            }
            Op::SetSettings { settings } => {
                if settings.width == 0 || settings.height == 0 {
                    return Err(EditError::BadSettings("width and height must be positive"));
                }
                if settings.width % 2 != 0 || settings.height % 2 != 0 {
                    return Err(EditError::BadSettings("width and height must be even for video encoders"));
                }
                if settings.fps.num <= 0 || settings.fps.den <= 0 {
                    return Err(EditError::BadSettings("frame rate must be positive"));
                }
                if settings.sample_rate == 0 {
                    return Err(EditError::BadSettings("sample rate must be positive"));
                }
                let old = std::mem::replace(&mut tl.settings, settings);
                Ok(Op::SetSettings { settings: old })
            }
            Op::SetTranscript { asset, transcript } => {
                if !tl.assets.contains_key(&asset) {
                    return Err(EditError::UnknownAsset(asset));
                }
                let old = match transcript {
                    Some(t) => {
                        t.validate().map_err(EditError::Invalid)?;
                        tl.transcripts.insert(asset.clone(), t)
                    }
                    None => tl.transcripts.remove(&asset),
                };
                Ok(Op::SetTranscript { asset, transcript: old })
            }
            Op::SetTranslation { asset, transcript } => {
                if !tl.assets.contains_key(&asset) {
                    return Err(EditError::UnknownAsset(asset));
                }
                let old = match transcript {
                    Some(t) => {
                        t.validate().map_err(EditError::Invalid)?;
                        tl.translations.insert(asset.clone(), t)
                    }
                    None => tl.translations.remove(&asset),
                };
                Ok(Op::SetTranslation { asset, transcript: old })
            }
            Op::SetCaptionStyle { style } => {
                style.validate().map_err(EditError::Invalid)?;
                let old = std::mem::replace(&mut tl.captions, style);
                Ok(Op::SetCaptionStyle { style: old })
            }
            Op::SetTitles { mut titles } => {
                for (i, t) in titles.iter().enumerate() {
                    t.validate().map_err(EditError::Invalid)?;
                    if titles[..i].iter().any(|o| o.id == t.id) {
                        return Err(EditError::Invalid(format!("two titles share the id {}", t.id)));
                    }
                }
                titles.sort_by_key(|t| t.start);
                let old = std::mem::replace(&mut tl.titles, titles);
                Ok(Op::SetTitles { titles: old })
            }
            Op::SetMarkers { mut markers } => {
                for (i, m) in markers.iter().enumerate() {
                    if m.at.is_negative() || m.label.chars().count() > 200 {
                        return Err(EditError::Invalid("a marker is before the start or its note is too long".into()));
                    }
                    if markers[..i].iter().any(|o| o.id == m.id) {
                        return Err(EditError::Invalid(format!("two markers share the id {}", m.id)));
                    }
                }
                markers.sort_by_key(|m| m.at);
                let old = std::mem::replace(&mut tl.markers, markers);
                Ok(Op::SetMarkers { markers: old })
            }
            Op::SetClipPlugins { clip, plugins } => {
                crate::plugin::validate_plugins(&plugins).map_err(EditError::Invalid)?;
                let (ti, ci) = tl.find_clip(&clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
                check_unlocked(&tl.tracks[ti])?;
                let old = std::mem::replace(&mut tl.tracks[ti].clips[ci].plugins, plugins);
                Ok(Op::SetClipPlugins { clip, plugins: old })
            }
            Op::SetGroup { id, group } => {
                if let Some(g) = &group {
                    g.validate().map_err(EditError::Invalid)?;
                }
                let old = match group {
                    Some(g) => tl.groups.insert(id.clone(), g),
                    None => tl.groups.remove(&id),
                };
                Ok(Op::SetGroup { id, group: old })
            }
            Op::SetParticles { mut particles } => {
                for (i, p) in particles.iter().enumerate() {
                    p.validate().map_err(EditError::Invalid)?;
                    if particles[..i].iter().any(|o| o.id == p.id) {
                        return Err(EditError::Invalid(format!("two particle effects share the id {}", p.id)));
                    }
                }
                particles.sort_by_key(|p| p.start);
                let old = std::mem::replace(&mut tl.particles, particles);
                Ok(Op::SetParticles { particles: old })
            }
            Op::SetStickers { mut stickers } => {
                for (i, s) in stickers.iter().enumerate() {
                    s.validate().map_err(EditError::Invalid)?;
                    if stickers[..i].iter().any(|o| o.id == s.id) {
                        return Err(EditError::Invalid(format!("two stickers share the id {}", s.id)));
                    }
                }
                stickers.sort_by_key(|s| s.start);
                let old = std::mem::replace(&mut tl.stickers, stickers);
                Ok(Op::SetStickers { stickers: old })
            }
            Op::SetOverlays { mut overlays } => {
                for (i, o) in overlays.iter().enumerate() {
                    o.validate().map_err(EditError::Invalid)?;
                    if overlays[..i].iter().any(|x| x.id == o.id) {
                        return Err(EditError::Invalid(format!("two library items share the id {}", o.id)));
                    }
                }
                overlays.sort_by_key(|o| o.start);
                let old = std::mem::replace(&mut tl.overlays, overlays);
                Ok(Op::SetOverlays { overlays: old })
            }
            Op::SetStages { mut stages } => {
                for (i, st) in stages.iter().enumerate() {
                    st.validate().map_err(EditError::Invalid)?;
                    if stages[..i].iter().any(|x| x.id == st.id) {
                        return Err(EditError::Invalid(format!("two 3D scenes share the id {}", st.id)));
                    }
                }
                stages.sort_by_key(|s| s.start);
                let old = std::mem::replace(&mut tl.stages, stages);
                Ok(Op::SetStages { stages: old })
            }
            Op::SetBrand { brand } => {
                if let Some(b) = &brand {
                    b.validate().map_err(EditError::Invalid)?;
                }
                let old = std::mem::replace(&mut tl.brand, brand);
                Ok(Op::SetBrand { brand: old })
            }
            Op::SetProgressBar { bar } => {
                let old = std::mem::replace(&mut tl.progress, bar);
                Ok(Op::SetProgressBar { bar: old })
            }
            Op::SetAiMade { asset, mark } => {
                if !tl.assets.contains_key(&asset) {
                    return Err(EditError::UnknownAsset(asset));
                }
                let old = match mark {
                    Some(m) => tl.ai_made.insert(asset.clone(), m),
                    None => tl.ai_made.remove(&asset),
                };
                Ok(Op::SetAiMade { asset, mark: old })
            }
            Op::SetCredit { asset, credit } => {
                if !tl.assets.contains_key(&asset) {
                    return Err(EditError::UnknownAsset(asset));
                }
                let old = match credit {
                    Some(c) => tl.credits.insert(asset.clone(), c),
                    None => tl.credits.remove(&asset),
                };
                Ok(Op::SetCredit { asset, credit: old })
            }
        }
    }
}

fn check_unlocked(track: &Track) -> EditResult<()> {
    if track.locked {
        Err(EditError::TrackLocked(track.id.clone()))
    } else {
        Ok(())
    }
}

fn validate_track(tl: &Timeline, track: &Track) -> EditResult<()> {
    for (i, clip) in track.clips.iter().enumerate() {
        validate_clip_alone(tl, track, clip)?;
        if let Some(next) = track.clips.get(i + 1) {
            if next.start < clip.end() {
                return Err(EditError::Overlap { clip: next.id.clone(), other: clip.id.clone(), track: track.id.clone() });
            }
        }
        if tl.find_clip(&clip.id).is_some() {
            return Err(EditError::DuplicateClip(clip.id.clone()));
        }
    }
    Ok(())
}

fn validate_clip_alone(tl: &Timeline, track: &Track, clip: &Clip) -> EditResult<()> {
    let asset = tl.assets.get(&clip.asset).ok_or_else(|| EditError::UnknownAsset(clip.asset.clone()))?;
    let fits = match (asset.kind, track.kind) {
        (AssetKind::Video | AssetKind::Image, TrackKind::Video) => true,
        (AssetKind::Audio, TrackKind::Audio) => true,
        (AssetKind::Video, TrackKind::Audio) => asset.has_audio,
        _ => false,
    };
    if !fits {
        return Err(EditError::WrongTrackKind { asset: asset.kind, track: track.kind });
    }
    if clip.duration <= Time::ZERO {
        return Err(EditError::EmptyClip(clip.id.clone()));
    }
    if clip.start.is_negative() || clip.source_in.is_negative() {
        return Err(EditError::NegativeTime(clip.id.clone()));
    }
    if asset.is_bounded() && clip.source_out() > asset.duration {
        return Err(EditError::BeyondMedia(clip.id.clone()));
    }
    if !(0.0..=4.0).contains(&clip.volume) {
        return Err(EditError::BadVolume(clip.volume));
    }
    Ok(())
}

/// Validates `clip` for placement on `track`, ignoring the clip `ignore`
/// (the clip's own old position when it is being moved or resized).
fn validate_clip(tl: &Timeline, track: &Track, clip: &Clip, ignore: Option<&Id>) -> EditResult<()> {
    validate_clip_alone(tl, track, clip)?;
    for other in &track.clips {
        if Some(&other.id) == ignore {
            continue;
        }
        if clip.start < other.end() && other.start < clip.end() {
            return Err(EditError::Overlap { clip: clip.id.clone(), other: other.id.clone(), track: track.id.clone() });
        }
    }
    Ok(())
}

fn insert_sorted(track: &mut Track, clip: Clip) {
    let at = track.clips.partition_point(|c| c.start <= clip.start);
    track.clips.insert(at, clip);
}
