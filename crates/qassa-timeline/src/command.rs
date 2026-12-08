//! High-level edits, the vocabulary shared by the UI and the AI assistant.
//!
//! A [`Command`] reads the current timeline and expands into primitive
//! [`Op`]s. The [`crate::Editor`] applies them as one undoable step.

use crate::captions::{CaptionStyle, Transcript};
use crate::cuts::{keep_after_cuts, merge_ranges, AssetCuts, CutReason};
use crate::framing::Framing;
use crate::graphics::{Backdrop, Brand, Title};
use crate::model::{Clip, Id, Settings, Timeline};
use crate::ops::{EditError, EditResult, Op};
use crate::time::Time;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Start,
    End,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    /// Apply raw operations as one step.
    Ops {
        ops: Vec<Op>,
    },
    /// Cut a clip in two at `at`; the right part gets id `new_clip`.
    Split {
        clip: Id,
        at: Time,
        new_clip: Id,
    },
    /// Move one edge of a clip to `to`, revealing or hiding source media.
    Trim {
        clip: Id,
        edge: Edge,
        to: Time,
    },
    /// Move a clip, optionally to another track.
    Move {
        clip: Id,
        track: Id,
        start: Time,
    },
    /// Delete clips. With `ripple`, later clips on the same track slide left
    /// to close the gaps.
    Delete {
        clips: Vec<Id>,
        ripple: bool,
    },
    /// Keep only the given source ranges of a clip and close the gaps.
    /// This is what "remove silences" and "edit by text" produce.
    KeepRanges {
        clip: Id,
        ranges: Vec<(Time, Time)>,
        new_clip_ids: Vec<Id>,
    },
    /// Set how loud clips play: 1.0 is as recorded, 0.0 silent.
    SetVolume {
        clips: Vec<Id>,
        volume: f32,
    },
    /// Store what was said in media files, which turns captions on.
    AddCaptions {
        transcripts: Vec<(Id, Transcript)>,
    },
    /// Replace an asset's words after the user corrected them.
    EditCaptions {
        asset: Id,
        transcript: Transcript,
    },
    SetCaptionStyle {
        style: CaptionStyle,
    },
    /// Forget every transcript.
    RemoveCaptions,
    /// Store translated captions and show them (or go back to what was said
    /// with `show: false`). An empty map keeps the translations there are.
    SetTranslations {
        translations: Vec<(Id, Transcript)>,
        show: bool,
    },
    /// Take source ranges out of every clip that shows them, closing gaps.
    CutSource {
        cuts: Vec<AssetCuts>,
        reason: CutReason,
    },
    /// Change the frame's shape and how each clip fills it, as one step.
    Reframe {
        settings: Settings,
        framing: Vec<(Id, Option<Framing>)>,
    },
    /// Turn voice clean-up on or off for clips.
    /// Turns voice clean-up on or off; `voice` picks how it sounds (None keeps each clip's).
    CleanVoice {
        clips: Vec<Id>,
        clean: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        voice: Option<crate::model::VoicePreset>,
    },
    /// Remove the background behind the person in these clips, or put it back (None).
    SetBackdrop {
        clips: Vec<Id>,
        backdrop: Option<Backdrop>,
    },
    /// Take the green or blue screen out of these clips, or put it back (None).
    SetGreenScreen {
        clips: Vec<Id>,
        key: Option<crate::graphics::GreenScreen>,
    },
    /// Pick which sound track of the clips' files plays (OBS can record
    /// several) and which ears it plays in. `None` leaves that part.
    SetAudio {
        clips: Vec<Id>,
        track: Option<u32>,
        ears: Option<crate::model::Ears>,
    },
    /// Take the shake out of these clips, or leave them as filmed.
    SetSteady {
        clips: Vec<Id>,
        steady: bool,
    },
    /// Play the clips faster or slower. They keep the same part of the
    /// source, so they get shorter or longer; later clips on their tracks move
    /// to keep the same gaps.
    SetSpeed {
        clips: Vec<Id>,
        speed: f64,
    },
    /// Give a clip a speed curve (slow motion on one moment, fast elsewhere),
    /// or take it away. Same part of the file, so the clip's length changes.
    SetRamp {
        clip: Id,
        ramp: Option<crate::ramp::Ramp>,
    },
    /// Set how each of `clips` comes in from the clip before it (None: a plain cut).
    SetTransition {
        clips: Vec<Id>,
        transition: Option<crate::graphics::Transition>,
    },
    /// Colour the clips' picture; None goes back to the original colours.
    /// With `each` (one per clip), every clip gets its own look instead (Auto fix).
    SetLook {
        clips: Vec<Id>,
        look: Option<crate::graphics::Look>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        each: Vec<crate::graphics::Look>,
    },
    /// Fades, balance, bass and treble, volume over time (None: as recorded).
    SetSound {
        clips: Vec<Id>,
        sound: Option<crate::mix::Sound>,
    },
    /// Blend mode and shape mask (None: covers what is below, all of it).
    SetLayer {
        clips: Vec<Id>,
        layer: Option<crate::mix::Layer>,
    },
    /// Show an earlier or later part of the source in the same place and
    /// length (a slip edit): `by` is how far the source moves, in timeline time.
    Slip {
        clip: Id,
        by: Time,
    },
    /// Move the cut between `clip` and the clip right after it to `to`
    /// (a roll edit): one gets longer, the other shorter, nothing else moves.
    Roll {
        clip: Id,
        to: Time,
    },
    /// Make tracks' sound quieter while someone talks on the others.
    DuckTracks {
        tracks: Vec<Id>,
        duck: bool,
    },
    /// Move the part `from..to` so it starts at `at` (before it) or ends at
    /// `at` (after it), sliding what is between. Tracks: those to move, or
    /// every unlocked track when empty.
    MoveSpan {
        from: Time,
        to: Time,
        at: Time,
        #[serde(default)]
        tracks: Vec<Id>,
    },
    /// Set a clip's keyframes (None takes the motion off).
    SetMotion {
        clip: Id,
        motion: Option<crate::motion::Motion>,
    },
    /// A short push-in on numbers, questions and strong words, found from
    /// the words, on every clip that doesn't move yet.
    AutoZoom,
    /// Auto zoom with its own rhythm (a copied style): push-ins to `scale`
    /// at least `gap` seconds apart, on the words where there are words and
    /// every `gap` seconds on clips without any. [`Command::AutoZoom`] is
    /// this with 3.5 s and 1.15 on words only.
    AutoZoomEvery {
        gap: f64,
        scale: f32,
    },
    /// Turn, mirror or crop the clips' picture (None: as filmed).
    SetPicture {
        clips: Vec<Id>,
        picture: Option<crate::graphics::Picture>,
    },
    /// Picture in picture, split screen, or back to the full frame.
    Place {
        clips: Vec<Id>,
        place: crate::graphics::Place,
    },
    /// Put an emoji on the picture.
    AddSticker {
        sticker: crate::graphics::Sticker,
    },
    /// Move, resize or retime a sticker (matched by id).
    EditSticker {
        sticker: crate::graphics::Sticker,
    },
    /// Set the loop a sticker keeps doing (None: still).
    AnimateSticker {
        id: Id,
        animate: Option<crate::graphics::Animate>,
    },
    AddOverlay {
        overlay: crate::graphics::Overlay,
    },
    EditOverlay {
        overlay: crate::graphics::Overlay,
    },
    RemoveOverlay {
        id: Id,
    },
    /// Put a 3D scene (characters, objects, a place) on the picture.
    AddStage {
        stage: crate::stage::Stage,
    },
    /// Change a 3D scene (matched by id).
    EditStage {
        stage: crate::stage::Stage,
    },
    RemoveStage {
        id: Id,
    },
    RemoveSticker {
        id: Id,
    },
    /// A note at a moment of the timeline.
    AddMarker {
        marker: crate::graphics::Marker,
    },
    /// Move a marker or change its note (matched by id).
    EditMarker {
        marker: crate::graphics::Marker,
    },
    RemoveMarker {
        id: Id,
    },
    /// Put text on screen.
    AddTitle {
        title: Title,
    },
    /// Change a title's words, timing or look (matched by id).
    EditTitle {
        title: Title,
    },
    RemoveTitle {
        id: Id,
    },
    /// Set the plugins on these clips (an empty list takes them off).
    SetPlugins {
        clips: Vec<Id>,
        plugins: Vec<crate::plugin::PluginUse>,
    },
    /// Make a title or sticker (by id) follow something moving, or stop.
    Pin {
        id: Id,
        pin: Option<crate::pin::Pin>,
    },
    /// Confetti, snow, sparkles over the picture.
    AddParticles {
        particles: crate::particles::Particles,
    },
    /// Change particles (matched by id).
    EditParticles {
        particles: crate::particles::Particles,
    },
    RemoveParticles {
        id: Id,
    },
    /// Set the brand kit for this video, or take it off.
    SetBrand {
        brand: Option<Brand>,
    },
    /// Shows, moves or hides the progress bar.
    SetProgressBar {
        bar: Option<crate::graphics::ProgressBar>,
    },
}

impl Command {
    /// A short human label for the undo history.
    pub fn label(&self) -> &'static str {
        match self {
            Command::Ops { .. } => "Edit",
            Command::Split { .. } => "Split clip",
            Command::SetSound { .. } => "Sound mix",
            Command::SetLayer { layer: None, .. } => "Remove blend and mask",
            Command::SetLayer { .. } => "Blend and mask",
            Command::Slip { .. } => "Slip clip",
            Command::Roll { .. } => "Roll cut",
            Command::Trim { .. } => "Trim clip",
            Command::Move { .. } => "Move clip",
            Command::Delete { ripple: true, .. } => "Ripple delete",
            Command::Delete { .. } => "Delete",
            Command::KeepRanges { .. } => "Cut out parts",
            Command::SetVolume { .. } => "Change volume",
            Command::AddCaptions { .. } => "Add captions",
            Command::EditCaptions { .. } => "Edit captions",
            Command::SetCaptionStyle { .. } => "Caption style",
            Command::SetTranslations { .. } => "Translate captions",
            Command::RemoveCaptions => "Remove captions",
            Command::CutSource { reason: CutReason::Pauses, .. } => "Remove pauses",
            Command::CutSource { reason: CutReason::Fillers, .. } => "Remove filler words",
            Command::CutSource { reason: CutReason::Words, .. } => "Cut words",
            Command::CutSource { reason: CutReason::Takes, .. } => "Remove bad takes",
            Command::Reframe { .. } => "Reframe",
            Command::CleanVoice { .. } => "Clean voice",
            Command::SetBackdrop { backdrop: None, .. } => "Restore background",
            Command::SetBackdrop { .. } => "Remove background",
            Command::SetGreenScreen { key: None, .. } => "Put green screen back",
            Command::SetGreenScreen { .. } => "Green screen",
            Command::SetAudio { track: Some(_), .. } => "Sound track",
            Command::SetAudio { ears: Some(crate::model::Ears::Both), .. } => "Sound as recorded",
            Command::SetAudio { .. } => "Sound in both ears",
            Command::SetSteady { steady: true, .. } => "Steady",
            Command::SetSteady { .. } => "Leave shake",
            Command::SetSpeed { .. } => "Change speed",
            Command::SetRamp { ramp: Some(_), .. } => "Speed curve",
            Command::SetRamp { ramp: None, .. } => "Remove speed curve",
            Command::AddSticker { .. } => "Add sticker",
            Command::SetPicture { picture: None, .. } => "Reset picture",
            Command::SetPicture { .. } => "Crop and turn",
            Command::Place { place: crate::graphics::Place::Full, .. } => "Full frame",
            Command::Place { place: crate::graphics::Place::Corner { .. }, .. } => "Picture in picture",
            Command::Place { place: crate::graphics::Place::Split, .. } => "Split screen",
            Command::SetMotion { motion: None, .. } => "Remove motion",
            Command::SetMotion { .. } => "Motion",
            Command::AutoZoom | Command::AutoZoomEvery { .. } => "Auto zoom",
            Command::EditSticker { .. } => "Move sticker",
            Command::AnimateSticker { .. } => "Sticker motion",
            Command::RemoveSticker { .. } => "Remove sticker",
            Command::AddOverlay { .. } => "Add from library",
            Command::EditOverlay { .. } => "Edit library item",
            Command::RemoveOverlay { .. } => "Remove library item",
            Command::AddStage { .. } => "Add 3D scene",
            Command::EditStage { .. } => "Change 3D scene",
            Command::RemoveStage { .. } => "Remove 3D scene",
            Command::AddMarker { .. } => "Add marker",
            Command::EditMarker { .. } => "Edit marker",
            Command::RemoveMarker { .. } => "Remove marker",
            Command::SetTransition { transition: None, .. } => "Remove transition",
            Command::SetTransition { .. } => "Add transition",
            Command::SetLook { each, .. } if !each.is_empty() => "Auto fix",
            Command::SetLook { look: None, .. } => "Original colours",
            Command::SetLook { .. } => "Change look",
            Command::DuckTracks { .. } => "Duck music",
            Command::MoveSpan { .. } => "Move part",
            Command::AddTitle { .. } => "Add title",
            Command::EditTitle { .. } => "Edit title",
            Command::RemoveTitle { .. } => "Remove title",
            Command::SetPlugins { plugins, .. } if plugins.is_empty() => "Remove plugins",
            Command::SetPlugins { .. } => "Plugins",
            Command::Pin { pin: Some(_), .. } => "Pin to moving object",
            Command::Pin { pin: None, .. } => "Unpin",
            Command::AddParticles { .. } => "Add particles",
            Command::EditParticles { .. } => "Change particles",
            Command::RemoveParticles { .. } => "Remove particles",
            Command::SetBrand { .. } => "Brand kit",
            Command::SetProgressBar { .. } => "Progress bar",
        }
    }

    pub fn to_ops(&self, tl: &Timeline) -> EditResult<Vec<Op>> {
        match self {
            Command::Ops { ops } => Ok(ops.clone()),
            Command::Split { clip, at, new_clip } => {
                let c = get_clip(tl, clip)?;
                if *at <= c.start || *at >= c.end() {
                    return Err(EditError::Invalid(format!("split point {at} is not inside clip {clip}")));
                }
                let left = *at - c.start;
                let right = Clip {
                    id: new_clip.clone(),
                    asset: c.asset.clone(),
                    start: *at,
                    source_in: c.source_in + c.scaled(left),
                    duration: c.duration - left,
                    transition: None,
                    ..c.clone()
                };
                let (ti, _) = tl.find_clip(clip).expect("clip exists");
                Ok(vec![
                    Op::SetClipRange { clip: clip.clone(), start: c.start, source_in: c.source_in, duration: left },
                    Op::InsertClip { track: tl.tracks[ti].id.clone(), clip: right },
                ])
            }
            Command::Trim { clip, edge, to } => {
                let c = get_clip(tl, clip)?;
                let op = match edge {
                    Edge::Start => {
                        let delta = *to - c.start;
                        Op::SetClipRange { clip: clip.clone(), start: *to, source_in: c.source_in + c.scaled(delta), duration: c.duration - delta }
                    }
                    Edge::End => Op::SetClipRange { clip: clip.clone(), start: c.start, source_in: c.source_in, duration: *to - c.start },
                };
                Ok(vec![op])
            }
            Command::SetSound { clips, sound } => {
                clips.iter().map(|c| get_clip(tl, c).map(|_| Op::SetClipSound { clip: c.clone(), sound: sound.clone() })).collect()
            }
            Command::SetLayer { clips, layer } => {
                clips.iter().map(|c| get_clip(tl, c).map(|_| Op::SetClipLayer { clip: c.clone(), layer: layer.clone() })).collect()
            }
            Command::Slip { clip, by } => {
                let c = get_clip(tl, clip)?;
                let source_in = c.source_in + c.scaled(*by);
                if source_in.is_negative() {
                    return Err(EditError::Invalid("the clip already starts at the beginning of its file".into()));
                }
                Ok(vec![Op::SetClipRange { clip: clip.clone(), start: c.start, source_in, duration: c.duration }])
            }
            Command::Roll { clip, to } => roll_ops(tl, clip, *to),
            Command::Move { clip, track, start } => Ok(vec![Op::MoveClip { clip: clip.clone(), track: track.clone(), start: *start }]),
            Command::Delete { clips, ripple } => delete_ops(tl, clips, *ripple),
            Command::KeepRanges { clip, ranges, new_clip_ids } => keep_ranges_ops(tl, clip, ranges, new_clip_ids),
            Command::SetVolume { clips, volume } => {
                clips.iter().map(|c| get_clip(tl, c).map(|_| Op::SetClipVolume { clip: c.clone(), volume: *volume })).collect()
            }
            Command::AddCaptions { transcripts } => {
                let mut ops: Vec<Op> = transcripts.iter().map(|(asset, t)| Op::SetTranscript { asset: asset.clone(), transcript: Some(t.clone()) }).collect();
                if !tl.captions.enabled {
                    ops.push(Op::SetCaptionStyle { style: CaptionStyle { enabled: true, ..tl.captions.clone() } });
                }
                Ok(ops)
            }
            Command::EditCaptions { asset, transcript } => Ok(vec![Op::SetTranscript { asset: asset.clone(), transcript: Some(transcript.clone()) }]),
            Command::SetCaptionStyle { style } => Ok(vec![Op::SetCaptionStyle { style: style.clone() }]),
            Command::CutSource { cuts, .. } => cut_source_ops(tl, cuts),
            Command::Reframe { settings, framing } => {
                let mut ops = vec![Op::SetSettings { settings: settings.clone() }];
                for (clip, f) in framing {
                    get_clip(tl, clip)?;
                    ops.push(Op::SetClipFraming { clip: clip.clone(), framing: f.clone() });
                }
                Ok(ops)
            }
            Command::SetBackdrop { clips, backdrop } => {
                clips.iter().map(|c| get_clip(tl, c).map(|_| Op::SetClipBackdrop { clip: c.clone(), backdrop: backdrop.clone() })).collect()
            }
            Command::SetGreenScreen { clips, key } => {
                clips.iter().map(|c| get_clip(tl, c).map(|_| Op::SetClipGreenScreen { clip: c.clone(), key: key.clone() })).collect()
            }
            Command::SetAudio { clips, track, ears } => {
                let mut ops: Vec<Op> = Vec::new();
                for c in clips {
                    let clip = get_clip(tl, c)?;
                    let asset = tl.assets.get(&clip.asset).ok_or_else(|| EditError::UnknownAsset(clip.asset.clone()))?;
                    if ops.iter().any(|o| matches!(o, Op::SetAssetAudio { asset: a, .. } if *a == asset.id)) {
                        continue;
                    }
                    let mut audio = asset.audio;
                    if let Some(t) = track {
                        audio.track = *t;
                    }
                    if let Some(e) = ears {
                        audio.ears = *e;
                    }
                    ops.push(Op::SetAssetAudio { asset: asset.id.clone(), audio });
                }
                Ok(ops)
            }
            Command::SetSteady { clips, steady } => {
                clips.iter().map(|c| get_clip(tl, c).map(|_| Op::SetClipSteady { clip: c.clone(), steady: *steady })).collect()
            }
            Command::SetSpeed { clips, speed } => speed_ops(tl, clips, *speed),
            Command::SetRamp { clip, ramp } => ramp_ops(tl, clip, ramp),
            Command::SetPicture { clips, picture } => {
                clips.iter().map(|c| get_clip(tl, c).map(|_| Op::SetClipPicture { clip: c.clone(), picture: picture.clone() })).collect()
            }
            Command::Place { clips, place } => place_ops(tl, clips, *place),
            Command::SetMotion { clip, motion } => get_clip(tl, clip).map(|_| vec![Op::SetClipMotion { clip: clip.clone(), motion: motion.clone() }]),
            Command::AutoZoom => Ok(tl.auto_zooms().into_iter().map(|(clip, motion)| Op::SetClipMotion { clip, motion: Some(motion) }).collect()),
            Command::AutoZoomEvery { gap, scale } => {
                if !gap.is_finite() || !scale.is_finite() || *gap <= 0.0 || *scale < 1.0 {
                    return Err(EditError::Invalid("a zoom needs a gap in seconds and a scale of 1 or more".into()));
                }
                Ok(tl.auto_zooms_with(*gap, *scale, true).into_iter().map(|(clip, motion)| Op::SetClipMotion { clip, motion: Some(motion) }).collect())
            }
            Command::AddSticker { sticker } => {
                let mut stickers = tl.stickers.clone();
                stickers.push(sticker.clone());
                Ok(vec![Op::SetStickers { stickers }])
            }
            Command::EditSticker { sticker } => {
                let mut stickers = tl.stickers.clone();
                let slot = stickers.iter_mut().find(|s| s.id == sticker.id).ok_or_else(|| EditError::Invalid(format!("unknown sticker {}", sticker.id)))?;
                *slot = sticker.clone();
                Ok(vec![Op::SetStickers { stickers }])
            }
            Command::AnimateSticker { id, animate } => {
                let mut stickers = tl.stickers.clone();
                let slot = stickers.iter_mut().find(|s| &s.id == id).ok_or_else(|| EditError::Invalid(format!("unknown sticker {id}")))?;
                slot.animate = *animate;
                Ok(vec![Op::SetStickers { stickers }])
            }
            Command::AddMarker { marker } => {
                let mut markers = tl.markers.clone();
                markers.push(marker.clone());
                Ok(vec![Op::SetMarkers { markers }])
            }
            Command::EditMarker { marker } => {
                let mut markers = tl.markers.clone();
                let slot = markers.iter_mut().find(|m| m.id == marker.id).ok_or_else(|| EditError::Invalid(format!("unknown marker {}", marker.id)))?;
                *slot = marker.clone();
                Ok(vec![Op::SetMarkers { markers }])
            }
            Command::RemoveMarker { id } => {
                if !tl.markers.iter().any(|m| &m.id == id) {
                    return Err(EditError::Invalid(format!("unknown marker {id}")));
                }
                Ok(vec![Op::SetMarkers { markers: tl.markers.iter().filter(|m| &m.id != id).cloned().collect() }])
            }
            Command::AddOverlay { overlay } => {
                let mut overlays = tl.overlays.clone();
                overlays.push(overlay.clone());
                Ok(vec![Op::SetOverlays { overlays }])
            }
            Command::EditOverlay { overlay } => {
                let mut overlays = tl.overlays.clone();
                let slot =
                    overlays.iter_mut().find(|o| o.id == overlay.id).ok_or_else(|| EditError::Invalid(format!("unknown library item {}", overlay.id)))?;
                *slot = overlay.clone();
                Ok(vec![Op::SetOverlays { overlays }])
            }
            Command::RemoveOverlay { id } => {
                if !tl.overlays.iter().any(|o| &o.id == id) {
                    return Err(EditError::Invalid(format!("unknown library item {id}")));
                }
                Ok(vec![Op::SetOverlays { overlays: tl.overlays.iter().filter(|o| &o.id != id).cloned().collect() }])
            }
            Command::AddStage { stage } => {
                let mut stages = tl.stages.clone();
                stages.push(stage.clone());
                Ok(vec![Op::SetStages { stages }])
            }
            Command::EditStage { stage } => {
                let mut stages = tl.stages.clone();
                let slot = stages.iter_mut().find(|s| s.id == stage.id).ok_or_else(|| EditError::Invalid(format!("unknown 3D scene {}", stage.id)))?;
                *slot = stage.clone();
                Ok(vec![Op::SetStages { stages }])
            }
            Command::RemoveStage { id } => {
                if !tl.stages.iter().any(|s| &s.id == id) {
                    return Err(EditError::Invalid(format!("unknown 3D scene {id}")));
                }
                Ok(vec![Op::SetStages { stages: tl.stages.iter().filter(|s| &s.id != id).cloned().collect() }])
            }
            Command::RemoveSticker { id } => {
                if !tl.stickers.iter().any(|s| &s.id == id) {
                    return Err(EditError::Invalid(format!("unknown sticker {id}")));
                }
                Ok(vec![Op::SetStickers { stickers: tl.stickers.iter().filter(|s| &s.id != id).cloned().collect() }])
            }
            Command::SetTransition { clips, transition } => {
                clips.iter().map(|c| get_clip(tl, c).map(|_| Op::SetClipTransition { clip: c.clone(), transition: transition.clone() })).collect()
            }
            Command::SetLook { clips, look, each } => {
                if !each.is_empty() && each.len() != clips.len() {
                    return Err(EditError::Invalid("one look for each clip".into()));
                }
                clips
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let look = if each.is_empty() { look.clone() } else { Some(each[i].clone()) };
                        get_clip(tl, c).map(|_| Op::SetClipLook { clip: c.clone(), look })
                    })
                    .collect()
            }
            Command::CleanVoice { clips, clean, voice } => clips
                .iter()
                .map(|c| get_clip(tl, c).map(|clip| Op::SetClipVoice { clip: c.clone(), clean: *clean, voice: voice.unwrap_or(clip.voice) }))
                .collect(),
            Command::DuckTracks { tracks, duck } => tracks
                .iter()
                .map(|t| tl.track(t).map(|_| Op::SetTrackDuck { track: t.clone(), duck: *duck }).ok_or_else(|| EditError::UnknownTrack(t.clone())))
                .collect(),
            Command::MoveSpan { from, to, at, tracks } => crate::story::move_span_ops(tl, *from, *to, *at, tracks),
            Command::AddTitle { title } => {
                let mut titles = tl.titles.clone();
                titles.push(title.clone());
                Ok(vec![Op::SetTitles { titles }])
            }
            Command::EditTitle { title } => {
                let mut titles = tl.titles.clone();
                let slot = titles.iter_mut().find(|t| t.id == title.id).ok_or_else(|| EditError::Invalid(format!("unknown title {}", title.id)))?;
                *slot = title.clone();
                Ok(vec![Op::SetTitles { titles }])
            }
            Command::RemoveTitle { id } => {
                if !tl.titles.iter().any(|t| &t.id == id) {
                    return Err(EditError::Invalid(format!("unknown title {id}")));
                }
                Ok(vec![Op::SetTitles { titles: tl.titles.iter().filter(|t| &t.id != id).cloned().collect() }])
            }
            Command::SetPlugins { clips, plugins } => {
                clips.iter().map(|c| get_clip(tl, c).map(|_| Op::SetClipPlugins { clip: c.clone(), plugins: plugins.clone() })).collect()
            }
            Command::Pin { id, pin } => {
                if let Some(i) = tl.titles.iter().position(|t| &t.id == id) {
                    let mut titles = tl.titles.clone();
                    titles[i].pin = pin.clone();
                    Ok(vec![Op::SetTitles { titles }])
                } else if let Some(i) = tl.stickers.iter().position(|t| &t.id == id) {
                    let mut stickers = tl.stickers.clone();
                    stickers[i].pin = pin.clone();
                    Ok(vec![Op::SetStickers { stickers }])
                } else {
                    Err(EditError::Invalid(format!("no title or sticker {id} to pin")))
                }
            }
            Command::AddParticles { particles } => {
                let mut all = tl.particles.clone();
                all.push(particles.clone());
                Ok(vec![Op::SetParticles { particles: all }])
            }
            Command::EditParticles { particles } => {
                let mut all = tl.particles.clone();
                let slot = all.iter_mut().find(|p| p.id == particles.id).ok_or_else(|| EditError::Invalid(format!("unknown particles {}", particles.id)))?;
                *slot = particles.clone();
                Ok(vec![Op::SetParticles { particles: all }])
            }
            Command::RemoveParticles { id } => {
                if !tl.particles.iter().any(|p| &p.id == id) {
                    return Err(EditError::Invalid(format!("unknown particles {id}")));
                }
                Ok(vec![Op::SetParticles { particles: tl.particles.iter().filter(|p| &p.id != id).cloned().collect() }])
            }
            Command::SetBrand { brand } => Ok(vec![Op::SetBrand { brand: brand.clone() }]),
            Command::SetProgressBar { bar } => Ok(if *bar == tl.progress { vec![] } else { vec![Op::SetProgressBar { bar: *bar }] }),
            Command::RemoveCaptions => Ok(tl
                .transcripts
                .keys()
                .map(|a| Op::SetTranscript { asset: a.clone(), transcript: None })
                .chain(tl.translations.keys().map(|a| Op::SetTranslation { asset: a.clone(), transcript: None }))
                .collect()),
            Command::SetTranslations { translations, show } => {
                let mut ops: Vec<Op> = translations
                    .iter()
                    .filter(|(a, t)| tl.translations.get(a) != Some(t))
                    .map(|(asset, t)| Op::SetTranslation { asset: asset.clone(), transcript: Some(t.clone()) })
                    .collect();
                if *show && translations.is_empty() && tl.translations.is_empty() {
                    return Err(EditError::Invalid("there is no translation yet".into()));
                }
                let style = CaptionStyle { translated: *show, enabled: tl.captions.enabled || *show, ..tl.captions.clone() };
                if style != tl.captions {
                    ops.push(Op::SetCaptionStyle { style });
                }
                Ok(ops)
            }
        }
    }
}

/// Cuts clip by clip on a scratch copy, so each step sees the clips the
/// previous steps moved; the collected ops replay the same way in the editor.
pub(crate) fn cut_source_ops(tl: &Timeline, cuts: &[AssetCuts]) -> EditResult<Vec<Op>> {
    let mut scratch = tl.clone();
    let mut all = Vec::new();
    let targets: Vec<(Id, Vec<(Time, Time)>)> = cuts.iter().map(|c| (c.asset.clone(), merge_ranges(c.ranges.clone()))).filter(|(_, r)| !r.is_empty()).collect();
    let clip_ids: Vec<Id> = tl.tracks.iter().filter(|t| !t.locked).flat_map(|t| t.clips.iter().map(|c| c.id.clone())).collect();
    let mut n = 0usize;
    for id in clip_ids {
        let Some(clip) = scratch.clip(&id).cloned() else { continue };
        let Some((_, ranges)) = targets.iter().find(|(a, _)| *a == clip.asset) else { continue };
        let keep = keep_after_cuts(clip.source_in, clip.source_out(), ranges);
        if keep == [(clip.source_in, clip.source_out())] {
            continue;
        }
        let mut new_ids = Vec::new();
        while new_ids.len() + 1 < keep.len() {
            n += 1;
            let candidate = Id(format!("{}.{n}", clip.id));
            if scratch.find_clip(&candidate).is_none() {
                new_ids.push(candidate);
            }
        }
        let ops = keep_ranges_ops(&scratch, &clip.id, &keep, &new_ids)?;
        for op in &ops {
            op.clone().apply(&mut scratch)?;
        }
        all.extend(ops);
    }
    Ok(all)
}

/// New speed for `ids`: each changed track has its clips from the first
/// changed one onwards taken out and put back, longer or shorter and moved.
fn speed_ops(tl: &Timeline, ids: &[Id], speed: f64) -> EditResult<Vec<Op>> {
    if !speed.is_finite() || !(crate::model::MIN_SPEED..=crate::model::MAX_SPEED).contains(&speed) {
        return Err(EditError::Invalid(format!("speed goes from {} to {} times", crate::model::MIN_SPEED, crate::model::MAX_SPEED)));
    }
    if ids.iter().any(|id| tl.find_clip(id).is_some_and(|(ti, ci)| is_group(tl, &tl.tracks[ti].clips[ci]))) {
        return Err(EditError::Invalid("a group plays at its own speed: change the speed of the clips inside it".into()));
    }
    restretch_ops(tl, ids, |c| {
        (c.speed != speed || c.ramp.is_some()).then(|| {
            let source = c.scaled(c.duration);
            let mut n = Clip { speed, ramp: None, ..c.clone() };
            n.duration = n.unscaled(source);
            n
        })
    })
}

/// A speed curve for `clip` (or none: back to its plain speed), keeping the
/// same part of the file, so the clip gets longer or shorter.
fn ramp_ops(tl: &Timeline, clip: &Id, ramp: &Option<crate::ramp::Ramp>) -> EditResult<Vec<Op>> {
    if let Some(r) = ramp {
        r.validate().map_err(EditError::Invalid)?;
    }
    let c = get_clip(tl, clip)?;
    if tl.assets.get(&c.asset).is_some_and(|a| a.kind == crate::AssetKind::Image) {
        return Err(EditError::Invalid("a picture has no speed to change".into()));
    }
    if is_group(tl, c) {
        return Err(EditError::Invalid("a group plays at its own speed: change the speed of the clips inside it".into()));
    }
    let ids = [clip.clone()];
    restretch_ops(tl, &ids, |c| {
        let source = c.scaled(c.duration);
        let mut n = Clip { ramp: ramp.clone(), ..c.clone() };
        if ramp.is_some() {
            n.speed = 1.0;
        }
        n.duration = n.unscaled(source).max(Time(1));
        Some(n)
    })
}

fn is_group(tl: &Timeline, c: &Clip) -> bool {
    tl.assets.get(&c.asset).is_some_and(|a| a.group_id().is_some())
}

/// Clips in `ids` changed by `change` (None: left alone): each changed
/// track has its clips from the first changed one onwards taken out and put
/// back, longer or shorter and moved.
fn restretch_ops(tl: &Timeline, ids: &[Id], change: impl Fn(&Clip) -> Option<Clip>) -> EditResult<Vec<Op>> {
    for id in ids {
        get_clip(tl, id)?;
    }
    let mut removes = Vec::new();
    let mut inserts = Vec::new();
    for track in &tl.tracks {
        let mut clips: Vec<&Clip> = track.clips.iter().collect();
        clips.sort_by_key(|c| c.start);
        let changed: Vec<Option<Clip>> = clips.iter().map(|c| if ids.contains(&c.id) { change(c) } else { None }).collect();
        let Some(first) = changed.iter().position(Option::is_some) else { continue };
        let mut shift = Time::ZERO;
        for (c, n) in clips[first..].iter().zip(&changed[first..]) {
            let n = match n {
                Some(n) => {
                    let n = Clip { start: c.start + shift, ..n.clone() };
                    shift = shift + (n.duration - c.duration);
                    n
                }
                None => Clip { start: c.start + shift, ..(*c).clone() },
            };
            removes.push(Op::RemoveClip { clip: c.id.clone() });
            inserts.push(Op::InsertClip { track: track.id.clone(), clip: n });
        }
    }
    removes.extend(inserts);
    Ok(removes)
}

/// The clip ending at `clip`'s end and the one starting there trade length.
fn roll_ops(tl: &Timeline, clip: &Id, to: Time) -> EditResult<Vec<Op>> {
    let (ti, ci) = tl.find_clip(clip).ok_or_else(|| EditError::UnknownClip(clip.clone()))?;
    let track = &tl.tracks[ti];
    let a = &track.clips[ci];
    let b = track
        .clips
        .get(ci + 1)
        .filter(|b| b.start == a.end())
        .ok_or_else(|| EditError::Invalid("there is no clip right after this one to roll into".into()))?;
    if to <= a.start || to >= b.end() {
        return Err(EditError::Invalid("the cut has to stay inside the two clips".into()));
    }
    let delta = to - a.end();
    let b_in = b.source_in + b.scaled(delta);
    if b_in.is_negative() {
        return Err(EditError::Invalid("the next clip already starts at the beginning of its file".into()));
    }
    // Shrink first so the two never overlap in between.
    let shorten_a = Op::SetClipRange { clip: a.id.clone(), start: a.start, source_in: a.source_in, duration: to - a.start };
    let move_b = Op::SetClipRange { clip: b.id.clone(), start: to, source_in: b_in, duration: b.end() - to };
    Ok(if delta.is_negative() { vec![shorten_a, move_b] } else { vec![move_b, shorten_a] })
}

fn get_clip<'a>(tl: &'a Timeline, id: &Id) -> EditResult<&'a Clip> {
    tl.clip(id).ok_or_else(|| EditError::UnknownClip(id.clone()))
}

fn delete_ops(tl: &Timeline, clips: &[Id], ripple: bool) -> EditResult<Vec<Op>> {
    let doomed: BTreeSet<&Id> = clips.iter().collect();
    for id in &doomed {
        get_clip(tl, id)?;
    }
    let mut ops: Vec<Op> = doomed.iter().map(|id| Op::RemoveClip { clip: (*id).clone() }).collect();
    if ripple {
        for track in &tl.tracks {
            let removed: Vec<&Clip> = track.clips.iter().filter(|c| doomed.contains(&c.id)).collect();
            if removed.is_empty() {
                continue;
            }
            // Clips are sorted, so shifting in ascending order never overlaps.
            for c in track.clips.iter().filter(|c| !doomed.contains(&c.id)) {
                let shift: i64 = removed.iter().filter(|r| r.start < c.start).map(|r| r.duration.0).sum();
                if shift > 0 {
                    ops.push(Op::MoveClip { clip: c.id.clone(), track: track.id.clone(), start: c.start - Time(shift) });
                }
            }
        }
    }
    Ok(ops)
}

fn keep_ranges_ops(tl: &Timeline, clip: &Id, ranges: &[(Time, Time)], new_ids: &[Id]) -> EditResult<Vec<Op>> {
    let c = get_clip(tl, clip)?;
    let (ti, ci) = tl.find_clip(clip).expect("clip exists");
    let track = &tl.tracks[ti];
    if ranges.is_empty() {
        return delete_ops(tl, std::slice::from_ref(clip), true);
    }
    if new_ids.len() + 1 < ranges.len() {
        return Err(EditError::Invalid(format!("{} ranges need {} new clip ids, got {}", ranges.len(), ranges.len() - 1, new_ids.len())));
    }
    let mut prev_end = c.source_in;
    for &(a, b) in ranges {
        if a < prev_end || b <= a || b > c.source_out() {
            return Err(EditError::Invalid(format!("ranges must be sorted, non-empty, and inside the clip's source {}..{}", c.source_in, c.source_out())));
        }
        prev_end = b;
    }
    let kept: i64 = ranges.iter().map(|(a, b)| c.unscaled(*b - *a).0).sum();
    let removed = c.duration - Time(kept);

    let mut ops = Vec::new();
    // Slide later clips left first, so the new pieces never collide with them.
    // Ascending order is safe because every shift is the same.
    let later: Vec<&Clip> = track.clips[ci + 1..].iter().collect();
    // First the original clip becomes the first kept range.
    let (a0, b0) = ranges[0];
    ops.push(Op::SetClipRange { clip: clip.clone(), start: c.start, source_in: a0, duration: c.unscaled(b0 - a0) });
    for later_clip in &later {
        ops.push(Op::MoveClip { clip: later_clip.id.clone(), track: track.id.clone(), start: later_clip.start - removed });
    }
    let mut pos = c.start + c.unscaled(b0 - a0);
    for (i, &(a, b)) in ranges.iter().enumerate().skip(1) {
        ops.push(Op::InsertClip {
            track: track.id.clone(),
            clip: Clip {
                id: new_ids[i - 1].clone(),
                asset: c.asset.clone(),
                start: pos,
                source_in: a,
                duration: c.unscaled(b - a),
                transition: None,
                ..c.clone()
            },
        });
        pos = pos + c.unscaled(b - a);
    }
    Ok(ops)
}

/// Layouts for "picture in picture", "split screen" and "full frame".
fn place_ops(tl: &Timeline, clips: &[Id], place: crate::graphics::Place) -> EditResult<Vec<Op>> {
    use crate::graphics::{Layout, Place};
    let (fw, fh) = (tl.settings.width, tl.settings.height);
    let found: Vec<&Clip> = clips.iter().map(|c| get_clip(tl, c)).collect::<EditResult<_>>()?;
    let layouts: Vec<Option<Layout>> = match place {
        Place::Full => vec![None; found.len()],
        Place::Corner { corner, size } => found
            .iter()
            .map(|c| {
                let (w, h) = tl.assets.get(&c.asset).map_or((16, 9), |a| (a.width.max(1), a.height.max(1)));
                let turned = c.picture.as_ref().is_some_and(|p| p.rotate % 180 == 90);
                let aspect = if turned { h as f32 / w as f32 } else { w as f32 / h as f32 };
                Some(Layout::corner(corner, size, aspect, fw, fh))
            })
            .collect(),
        Place::Split => {
            if found.len() != 2 {
                return Err(EditError::Invalid("pick two clips for split screen".into()));
            }
            // Two pictures at once: on different tracks, playing together.
            let track_of = |c: &Clip| tl.tracks.iter().position(|t| t.clips.iter().any(|x| x.id == c.id));
            if track_of(found[0]) == track_of(found[1]) {
                return Err(EditError::Invalid("split screen needs one clip on top of the other".into()));
            }
            if found[0].start >= found[1].end() || found[1].start >= found[0].end() {
                return Err(EditError::Invalid("the two clips must play at the same time for split screen".into()));
            }
            let side_by_side = fw >= fh;
            // Arabic reads right to left: the first picture goes on the right.
            let first = !(side_by_side && tl.is_arabic());
            vec![Some(Layout::half(first, side_by_side)), Some(Layout::half(!first, side_by_side))]
        }
    };
    Ok(found.iter().zip(layouts).map(|(c, layout)| Op::SetClipLayout { clip: c.id.clone(), layout }).collect())
}
