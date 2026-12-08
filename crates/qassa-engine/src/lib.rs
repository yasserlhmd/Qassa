//! # qassa-engine
//!
//! Owns an open project: the [`Editor`] with its undo history, the media
//! decoders, and the preview compositor. Front ends (the Tauri desktop app,
//! later the web and mobile apps, the AI assistant, tests) talk only to
//! [`Engine`].

pub mod animate;
mod audio;
mod backdrop;
pub mod beats;
pub mod cameras;
mod captions;
pub mod colour;
pub mod cover;
pub mod device;
pub mod drawing;
mod effects;
mod export;
pub mod faces;
pub mod fonts;
mod key;
pub mod loudness;
pub mod lut;
mod nest;
mod outputs;
pub mod overlays;
pub mod palette;
mod particles;
pub mod proxy;
pub mod stages;
pub mod steady;
pub mod stickers;
pub mod track;
pub mod voice;

pub use audio::{to_samples, AudioMixer, DUCK_GAIN, MUSIC_VOLUME};
pub use captions::CaptionPainter;
pub use export::{export, export_to_size, least_megabytes, part_path, resized, size_plan, ExportError, ExportOptions, SizePlan};
pub use outputs::{export_audio, export_gif, export_still, png as export_png};
use qassa_media::{fit, MediaError, RgbaFrame, VideoDecoder};
use qassa_timeline::{cover_crop, Asset, AssetKind, Brand, Clip, Command, EditError, Editor, Id, Op, Time, Timeline, Track, TrackKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error("could not read or write {path}: {message}")]
    File { path: String, message: String },
    #[error("{0} is not a Qassa project or is damaged: {1}")]
    BadProject(String, String),
    #[error("{0}")]
    Invalid(String),
    #[error("stopped")]
    Cancelled,
    /// The project was written by a newer Qassa; saving it here could lose
    /// what this version doesn't know (such as an AI mark).
    #[error("This project was made with a newer version of Qassa. Update Qassa to change it.")]
    NewerFormat,
}

pub type EngineResult<T> = Result<T, EngineError>;

/// How long a still image lasts when first placed on the timeline.
pub const DEFAULT_IMAGE_DURATION: Time = Time(5 * qassa_timeline::TICKS_PER_SECOND);

pub struct Engine {
    editor: Editor,
    renderer: Renderer,
    next_id: u64,
    /// Where the project was last saved or opened from.
    path: Option<PathBuf>,
    /// Editor revision at the last save; differs from the current one when
    /// there are unsaved changes.
    saved_revision: u64,
}

impl Default for Engine {
    fn default() -> Engine {
        Engine::new(Timeline::default())
    }
}

impl Engine {
    pub fn new(timeline: Timeline) -> Engine {
        Engine { editor: Editor::new(timeline), renderer: Renderer::for_preview(), next_id: 1, path: None, saved_revision: 0 }
    }

    /// Opens a saved project. Undo history starts fresh.
    pub fn open(path: impl AsRef<Path>) -> EngineResult<Engine> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|e| file_error(path, e))?;
        let timeline = Timeline::from_json(&text).map_err(|e| EngineError::BadProject(path.display().to_string(), e.to_string()))?;
        let mut engine = Engine::new(timeline);
        engine.path = Some(path.to_owned());
        Ok(engine)
    }

    /// Writes the project to `path` and remembers it as the project file.
    /// Writes to a temporary file first, so a crash never leaves half a project.
    pub fn save_as(&mut self, path: impl AsRef<Path>) -> EngineResult<()> {
        let path = path.as_ref();
        self.can_save()?;
        write_atomically(path, &self.timeline().to_json())?;
        self.path = Some(path.to_owned());
        self.saved_revision = self.editor.revision();
        Ok(())
    }

    /// Writes a copy elsewhere (an autosave) without changing the project file.
    pub fn save_copy(&self, path: impl AsRef<Path>) -> EngineResult<()> {
        self.can_save()?;
        write_atomically(path.as_ref(), &self.timeline().to_json())
    }

    /// A project from a newer Qassa is read-only here.
    pub fn read_only(&self) -> bool {
        self.timeline().newer_format()
    }

    fn can_save(&self) -> EngineResult<()> {
        if self.read_only() {
            return Err(EngineError::NewerFormat);
        }
        Ok(())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// True when there are changes since the last save (or since opening).
    pub fn is_dirty(&self) -> bool {
        self.editor.revision() != self.saved_revision
    }

    /// Asset files that no longer exist on disk.
    pub fn missing_media(&self) -> Vec<String> {
        self.timeline().assets.values().filter(|a| a.group_id().is_none() && !Path::new(&a.path).exists()).map(|a| a.path.clone()).collect()
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn timeline(&self) -> &Timeline {
        self.editor.timeline()
    }

    /// A fresh id that no object in the project uses yet.
    pub fn new_id(&mut self, prefix: &str) -> Id {
        loop {
            let id = Id(format!("{prefix}{}", self.next_id));
            self.next_id += 1;
            let tl = self.timeline();
            let taken = tl.assets.contains_key(&id) || tl.track(&id).is_some() || tl.find_clip(&id).is_some();
            if !taken {
                return id;
            }
        }
    }

    pub fn execute(&mut self, command: &Command) -> EngineResult<()> {
        Ok(self.editor.execute(command)?)
    }

    pub fn undo(&mut self) -> bool {
        self.editor.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.editor.redo()
    }

    /// Imports files and appends each one to the end of the matching main
    /// track, creating "Video 1" / "Audio 1" tracks when needed. One undo step.
    /// In an episode of a series, new videos and pictures get the series'
    /// look and go before its ending, which stays last.
    pub fn import(&mut self, paths: &[impl AsRef<Path>]) -> EngineResult<Vec<Id>> {
        self.import_with(paths, &|_| Vec::new())
    }

    /// [`Engine::import`], with `more(asset)` adding ops of its own for each
    /// new asset (an AI mark for a file made with AI) in the same undo step.
    pub fn import_with(&mut self, paths: &[impl AsRef<Path>], more: &dyn Fn(&Asset) -> Vec<Op>) -> EngineResult<Vec<Id>> {
        let mut ops = Vec::new();
        let mut extra = Vec::new();
        let mut clip_ids = Vec::new();
        let mut video_track = self.first_track(TrackKind::Video);
        let mut audio_track = self.first_track(TrackKind::Audio);
        let episode = self.timeline().episode.clone();
        let ending = match (&episode, &video_track) {
            (Some(e), Some(t)) => e.ending_clip(self.timeline(), t),
            _ => None,
        };
        let mut video_end = match &ending {
            Some((start, _, _)) => *start,
            None => video_track.as_ref().and_then(|t| self.timeline().track(t)).map(Track::end).unwrap_or(Time::ZERO),
        };
        let first_video_end = video_end;
        let look = episode.as_ref().and_then(|e| e.look.clone()).filter(|l| !l.is_plain());
        let mut audio_end = audio_track.as_ref().and_then(|t| self.timeline().track(t)).map(Track::end).unwrap_or(Time::ZERO);

        for path in paths {
            let asset_id = self.new_id("asset");
            let asset = qassa_media::asset_from_file(asset_id.clone(), path)?;
            let (track_id, end, duration) = match asset.kind {
                AssetKind::Video | AssetKind::Image => {
                    if video_track.is_none() {
                        let id = self.new_id("track");
                        let mut t = Track::new(id.clone(), TrackKind::Video);
                        t.name = "Video 1".into();
                        ops.push(Op::AddTrack { index: 0, track: t });
                        video_track = Some(id);
                    }
                    let d = if asset.kind == AssetKind::Image { DEFAULT_IMAGE_DURATION } else { asset.duration };
                    (video_track.clone().unwrap(), &mut video_end, d)
                }
                AssetKind::Audio => {
                    if audio_track.is_none() {
                        let id = self.new_id("track");
                        let mut t = Track::new(id.clone(), TrackKind::Audio);
                        t.name = "Audio 1".into();
                        let index = self.timeline().tracks.len() + ops.iter().filter(|o| matches!(o, Op::AddTrack { .. })).count();
                        ops.push(Op::AddTrack { index, track: t });
                        audio_track = Some(id);
                    }
                    (audio_track.clone().unwrap(), &mut audio_end, asset.duration)
                }
            };
            let clip_id = self.new_id("clip");
            let mut clip = Clip::new(clip_id.clone(), asset_id, *end, Time::ZERO, duration);
            if asset.kind != AssetKind::Audio {
                clip.look = look.clone();
            }
            *end = *end + duration;
            extra.extend(more(&asset));
            ops.push(Op::AddAsset { asset });
            ops.push(Op::InsertClip { track: track_id, clip });
            clip_ids.push(clip_id);
        }
        // The series' ending moves after the new clips (first, so they fit).
        if let (Some((_, outro, length)), Some(track)) = (&ending, &video_track) {
            if video_end > first_video_end {
                ops.insert(0, Op::MoveClip { clip: outro.clone(), track: track.clone(), start: video_end });
                video_end = video_end + *length;
            }
        }
        let card = episode.as_ref().and_then(|e| e.ending_card(self.timeline(), video_end.max(audio_end)));
        // Assets must exist before the clips that use them.
        ops.sort_by_key(|op| match op {
            Op::AddAsset { .. } => 0,
            Op::AddTrack { .. } => 1,
            _ => 2,
        });
        ops.extend(card);
        ops.extend(extra);
        self.editor.apply("Import", ops)?;
        Ok(clip_ids)
    }

    /// Puts a music file under the whole video on its own "Music" track,
    /// quieter while someone talks. Music added this way before (from
    /// `qassa-music`, file names starting `qassa-music-`) is replaced, so
    /// trying another mood is one step and one undo.
    pub fn add_music(&mut self, path: impl AsRef<Path>) -> EngineResult<Id> {
        let tl = self.timeline().clone();
        let (ops, clip_id) = self.music_ops(&tl, path.as_ref())?;
        self.editor.apply("Add music", ops)?;
        Ok(clip_id)
    }

    /// The ops of [`Engine::add_music`] on `tl` (the project, or a copy that
    /// other edits of the same step changed first), and the new clip's id.
    pub fn music_ops(&mut self, tl: &Timeline, path: &Path) -> EngineResult<(Vec<Op>, Id)> {
        let asset_id = self.new_id("asset");
        let asset = qassa_media::asset_from_file(asset_id.clone(), path)?;
        let ours = |c: &Clip| tl.assets.get(&c.asset).is_some_and(|a| file_name_of(&a.path).starts_with("qassa-music-"));
        let existing = tl.tracks.iter().find(|t| t.kind == TrackKind::Audio && t.name == "Music" && t.clips.iter().all(&ours));
        let mut ops = vec![Op::AddAsset { asset: asset.clone() }];
        let track_id = match existing {
            Some(t) => {
                ops.extend(t.clips.iter().map(|c| Op::RemoveClip { clip: c.id.clone() }));
                if !t.duck {
                    ops.push(Op::SetTrackDuck { track: t.id.clone(), duck: true });
                }
                t.id.clone()
            }
            None => {
                let id = self.new_id("track");
                let mut t = Track::new(id.clone(), TrackKind::Audio);
                t.name = "Music".into();
                t.duck = true;
                ops.push(Op::AddTrack { index: tl.tracks.len(), track: t });
                id
            }
        };
        let clip_id = self.new_id("clip");
        // Never longer than the video (very short videos get a 2 s piece).
        let length = length_of(tl);
        let duration = if length > Time::ZERO { asset.duration.min(length) } else { asset.duration };
        let mut clip = Clip::new(clip_id.clone(), asset_id, Time::ZERO, Time::ZERO, duration);
        clip.volume = MUSIC_VOLUME;
        ops.push(Op::InsertClip { track: track_id, clip });
        Ok((ops, clip_id))
    }

    /// Applies ops made by the `*_ops` helpers (and commands planned with
    /// [`Editor::ops_for_all`]) as one undo step called `label`.
    pub fn apply_ops(&mut self, label: &str, ops: Vec<Op>) -> EngineResult<()> {
        Ok(self.editor.apply(label, ops)?)
    }

    /// Runs several commands as one undo step called `label`.
    pub fn execute_all(&mut self, label: &str, commands: &[Command]) -> EngineResult<()> {
        Ok(self.editor.execute_all(label, commands)?)
    }

    /// Puts a video or picture over the main video at `at`, small in the
    /// bottom corner (picture in picture), on an "On top" track above the
    /// others; another such track is added when the first is busy then.
    /// One undo step.
    pub fn add_on_top(&mut self, path: impl AsRef<Path>, at: Time) -> EngineResult<Id> {
        let asset_id = self.new_id("asset");
        let asset = qassa_media::asset_from_file(asset_id.clone(), path.as_ref())?;
        if asset.kind == AssetKind::Audio {
            return Err(EngineError::Invalid("pick a video or a picture to put on top".into()));
        }
        let duration = if asset.kind == AssetKind::Image { DEFAULT_IMAGE_DURATION } else { asset.duration };
        let end = at + duration;
        let tl = self.timeline();
        let free = tl
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Video && t.name.starts_with("On top") && !t.locked)
            .find(|t| t.clips.iter().all(|c| c.end() <= at || c.start >= end))
            .map(|t| t.id.clone());
        let count = tl.tracks.iter().filter(|t| t.name.starts_with("On top")).count();
        let (fw, fh) = (tl.settings.width, tl.settings.height);
        let mut ops = vec![Op::AddAsset { asset: asset.clone() }];
        let track = match free {
            Some(id) => id,
            None => {
                let id = self.new_id("track");
                let mut t = Track::new(id.clone(), TrackKind::Video);
                t.name = if count == 0 { "On top".into() } else { format!("On top {}", count + 1) };
                ops.push(Op::AddTrack { index: 0, track: t });
                id
            }
        };
        let clip_id = self.new_id("clip");
        let mut clip = Clip::new(clip_id.clone(), asset_id, at, Time::ZERO, duration);
        let aspect = asset.width.max(1) as f32 / asset.height.max(1) as f32;
        clip.layout = Some(qassa_timeline::Layout::corner(qassa_timeline::Corner::BottomRight, 0.35, aspect, fw, fh));
        ops.push(Op::InsertClip { track, clip });
        self.editor.apply("Picture in picture", ops)?;
        Ok(clip_id)
    }

    /// Puts a recorded voice-over at `at` on a "Voice-over" audio track,
    /// adding another such track when the first is busy then. One undo step.
    pub fn add_voice_over(&mut self, path: impl AsRef<Path>, at: Time) -> EngineResult<Id> {
        self.add_voice_clip(path.as_ref(), at, "Record voice-over", None)
    }

    /// Puts text read aloud at `at`, on the voice-over track. One undo step.
    pub fn add_spoken_text(&mut self, path: impl AsRef<Path>, at: Time) -> EngineResult<Id> {
        self.add_voice_clip(path.as_ref(), at, "Read text aloud", None)
    }

    /// As [`Engine::add_spoken_text`], with the file marked as made by AI
    /// (a copy of someone's voice) in the same undo step.
    pub fn add_spoken_text_marked(&mut self, path: impl AsRef<Path>, at: Time, mark: Option<qassa_timeline::AiMade>) -> EngineResult<Id> {
        self.add_voice_clip(path.as_ref(), at, "Read text aloud", mark)
    }

    fn add_voice_clip(&mut self, path: &Path, at: Time, label: &str, mark: Option<qassa_timeline::AiMade>) -> EngineResult<Id> {
        let asset_id = self.new_id("asset");
        let asset = qassa_media::asset_from_file(asset_id.clone(), path)?;
        let end = at + asset.duration;
        let tl = self.timeline();
        let free = tl
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Audio && t.name.starts_with("Voice-over") && !t.locked)
            .find(|t| t.clips.iter().all(|c| c.end() <= at || c.start >= end))
            .map(|t| t.id.clone());
        let count = tl.tracks.iter().filter(|t| t.name.starts_with("Voice-over")).count();
        let mut ops = vec![Op::AddAsset { asset: asset.clone() }];
        let track = match free {
            Some(id) => id,
            None => {
                let id = self.new_id("track");
                let mut t = Track::new(id.clone(), TrackKind::Audio);
                t.name = if count == 0 { "Voice-over".into() } else { format!("Voice-over {}", count + 1) };
                ops.push(Op::AddTrack { index: self.timeline().tracks.len(), track: t });
                id
            }
        };
        let clip_id = self.new_id("clip");
        ops.push(Op::InsertClip { track, clip: Clip::new(clip_id.clone(), asset_id.clone(), at, Time::ZERO, asset.duration) });
        if let Some(mark) = mark {
            ops.push(Op::SetAiMade { asset: asset_id, mark: Some(mark) });
        }
        self.editor.apply(label, ops)?;
        Ok(clip_id)
    }

    /// Puts one sound at `at` on the first "Sound effects" track that is free
    /// then, adding "Sound effects 2", 3… when sounds overlap. One undo step.
    pub fn add_sound_at(&mut self, path: &Path, at: Time) -> EngineResult<Id> {
        let at = at.max(Time::ZERO);
        let tl = self.timeline().clone();
        let mut ops = Vec::new();
        let asset = match tl.assets.values().find(|a| Path::new(&a.path) == path) {
            Some(a) => a.clone(),
            None => {
                let a = qassa_media::asset_from_file(self.new_id("asset"), path)?;
                ops.push(Op::AddAsset { asset: a.clone() });
                a
            }
        };
        if asset.kind != AssetKind::Audio {
            return Err(EngineError::Invalid("pick a sound".into()));
        }
        let end = at + asset.duration;
        let sfx = |t: &&Track| t.kind == TrackKind::Audio && t.name.starts_with("Sound effects") && !t.locked;
        let track = match tl.tracks.iter().filter(sfx).find(|t| t.clips.iter().all(|c| c.end() <= at || c.start >= end)) {
            Some(t) => t.id.clone(),
            None => {
                let n = tl.tracks.iter().filter(sfx).count();
                let mut t = Track::new(self.new_id("track"), TrackKind::Audio);
                t.name = if n == 0 { "Sound effects".into() } else { format!("Sound effects {}", n + 1) };
                ops.push(Op::AddTrack { index: tl.tracks.len(), track: t.clone() });
                t.id
            }
        };
        let clip_id = self.new_id("clip");
        ops.push(Op::InsertClip { track, clip: Clip::new(clip_id.clone(), asset.id, at, Time::ZERO, asset.duration) });
        self.editor.apply("Add sound effect", ops)?;
        Ok(clip_id)
    }

    /// Puts sound effects on a "Sound effects" track: each file starts at
    /// its time (already moved back so its hit lands on the moment). Spots
    /// that would overlap an effect already there are skipped. One undo step.
    /// Returns how many were placed.
    pub fn add_sound_effects(&mut self, placed: &[(PathBuf, Time)]) -> EngineResult<usize> {
        let tl = self.timeline().clone();
        let (ops, count) = self.sound_effect_ops(&tl, placed)?;
        if count == 0 {
            return Ok(0);
        }
        self.editor.apply("Add sound effects", ops)?;
        Ok(count)
    }

    /// The ops of [`Engine::add_sound_effects`] on `tl`, and how many
    /// effects they place (no ops when none fit).
    pub fn sound_effect_ops(&mut self, tl: &Timeline, placed: &[(PathBuf, Time)]) -> EngineResult<(Vec<Op>, usize)> {
        let mut ops = Vec::new();
        let track = match tl.tracks.iter().find(|t| t.kind == TrackKind::Audio && t.name == "Sound effects" && !t.locked) {
            Some(t) => t.clone(),
            None => {
                let mut t = Track::new(self.new_id("track"), TrackKind::Audio);
                t.name = "Sound effects".into();
                ops.push(Op::AddTrack { index: tl.tracks.len(), track: t.clone() });
                t
            }
        };
        let mut taken: Vec<(Time, Time)> = track.clips.iter().map(|c| (c.start, c.end())).collect();
        let mut assets: std::collections::HashMap<PathBuf, Asset> = std::collections::HashMap::new();
        for a in tl.assets.values() {
            assets.insert(PathBuf::from(&a.path), a.clone());
        }
        let mut count = 0;
        for (path, at) in placed {
            let at = (*at).max(Time::ZERO);
            let asset = match assets.get(path) {
                Some(a) => a.clone(),
                None => {
                    let a = qassa_media::asset_from_file(self.new_id("asset"), path)?;
                    ops.push(Op::AddAsset { asset: a.clone() });
                    assets.insert(path.clone(), a.clone());
                    a
                }
            };
            let end = at + asset.duration;
            if taken.iter().any(|(a, b)| at < *b && *a < end) {
                continue;
            }
            taken.push((at, end));
            let mut clip = Clip::new(self.new_id("clip"), asset.id.clone(), at, Time::ZERO, asset.duration);
            clip.volume = 0.6;
            ops.push(Op::InsertClip { track: track.id.clone(), clip });
            count += 1;
        }
        if count == 0 {
            ops.clear();
        }
        Ok((ops, count))
    }

    /// Turns still pictures into a slideshow: each shows for `each`, gently
    /// zooming in or out in turn, with a short fade from one to the next.
    /// The pictures are packed together from where the first one starts, and
    /// later clips on that track move to follow. One undo step.
    pub fn make_slideshow(&mut self, clips: &[Id], each: Time) -> EngineResult<()> {
        let tl = self.timeline().clone();
        let mut pics: Vec<(&Track, &Clip)> = tl
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter().map(move |c| (t, c)))
            .filter(|(_, c)| clips.contains(&c.id) && tl.assets.get(&c.asset).is_some_and(|a| a.kind == AssetKind::Image))
            .collect();
        if pics.len() < 2 {
            return Err(EngineError::Invalid("pick two or more pictures for a slideshow".into()));
        }
        let track = pics[0].0;
        if pics.iter().any(|(t, _)| t.id != track.id) {
            return Err(EngineError::Invalid("the pictures need to be on one track".into()));
        }
        pics.sort_by_key(|(_, c)| c.start);
        let first = pics[0].1.start;
        let last_end = pics.last().unwrap().1.end();
        let new_end = first + Time(each.0 * pics.len() as i64);
        let delta = new_end - last_end;
        let mut ops: Vec<Op> = pics.iter().map(|(_, c)| Op::RemoveClip { clip: c.id.clone() }).collect();
        // Clips after the pictures (that are not pictures being moved) follow.
        let mut later: Vec<&Clip> = track.clips.iter().filter(|c| c.start >= last_end && !clips.contains(&c.id)).collect();
        if delta > Time::ZERO {
            later.reverse();
        }
        if later.iter().any(|c| c.start < last_end) || track.clips.iter().any(|c| !clips.contains(&c.id) && c.start >= first && c.start < last_end) {
            return Err(EngineError::Invalid("the pictures need to be next to each other".into()));
        }
        for c in later {
            ops.push(Op::MoveClip { clip: c.id.clone(), track: track.id.clone(), start: c.start + delta });
        }
        let fade = Time(each.0.min(qassa_timeline::TICKS_PER_SECOND * 3) / 6);
        for (i, (_, c)) in pics.iter().enumerate() {
            let mut n = (*c).clone();
            n.start = first + Time(each.0 * i as i64);
            n.source_in = Time::ZERO;
            n.duration = each;
            let (a, b) = if i % 2 == 0 { (1.0, 1.12) } else { (1.12, 1.0) };
            n.motion = Some(qassa_timeline::Motion {
                keys: vec![
                    qassa_timeline::MotionKey { scale: a, ..qassa_timeline::MotionKey::at(Time::ZERO) },
                    qassa_timeline::MotionKey { scale: b, ..qassa_timeline::MotionKey::at(each) },
                ],
            });
            n.transition = (i > 0).then_some(qassa_timeline::Transition { kind: qassa_timeline::TransitionKind::Fade, duration: fade });
            ops.push(Op::InsertClip { track: track.id.clone(), clip: n });
        }
        self.editor.apply("Make slideshow", ops)?;
        Ok(())
    }

    /// How long the video is (the end of the last picture, or of anything).
    pub fn length(&self) -> Time {
        length_of(self.timeline())
    }

    fn first_track(&self, kind: TrackKind) -> Option<Id> {
        self.timeline().tracks.iter().find(|t| t.kind == kind).map(|t| t.id.clone())
    }

    /// A file's preview copy was just made: the preview switches to it.
    pub fn proxy_made(&mut self, asset: &Id) {
        self.renderer.forget(asset);
    }

    /// Renders the project at time `t`, fitted inside `max_w` x `max_h`.
    pub fn render_frame(&mut self, t: Time, max_w: u32, max_h: u32) -> EngineResult<RgbaFrame> {
        self.renderer.render(self.editor.timeline(), t, max_w, max_h)
    }

    /// The frame at `t` as it would look with each of `looks` on `clips`
    /// (the clips showing then, when empty): small pictures to choose from.
    pub fn look_previews(&mut self, t: Time, max_w: u32, max_h: u32, clips: &[Id], looks: &[Option<qassa_timeline::Look>]) -> EngineResult<Vec<RgbaFrame>> {
        let mut tl = self.editor.timeline().clone();
        tl.titles.clear();
        tl.captions.enabled = false;
        tl.brand = None;
        own_picture(&mut tl, t, clips);
        let mut out = Vec::with_capacity(looks.len());
        for look in looks {
            for c in tl.tracks.iter_mut().flat_map(|tr| tr.clips.iter_mut()) {
                if clips.is_empty() || clips.contains(&c.id) {
                    c.look = look.clone().filter(|l| !l.is_plain());
                }
            }
            out.push(self.renderer.render(&tl, t, max_w, max_h)?);
        }
        Ok(out)
    }

    /// The project as a cover would show it: the picture alone, without
    /// captions, titles, stickers, the progress bar or the brand mark.
    fn clean_timeline(&self) -> Timeline {
        let mut tl = self.editor.timeline().clone();
        tl.titles.clear();
        tl.stickers.clear();
        tl.captions.enabled = false;
        tl.progress = None;
        tl.brand = None;
        tl
    }

    /// Up to `n` frames that would make a good cover, best first: sharp,
    /// well lit, a face near the middle. `progress` gets 0..1 and returns
    /// false to stop.
    pub fn cover_moments(&mut self, n: usize, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<Vec<cover::CoverMoment>> {
        let base = self.clean_timeline();
        let length = self.length();
        let times = cover::sample_times(length, 24);
        let mut faces = faces::FaceFinder::new();
        let mut looked = Vec::with_capacity(times.len());
        for (i, &t) in times.iter().enumerate() {
            let mut tl = base.clone();
            own_picture(&mut tl, t, &[]);
            let frame = self.renderer.render(&tl, t, 480, 480)?;
            looked.push((t, cover::sharpness(&frame), cover::exposure(&frame), faces.biggest_face(&frame)));
            if !progress((i + 1) as f32 / times.len() as f32) {
                return Err(EngineError::Invalid("stopped".into()));
            }
        }
        let sharpest = looked.iter().map(|l| l.1).fold(0.0f32, f32::max);
        let all =
            looked.into_iter().map(|(at, sharp, light, face)| cover::CoverMoment { at, score: cover::score(sharp, sharpest, light, face), face }).collect();
        let gap = Time(length.0 / 20);
        Ok(cover::pick(all, n, gap))
    }

    /// A cover: the frame at `at`, cropped to `shape` around the face, with
    /// `text` big on the top or bottom and the brand mark in its corner.
    /// `scale` below 1 makes a smaller preview.
    pub fn cover(&mut self, at: Time, text: &str, shape: cover::CoverShape, top: bool, scale: f32) -> EngineResult<RgbaFrame> {
        let mut tl = self.clean_timeline();
        own_picture(&mut tl, at, &[]);
        let (w, h) = shape.size();
        let (w, h) = (((w as f32 * scale).round() as u32).max(16), ((h as f32 * scale).round() as u32).max(16));
        // Big enough to crop from without going soft.
        let frame = self.renderer.render(&tl, at, w.max(h) * 2, w.max(h) * 2)?;
        // Black bars around a smaller picture don't belong on a cover.
        let frame = cover::sub(&frame, cover::content_box(&frame));
        let face = faces::FaceFinder::new().biggest_face(&frame);
        let mut out = cover::crop_to(&frame, w, h, face);
        let brand = self.editor.timeline().brand.clone();
        let accent = brand.as_ref().and_then(|b| b.accent_rgb());
        let avoid = brand.as_ref().filter(|b| b.has_mark()).map(|b| {
            let (fw, fh) = (out.width as f32, out.height as f32);
            let size = captions::logo_size(out.width, out.height);
            let (_, y, _, lh) = captions::mark_box(fw, fh, b.corner, Some((size, size)));
            (y, y + lh.max(fw.min(fh) * 0.06))
        });
        let painter = self.renderer.captions.get_or_insert_with(CaptionPainter::new);
        painter.set_font(self.editor.timeline().captions.font.as_deref());
        painter.paint_cover(&mut out, text, top, accent, avoid);
        if let Some(brand) = brand.as_ref().filter(|b| b.has_mark()) {
            self.renderer.paint_mark(&mut out, brand);
        }
        Ok(out)
    }

    /// Saves a cover as a PNG picture.
    pub fn save_cover(&mut self, at: Time, text: &str, shape: cover::CoverShape, top: bool, path: impl AsRef<Path>) -> EngineResult<()> {
        let frame = self.cover(at, text, shape, top, 1.0)?;
        let png = outputs::png(&frame).map_err(|e| EngineError::Invalid(e.to_string()))?;
        std::fs::write(path.as_ref(), png).map_err(|e| EngineError::Invalid(format!("could not save the cover: {e}")))
    }

    /// Holds the picture at `at` still for `length`: the frame (as it looks,
    /// without captions, titles or stickers) is saved to `still` as a PNG and
    /// put on the top video track at `at`; the clip there is cut in two and
    /// everything after it on that track moves later. One undo step.
    pub fn freeze_frame(&mut self, at: Time, length: Time, still: impl AsRef<Path>) -> EngineResult<Id> {
        let tl = self.editor.timeline().clone();
        let (track, clip) = tl
            .tracks
            .iter()
            .filter(|tr| tr.kind == TrackKind::Video && !tr.hidden)
            .find_map(|tr| tr.clips.iter().find(|c| c.start <= at && at < c.end()).map(|c| (tr, c)))
            .ok_or_else(|| EngineError::Invalid("there is no picture at the playhead to hold".into()))?;
        let mut look = tl.clone();
        look.titles.clear();
        look.stickers.clear();
        look.captions.enabled = false;
        look.brand = None;
        let (w, h) = (tl.settings.width, tl.settings.height);
        let frame = self.renderer.render(&look, at, w, h)?;
        let size = resvg::tiny_skia::IntSize::from_wh(frame.width, frame.height).ok_or_else(|| EngineError::Invalid("empty frame".into()))?;
        let png = resvg::tiny_skia::Pixmap::from_vec(frame.data, size)
            .ok_or_else(|| EngineError::Invalid("could not hold the frame".into()))?
            .encode_png()
            .map_err(|e| EngineError::Invalid(format!("could not save the frame: {e}")))?;
        std::fs::write(still.as_ref(), png).map_err(|e| EngineError::Invalid(format!("could not save the frame: {e}")))?;
        let asset_id = self.new_id("asset");
        let asset = qassa_media::asset_from_file(asset_id.clone(), still.as_ref())?;
        let mut ops = vec![Op::AddAsset { asset }];
        // Cut the clip at the playhead unless it is right at its start.
        let mut after: Vec<&Clip> = track.clips.iter().filter(|c| c.start >= at).collect();
        let split_id;
        if at > clip.start {
            split_id = self.new_id("clip");
            ops.extend(Command::Split { clip: clip.id.clone(), at, new_clip: split_id.clone() }.to_ops(&tl)?);
        } else {
            split_id = clip.id.clone();
        }
        // Later clips (and the right half) move later, last first so none overlap.
        after.sort_by_key(|c| std::cmp::Reverse(c.start));
        for c in after {
            ops.push(Op::MoveClip { clip: c.id.clone(), track: track.id.clone(), start: c.start + length });
        }
        if at > clip.start {
            ops.push(Op::MoveClip { clip: split_id, track: track.id.clone(), start: at + length });
        }
        let id = self.new_id("clip");
        ops.push(Op::InsertClip { track: track.id.clone(), clip: Clip::new(id.clone(), asset_id, at, Time::ZERO, length) });
        self.editor.apply("Freeze frame", ops)?;
        Ok(id)
    }

    /// Plays a clip backwards: writes the part of the file it shows, last
    /// frame first (sound too), to `out`, and puts that copy in the clip's
    /// place with the same length, speed and settings. Reversing the copy
    /// again gives a copy that plays forwards. Up to a minute of source.
    pub fn reverse_clip(&mut self, clip: &Id, out: impl AsRef<Path>, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<Id> {
        let tl = self.editor.timeline().clone();
        let c = tl.clip(clip).ok_or_else(|| EngineError::Invalid("pick a clip to play backwards".into()))?.clone();
        let asset = tl.assets.get(&c.asset).ok_or_else(|| EngineError::Invalid("the clip's file is missing".into()))?.clone();
        if asset.kind != qassa_timeline::AssetKind::Video {
            return Err(EngineError::Invalid("only videos can play backwards".into()));
        }
        let (src_in, src_out) = (c.source_in, c.source_out());
        let length = src_out - src_in;
        if length > Time::from_seconds(60.0) {
            return Err(EngineError::Invalid("play backwards works on up to a minute of the file: cut the clip shorter first".into()));
        }
        let s = &tl.settings;
        let (num, den) = (s.fps.num.max(1), s.fps.den.max(1));
        let frame_len = Time((qassa_timeline::TICKS_PER_SECOND as i128 * den as i128 / num as i128) as i64);
        let frames = ((length.0 + frame_len.0 - 1) / frame_len.0).max(1);
        let mut dec = VideoDecoder::open(&asset.path)?;
        let (sw, sh) = dec.source_size();
        let (w, h) = fit(sw.max(2), sh.max(2), s.width.max(s.height), s.width.max(s.height));
        let (w, h) = (w & !1, h & !1);
        let quality = qassa_media::VideoQuality { crf: 17, keyframe_every: Some(num as u32 / den as u32), ..Default::default() };
        let rate = s.sample_rate;
        let mut writer = qassa_media::Mp4Writer::create(out.as_ref(), w, h, (num as i32, den as i32), rate, quality)?;
        // The sound, backwards, all at once (a minute of stereo is 23 MB).
        let audio = if asset.has_audio {
            let n = to_samples(length, rate) as usize;
            let mut buf = vec![0f32; n * 2];
            if let Ok(mut a) = qassa_media::AudioDecoder::open_with(&asset.path, rate, asset.audio) {
                let _ = a.read(to_samples(src_in, rate), &mut buf);
            }
            let mut rev = Vec::with_capacity(buf.len());
            for fr in buf.as_chunks::<2>().0.iter().rev() {
                rev.extend_from_slice(fr);
            }
            rev
        } else {
            Vec::new()
        };
        // Pictures a second at a time from the end, each second read forwards.
        let chunk = (num / den).max(1);
        let mut written = 0i64;
        let mut end = frames;
        while end > 0 {
            let start = (end - chunk).max(0);
            let mut held = Vec::with_capacity((end - start) as usize);
            for i in start..end {
                let t = src_in + Time(frame_len.0 * i);
                let mut f = dec.frame_at(t.min(src_out - Time(1)), w, h)?;
                if f.width != w || f.height != h {
                    let mut canvas = RgbaFrame { width: w, height: h, data: vec![0; (w * h * 4) as usize], time: t };
                    blit_centered(&mut canvas, &f, false);
                    f = canvas;
                }
                held.push(f);
            }
            for f in held.into_iter().rev() {
                writer.write_video(&f, written)?;
                let a = to_samples(Time(frame_len.0 * written), rate) as usize * 2;
                let b = (to_samples(Time(frame_len.0 * (written + 1)), rate) as usize * 2).min(audio.len());
                let silent;
                let part = if audio.is_empty() {
                    silent = vec![0f32; (to_samples(Time(frame_len.0 * (written + 1)), rate) - to_samples(Time(frame_len.0 * written), rate)) as usize * 2];
                    &silent[..]
                } else {
                    &audio[a.min(b)..b]
                };
                writer.write_audio(part)?;
                written += 1;
            }
            end = start;
            if !progress(written as f32 / frames as f32) {
                return Err(EngineError::Cancelled);
            }
        }
        writer.finish()?;
        let asset_id = self.new_id("asset");
        let mut new_asset = qassa_media::asset_from_file(asset_id.clone(), out.as_ref())?;
        new_asset.audio = Default::default();
        let (ti, _) = tl.find_clip(clip).ok_or_else(|| EngineError::Invalid("the clip went away".into()))?;
        let track = tl.tracks[ti].id.clone();
        // Same place, length and settings; the motion and focus keys are in
        // the old file's time, so they are flipped onto the copy.
        let flip = |t: Time| Time((length - (t - src_in)).0.clamp(0, length.0));
        let mut n = c.clone();
        n.id = self.new_id("clip");
        n.asset = asset_id;
        n.source_in = Time::ZERO;
        if let Some(r) = n.ramp.as_mut() {
            let mut keys: Vec<qassa_timeline::SpeedKey> = r.keys.iter().rev().map(|k| qassa_timeline::SpeedKey { at: flip(k.at), ..*k }).collect();
            keys.dedup_by_key(|k| k.at);
            r.keys = keys;
            if r.keys.len() < 2 {
                n.ramp = None;
            }
        }
        n.duration = c.duration.min(n.unscaled(new_asset.duration));
        if let Some(m) = n.motion.as_mut() {
            m.keys = m.keys.iter().rev().map(|k| qassa_timeline::MotionKey { at: flip(k.at), ..*k }).collect();
        }
        if let Some(f) = n.framing.as_mut() {
            f.keys = f.keys.iter().rev().map(|k| qassa_timeline::FocusKey { at: flip(k.at), ..*k }).collect();
        }
        if let Some(s) = n.sound.as_mut() {
            s.keys = s.keys.iter().rev().map(|k| qassa_timeline::GainKey { at: flip(k.at), ..*k }).collect();
            std::mem::swap(&mut s.fade_in, &mut s.fade_out);
        }
        // Words said are in the old file's time: captions stay with that file.
        n.clean_voice = false;
        let ops = vec![Op::AddAsset { asset: new_asset }, Op::RemoveClip { clip: c.id.clone() }, Op::InsertClip { track, clip: n.clone() }];
        self.editor.apply("Play backwards", ops)?;
        Ok(n.id)
    }

    /// Pins a title or sticker (by id) to something moving in the video under
    /// it: the face, the point given (fractions of the frame, where the
    /// person clicked), or else whatever moves most. Follows it for as long
    /// as the words show and saves the path as one undoable step.
    pub fn pin_to(&mut self, id: &Id, point: Option<(f32, f32)>, face: bool, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<qassa_timeline::Pin> {
        let tl = self.timeline().clone();
        let (start, end, dy) = if let Some(t) = tl.titles.iter().find(|t| &t.id == id) {
            (t.start, t.end(), -0.07)
        } else if let Some(s) = tl.stickers.iter().find(|s| &s.id == id) {
            (s.start, s.end(), 0.0)
        } else {
            return Err(EngineError::Invalid("pick a title or a sticker to pin".into()));
        };
        // The top video under the words; a small box on top (picture in
        // picture) only when no full-frame video is under it.
        let under: Vec<&Clip> = tl
            .tracks
            .iter()
            .filter(|tr| tr.kind == TrackKind::Video && !tr.hidden)
            .filter_map(|tr| {
                tr.clips
                    .iter()
                    .find(|c| c.start <= start && start < c.end() && tl.assets.get(&c.asset).is_some_and(|a| a.kind == qassa_timeline::AssetKind::Video))
            })
            .collect();
        let clip = under
            .iter()
            .find(|c| c.layout.is_none_or(|l| l.is_full()))
            .or(under.first())
            .copied()
            .ok_or_else(|| EngineError::Invalid("there is no video under the words to follow".into()))?;
        let asset = tl.assets.get(&clip.asset).expect("checked above");
        let (from, to) = (clip.source_at(start.max(clip.start)), clip.source_at(end.min(clip.end())));
        let points = if face {
            let found = faces::FaceFinder::new().track(&asset.path, from, to, progress)?;
            let mut last = found.iter().find_map(|(_, p)| *p).ok_or_else(|| EngineError::Invalid("no face to follow under the words".into()))?;
            found
                .into_iter()
                .map(|(t, p)| {
                    last = p.unwrap_or(last);
                    (t, last.0, last.1)
                })
                .collect()
        } else {
            let start_point = match point {
                Some((x, y)) => {
                    let (ax, bx, ay, by) = track::picture_to_frame(&tl, clip, from);
                    (((x - ax) / bx.max(1e-6)).clamp(0.0, 1.0), ((y - ay) / by.max(1e-6)).clamp(0.0, 1.0))
                }
                None => track::moving_spot(&asset.path, from)?,
            };
            track::track_point(&asset.path, from, to, start_point, progress)?
        };
        let pin = track::pin_from_track(&tl, clip, &points, dy);
        if pin.keys.is_empty() {
            return Err(EngineError::Invalid("nothing to follow there".into()));
        }
        self.execute(&Command::Pin { id: id.clone(), pin: Some(pin.clone()) })?;
        Ok(pin)
    }

    /// A gentle "Auto fix" look for a clip, measured on its middle frame
    /// in its original colours.
    pub fn auto_look(&mut self, clip: &Id) -> EngineResult<qassa_timeline::Look> {
        let tl = self.editor.timeline();
        let c = tl.tracks.iter().flat_map(|t| t.clips.iter()).find(|c| &c.id == clip).ok_or_else(|| EngineError::Edit(EditError::UnknownClip(clip.clone())))?;
        let asset = tl.assets.get(&c.asset).ok_or_else(|| EngineError::Edit(EditError::UnknownAsset(c.asset.clone())))?;
        let mid = c.source_at(c.start + Time(c.duration.0 / 2));
        let mut decoder = VideoDecoder::open(&asset.path)?;
        let frame = decoder.frame_at(mid, 320, 320)?;
        Ok(colour::auto_look(&frame))
    }
}

/// How long a timeline's video is (the end of the last picture, or of anything).
fn length_of(tl: &Timeline) -> Time {
    let video = tl.tracks.iter().filter(|t| t.kind == TrackKind::Video).map(Track::end).max().unwrap_or(Time::ZERO);
    if video > Time::ZERO {
        video
    } else {
        tl.tracks.iter().map(Track::end).max().unwrap_or(Time::ZERO)
    }
}

fn file_error(path: &Path, e: std::io::Error) -> EngineError {
    EngineError::File { path: path.display().to_string(), message: e.to_string() }
}

fn write_atomically(path: &Path, text: &str) -> EngineResult<()> {
    let tmp = path.with_extension("qassa.tmp");
    std::fs::write(&tmp, text).map_err(|e| file_error(path, e))?;
    std::fs::rename(&tmp, path).map_err(|e| file_error(path, e))
}

/// A caption painter drawing in `font` (None: Cairo).
fn painter_with(font: Option<&str>) -> CaptionPainter {
    let mut p = CaptionPainter::new();
    p.set_font(font);
    p
}

/// Draws timeline frames. Holds its own decoders, so an export can run on
/// another thread with a copy of the timeline while editing goes on.
#[derive(Default)]
pub struct Renderer {
    decoders: HashMap<Id, VideoDecoder>,
    /// Made the first time a frame has text on it.
    captions: Option<CaptionPainter>,
    /// Brand logos by (file, size); None when the file cannot be read.
    logos: HashMap<(String, u32), Option<RgbaFrame>>,
    /// Mask tracks by asset, once made.
    masks: HashMap<Id, qassa_matte::MaskTrack>,
    /// Measured shake by asset, once made.
    shakes: HashMap<Id, steady::Shake>,
    /// Backdrop pictures by (file, width, height).
    backdrops: HashMap<(String, u32, u32), Option<RgbaFrame>>,
    stickers: stickers::StickerPainter,
    overlays: overlays::OverlayPainter,
    stages: stages::StagePainter,
    /// Play smooth preview copies where they are made (never for export).
    pub proxies: bool,
    /// How many groups deep the drawing is.
    depth: usize,
    /// Running picture plugins by (clip, place in its list, plugin); None
    /// once one failed (it is left out rather than stopping the video).
    plugins: HashMap<(Id, usize, String), Option<qassa_plugins::Running>>,
}

impl Renderer {
    /// A renderer for the preview: plays smooth copies where made.
    pub fn for_preview() -> Renderer {
        Renderer { proxies: true, ..Renderer::default() }
    }

    /// Closes a file's decoder so the next frame opens it again (after its
    /// preview copy is made).
    pub fn forget(&mut self, asset: &Id) {
        self.decoders.remove(asset);
    }

    /// Video tracks are drawn bottom-up, so the first track is on top.
    pub fn render(&mut self, timeline: &Timeline, t: Time, max_w: u32, max_h: u32) -> EngineResult<RgbaFrame> {
        let settings = &timeline.settings;
        let (w, h) = fit(settings.width, settings.height, max_w, max_h);
        let mut canvas = RgbaFrame { width: w, height: h, data: vec![0; (w * h * 4) as usize], time: t };
        for px in canvas.data.as_chunks_mut::<4>().0.iter_mut() {
            px[3] = 255;
        }
        self.draw_tracks(&mut canvas, timeline, &timeline.tracks, t)?;
        let accent = timeline.brand.as_ref().and_then(|b| b.accent_rgb());
        let font = timeline.captions.font.as_deref();
        for o in timeline.overlays.iter().filter(|o| o.shows_at(t)) {
            self.overlays.paint(&mut canvas, o, t, accent, font);
        }
        for p in timeline.particles.iter().filter(|p| p.shows_at(t)) {
            particles::paint(&mut canvas, p, t, accent);
        }
        // 3D scenes: under the captions and titles, so words stay on top.
        for st in timeline.stages.iter().filter(|s| s.shows_at(t)) {
            self.stages.paint(&mut canvas, timeline, st, t);
        }
        if let Some(painter) = self.captions.as_mut() {
            painter.set_font(font);
        }
        let mut captions_at = None;
        if timeline.captions.enabled && !timeline.transcripts.is_empty() {
            let pages = timeline.shown_caption_pages();
            if let Some(page) = qassa_timeline::page_at(&pages, t) {
                captions_at = Some(timeline.captions.place);
                let top = self.captions.get_or_insert_with(|| painter_with(font)).paint_with_accent(&mut canvas, page, t, &timeline.captions, accent);
                if let (true, Some(top)) = (timeline.captions.emoji, top) {
                    if let Some(emoji) = qassa_timeline::emoji_for(page.words.iter().map(|w| w.text.as_str())) {
                        // Above the caption, popping in as the caption starts.
                        let (w, h) = (canvas.width as f32, canvas.height as f32);
                        let size = 0.12;
                        let y = (top - size * w.min(h) * 0.62) / h;
                        let sticker = qassa_timeline::Sticker {
                            id: "caption-emoji".into(),
                            emoji: emoji.into(),
                            x: 0.5,
                            y: y.max(size * w.min(h) / h / 2.0),
                            size,
                            start: page.start + Time::from_seconds(stickers::POP as f64),
                            duration: page.end - page.start - Time::from_seconds(stickers::POP as f64),
                            animate: None,
                            pin: None,
                            colour: None,
                        };
                        if sticker.duration.0 > 0 && stickers::shows_at(&sticker, t) {
                            self.stickers.paint(&mut canvas, &sticker, t);
                        }
                    }
                }
            }
        }
        for title in timeline.titles.iter().filter(|x| x.shows_at(t)) {
            self.captions.get_or_insert_with(|| painter_with(font)).paint_title(&mut canvas, title, t, captions_at, accent);
        }
        for s in timeline.stickers.iter().filter(|s| stickers::shows_at(s, t)) {
            match &s.pin {
                Some(pin) => {
                    let (x, y) = pin.at(t);
                    let moved = qassa_timeline::Sticker { x: x.clamp(0.0, 1.0), y: y.clamp(0.0, 1.0), ..s.clone() };
                    self.stickers.paint(&mut canvas, &moved, t);
                }
                None => self.stickers.paint(&mut canvas, s, t),
            }
        }
        if let Some(bar) = timeline.progress {
            let length = timeline.duration();
            if length.0 > 0 {
                let done = t.as_seconds() as f32 / length.as_seconds() as f32;
                let colour = timeline.brand.as_ref().and_then(|b| b.accent_rgb()).unwrap_or([0xff, 0x7a, 0x45]);
                captions::paint_progress(&mut canvas, done, bar.place == qassa_timeline::BarPlace::Top, colour, timeline.is_arabic());
            }
        }
        if let Some(brand) = timeline.brand.as_ref().filter(|b| b.has_mark()) {
            self.paint_mark(&mut canvas, brand);
        }
        Ok(canvas)
    }

    /// Draws the video tracks (bottom first) onto the canvas at time `t`:
    /// the timeline's own, or a group's inside it.
    fn draw_tracks(&mut self, canvas: &mut RgbaFrame, timeline: &Timeline, tracks: &[qassa_timeline::Track], t: Time) -> EngineResult<()> {
        let (w, h) = (canvas.width, canvas.height);
        let shown: Vec<&qassa_timeline::Track> = tracks.iter().rev().filter(|tr| tr.kind == TrackKind::Video && !tr.hidden).collect();
        for (i, track) in shown.into_iter().enumerate() {
            if let Some(x) = qassa_timeline::crossing_at(track, t).filter(|x| x.kind.is_effect()) {
                // A cut in the middle, with the effect over it.
                let p = x.progress(t);
                let clip = if p < 0.5 { x.out } else { x.into };
                if i == 0 {
                    // The bottom track: the effect takes the whole frame.
                    let mut picture = canvas.clone();
                    self.draw_placed(&mut picture, timeline, clip, t)?;
                    *canvas = effects::over_cut(&picture, x.kind, p, timeline.is_arabic());
                    for px in canvas.data.as_chunks_mut::<4>().0.iter_mut() {
                        px[3] = 255;
                    }
                } else {
                    // A track on top: only its own picture shakes or spins,
                    // over the tracks below.
                    let mut layer = RgbaFrame { width: w, height: h, data: vec![0; canvas.data.len()], time: t };
                    if clip.layout.is_none_or(|l| l.is_full()) && !see_through(clip) {
                        for px in layer.data.as_chunks_mut::<4>().0.iter_mut() {
                            px[3] = 255;
                        }
                    }
                    self.draw_placed(&mut layer, timeline, clip, t)?;
                    let layer = effects::over_cut(&layer, x.kind, p, timeline.is_arabic());
                    blit_transformed(canvas, &layer, 1.0, 0.0, 0.0, 1.0);
                }
            } else if let Some(x) = qassa_timeline::crossing_at(track, t) {
                let (wa, wb) = x.weights(x.progress(t));
                let mut a = canvas.clone();
                self.draw_placed(&mut a, timeline, x.out, t)?;
                let mut b = canvas.clone();
                self.draw_placed(&mut b, timeline, x.into, t)?;
                // A fade blends the two pictures; a dip goes through black.
                let (wa, wb) = match x.kind {
                    qassa_timeline::TransitionKind::Fade => {
                        let p = x.progress(t);
                        (1.0 - p, p)
                    }
                    _ => (wa, wb),
                };
                for ((o, pa), pb) in canvas.data.as_chunks_mut::<4>().0.iter_mut().zip(a.data.as_chunks::<4>().0.iter()).zip(b.data.as_chunks::<4>().0.iter()) {
                    for c in 0..3 {
                        o[c] = (pa[c] as f32 * wa + pb[c] as f32 * wb).round().min(255.0) as u8;
                    }
                }
            } else if let Some(clip) = track.clips.iter().find(|c| c.start <= t && t < c.end()) {
                self.draw_placed(canvas, timeline, clip, t)?;
            }
        }
        Ok(())
    }

    /// A group's picture at group time `t`, `w` by `h`: its tracks drawn on black.
    fn group_frame(&mut self, timeline: &Timeline, group: &qassa_timeline::Group, t: Time, w: u32, h: u32) -> EngineResult<RgbaFrame> {
        let mut frame = RgbaFrame { width: w, height: h, data: [0, 0, 0, 255].repeat((w * h) as usize), time: t };
        if self.depth >= qassa_timeline::MAX_GROUP_DEPTH {
            return Ok(frame);
        }
        self.depth += 1;
        let drawn = self.draw_tracks(&mut frame, timeline, &group.tracks, t);
        self.depth -= 1;
        drawn?;
        Ok(frame)
    }

    /// Draws a clip filling the frame, or in its box (picture in picture,
    /// split screen): the picture fills the box, which is laid over what is
    /// below with rounded corners and an edge if asked.
    fn draw_placed(&mut self, canvas: &mut RgbaFrame, timeline: &Timeline, clip: &qassa_timeline::Clip, t: Time) -> EngineResult<()> {
        let Some(l) = clip.layout.filter(|l| !l.is_full()) else { return self.draw_clip(canvas, timeline, clip, t) };
        let (cw, ch) = (canvas.width as f32, canvas.height as f32);
        let (x0, y0) = ((l.x * cw).round() as i64, (l.y * ch).round() as i64);
        let (bw, bh) = (((l.w * cw).round() as u32).max(2), ((l.h * ch).round() as u32).max(2));
        let mut sub = RgbaFrame { width: bw, height: bh, data: vec![0; (bw * bh * 4) as usize], time: canvas.time };
        if !see_through(clip) {
            for px in sub.data.as_chunks_mut::<4>().0.iter_mut() {
                px[3] = 255;
            }
        }
        // The picture fills its box (cropped to the box's shape).
        if clip.framing.is_some() {
            self.draw_clip(&mut sub, timeline, clip, t)?;
        } else {
            let filled = qassa_timeline::Clip { framing: Some(qassa_timeline::Framing::centre()), ..clip.clone() };
            self.draw_clip(&mut sub, timeline, &filled, t)?;
        }
        let edge = if l.border { (cw.min(ch) * 0.006).max(1.5) } else { 0.0 };
        paste_box(canvas, &sub, x0, y0, l.round * bw.min(bh) as f32, edge);
        Ok(())
    }

    /// Draws one clip's picture at timeline time `t` onto the canvas. Times
    /// outside the clip (inside a transition) hold its first or last frame
    /// when the file has nothing more.
    fn draw_clip(&mut self, canvas: &mut RgbaFrame, timeline: &Timeline, clip: &qassa_timeline::Clip, t: Time) -> EngineResult<()> {
        let key = clip.motion.as_ref().map(|m| m.at(clip.source_at(t).max(Time::ZERO)));
        let layer = clip.layer.as_ref().filter(|l| !l.is_plain());
        let turned = key.is_some_and(|k| k.rotate.abs() >= 1e-3 || k.is_3d());
        if layer.is_some() || turned {
            // The picture on its own layer: masked (the mask moves with the
            // picture), moved, turned, then laid over what is below.
            let (w, h) = (canvas.width, canvas.height);
            let mut pic = RgbaFrame { width: w, height: h, data: vec![0; canvas.data.len()], time: canvas.time };
            if !see_through(clip) {
                for px in pic.data.as_chunks_mut::<4>().0.iter_mut() {
                    px[3] = 255;
                }
            }
            self.draw_picture(&mut pic, timeline, clip, t)?;
            if let Some(m) = layer.and_then(|l| l.mask.as_ref()) {
                apply_mask(&mut pic, m);
            }
            let k = key.unwrap_or(qassa_timeline::MotionKey::REST);
            let pic = if k.is_rest() {
                pic
            } else if k.is_3d() {
                effects::transform3d(
                    &pic,
                    k.scale,
                    k.rotate.to_radians(),
                    k.tilt_x.to_radians(),
                    k.tilt_y.to_radians(),
                    k.depth,
                    k.x * w as f32,
                    k.y * h as f32,
                )
            } else {
                effects::transform(&pic, k.scale, k.rotate.to_radians(), k.x * w as f32, k.y * h as f32)
            };
            let blend = layer.map_or(qassa_timeline::Blend::Normal, |l| l.blend);
            blend_onto(canvas, &pic, k.opacity, blend);
            return Ok(());
        }
        match key.filter(|k| !k.is_rest()) {
            None => self.draw_picture(canvas, timeline, clip, t),
            Some(k) => {
                let mut layer = RgbaFrame { width: canvas.width, height: canvas.height, data: vec![0; canvas.data.len()], time: canvas.time };
                if !see_through(clip) {
                    for px in layer.data.as_chunks_mut::<4>().0.iter_mut() {
                        px[3] = 255;
                    }
                }
                self.draw_picture(&mut layer, timeline, clip, t)?;
                blit_transformed(canvas, &layer, k.scale, k.x, k.y, k.opacity);
                Ok(())
            }
        }
    }

    fn draw_picture(&mut self, canvas: &mut RgbaFrame, timeline: &Timeline, clip: &qassa_timeline::Clip, t: Time) -> EngineResult<()> {
        let Some(asset) = timeline.assets.get(&clip.asset) else { return Ok(()) };
        if let Some(gid) = asset.group_id() {
            // A nested clip: its own tracks drawn as one picture, then
            // coloured like any other clip's.
            let Some(group) = timeline.groups.get(&gid) else { return Ok(()) };
            let src_t = clip.source_at(t).clamp(Time::ZERO, Time((asset.duration.0 - 1).max(0)));
            let mut frame = self.group_frame(timeline, group, src_t, canvas.width, canvas.height)?;
            if let Some(l) = clip.look.as_ref().filter(|l| !l.colour_is_plain()) {
                colour::apply_colour(&mut frame, l);
            }
            self.run_plugins(&mut frame, clip, t);
            if let Some(l) = clip.look.as_ref().filter(|l| l.has_finish()) {
                frame.time = t;
                colour::finish(&mut frame, l);
            }
            blit_centered(canvas, &frame, see_through(clip));
            return Ok(());
        }
        let (w, h) = (canvas.width, canvas.height);
        let decoder = match self.decoders.entry(clip.asset.clone()) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let copy = if self.proxies { proxy::ready(asset) } else { None };
                e.insert(match copy {
                    Some(p) => VideoDecoder::open(p).or_else(|_| VideoDecoder::open(&asset.path))?,
                    None => VideoDecoder::open(&asset.path)?,
                })
            }
        };
        let mut src_t = clip.source_at(t);
        if src_t < Time::ZERO {
            src_t = Time::ZERO;
        }
        if asset.is_bounded() && src_t >= asset.duration {
            src_t = Time((asset.duration.0 - qassa_timeline::TICKS_PER_SECOND / 50).max(0));
        }
        let picture = clip.picture.as_ref().filter(|p| !p.is_plain());
        match &clip.framing {
            Some(framing) => {
                let mut frame = match picture {
                    Some(p) => edited_frame(decoder, src_t, w, h, p, true)?,
                    None => decoder.frame_covering(src_t, w, h)?,
                };
                if clip.steady {
                    self.steady(&mut frame, asset, src_t);
                }
                let look = clip.look.as_ref();
                if let Some(l) = look.filter(|l| !l.colour_is_plain()) {
                    colour::apply_colour(&mut frame, l);
                }
                self.run_plugins(&mut frame, clip, t);
                self.behind(&mut frame, clip, asset, src_t);
                let (_, _, x, y) = cover_crop(frame.width, frame.height, w, h, framing.focus_at(src_t));
                match look.filter(|l| l.has_finish()) {
                    // Grain, edges and bars belong to what shows, not the whole covering frame.
                    Some(l) => {
                        let mut shown = crop(&frame, x, y, w, h);
                        // Grain moves with the video's time, so stills get it too.
                        shown.time = t;
                        colour::finish(&mut shown, l);
                        blit_crop(canvas, &shown, 0, 0, see_through(clip));
                    }
                    None => blit_crop(canvas, &frame, x, y, see_through(clip)),
                }
            }
            _ => {
                let mut frame = match picture {
                    Some(p) => edited_frame(decoder, src_t, w, h, p, false)?,
                    // Fills the frame's width or height, smaller files made bigger too.
                    None => decoder.frame_sized(src_t, |fw, fh| fit_any(fw, fh, w, h))?,
                };
                if clip.steady {
                    self.steady(&mut frame, asset, src_t);
                }
                if let Some(l) = clip.look.as_ref().filter(|l| !l.colour_is_plain()) {
                    colour::apply_colour(&mut frame, l);
                }
                self.run_plugins(&mut frame, clip, t);
                self.behind(&mut frame, clip, asset, src_t);
                if let Some(l) = clip.look.as_ref().filter(|l| l.has_finish()) {
                    frame.time = t;
                    colour::finish(&mut frame, l);
                }
                blit_centered(canvas, &frame, see_through(clip));
            }
        }
        Ok(())
    }

    /// The clip's picture plugins, in order. One that fails is left out.
    fn run_plugins(&mut self, frame: &mut RgbaFrame, clip: &qassa_timeline::Clip, t: Time) {
        for (i, u) in clip.plugins.iter().enumerate().filter(|(_, u)| !u.off) {
            if qassa_plugins::manifest(&u.id).is_none_or(|m| m.kind != qassa_plugins::PluginKind::Video) {
                continue;
            }
            let slot = self.plugins.entry((clip.id.clone(), i, u.id.clone())).or_insert_with(|| qassa_plugins::Running::start(&u.id).ok());
            if let Some(p) = slot {
                let ms = (t.as_seconds() * 1000.0) as i64;
                if p.video(&mut frame.data, frame.width, frame.height, ms, &u.values).is_err() {
                    *slot = None;
                }
            }
        }
    }

    /// What is behind the person: the green screen taken out (see-through,
    /// or the backdrop) and/or the background replaced through the matte.
    fn behind(&mut self, frame: &mut RgbaFrame, clip: &qassa_timeline::Clip, asset: &qassa_timeline::Asset, src_t: Time) {
        let keyed = clip.green_screen.as_ref().map(|k| key::take_out(frame, k));
        match (&clip.backdrop, keyed) {
            (Some(b), Some(mask)) => {
                let picture = self.backdrop_picture(b, frame.width, frame.height);
                backdrop::apply(frame, &mask, b, picture.as_ref());
            }
            (Some(b), None) => self.put_backdrop(frame, asset, src_t, b),
            (None, Some(mask)) => {
                for (px, a) in frame.data.as_chunks_mut::<4>().0.iter_mut().zip(mask.alpha) {
                    px[3] = a;
                }
            }
            (None, None) => {}
        }
    }

    /// Takes the shake out, once it is measured; until then the clip shows
    /// as filmed.
    fn steady(&mut self, frame: &mut RgbaFrame, asset: &qassa_timeline::Asset, src_t: Time) {
        if !self.shakes.contains_key(&asset.id) {
            match steady::Shake::load(&steady::shake_path(asset)) {
                Some(s) => {
                    self.shakes.insert(asset.id.clone(), s);
                }
                None => return,
            }
        }
        let (dx, dy) = self.shakes[&asset.id].at(src_t);
        steady::apply(frame, dx, dy);
    }

    fn backdrop_picture(&mut self, b: &qassa_timeline::Backdrop, w: u32, h: u32) -> Option<RgbaFrame> {
        match b {
            qassa_timeline::Backdrop::Image { path } => self
                .backdrops
                .entry((path.clone(), w, h))
                .or_insert_with(|| VideoDecoder::open(path).and_then(|mut d| d.frame_covering(Time::ZERO, w, h)).ok())
                .clone(),
            _ => None,
        }
    }

    /// Replaces what is behind the person, if their mask track is made yet;
    /// until then the clip shows as it is.
    fn put_backdrop(&mut self, frame: &mut RgbaFrame, asset: &qassa_timeline::Asset, src_t: Time, b: &qassa_timeline::Backdrop) {
        if !self.masks.contains_key(&asset.id) {
            let path = qassa_matte::mask_path(asset);
            if !path.exists() {
                return;
            }
            match qassa_matte::MaskTrack::open(&path) {
                Ok(track) => {
                    self.masks.insert(asset.id.clone(), track);
                }
                Err(_) => return,
            }
        }
        let picture = self.backdrop_picture(b, frame.width, frame.height);
        if let Some(mask) = self.masks.get_mut(&asset.id).and_then(|m| m.mask_at(src_t)) {
            backdrop::apply(frame, mask, b, picture.as_ref());
        }
    }

    /// The logo and handle in their corner.
    fn paint_mark(&mut self, canvas: &mut RgbaFrame, brand: &Brand) {
        let size = captions::logo_size(canvas.width, canvas.height);
        let logo = brand.logo.as_deref().filter(|l| !l.is_empty()).and_then(|path| {
            self.logos
                .entry((path.to_owned(), size))
                .or_insert_with(|| VideoDecoder::open(path).and_then(|mut d| d.frame_at(Time::ZERO, size, size)).ok())
                .clone()
        });
        let (fw, fh) = (canvas.width as f32, canvas.height as f32);
        if let Some(img) = &logo {
            let (x, y, _, _) = captions::mark_box(fw, fh, brand.corner, Some((img.width, img.height)));
            for row in 0..img.height as i64 {
                for col in 0..img.width as i64 {
                    let i = ((row as usize) * img.width as usize + col as usize) * 4;
                    let p = &img.data[i..i + 4];
                    if p[3] > 0 {
                        captions::put(canvas, x.round() as i64 + col, y.round() as i64 + row, [p[0], p[1], p[2]], (p[3] as u32 * 235 / 255) as u8);
                    }
                }
            }
        }
        let dims = logo.as_ref().map(|l| (l.width, l.height));
        self.captions.get_or_insert_with(CaptionPainter::new).paint_handle(canvas, &brand.handle, brand.corner, dims);
    }
}

/// Sizes `tl` to the picture of the clip showing at `t` (one of `clips`,
/// any when empty) when nothing reframes it, so a still shows the clip's own
/// picture, not the black bars around a wide clip in a tall video.
fn own_picture(tl: &mut Timeline, t: Time, clips: &[Id]) {
    let shown = tl
        .tracks
        .iter()
        .filter(|tr| tr.kind == TrackKind::Video && !tr.hidden)
        .flat_map(|tr| tr.clips.iter())
        .find(|c| (clips.is_empty() || clips.contains(&c.id)) && c.start <= t && t < c.end());
    if let Some(a) = shown.filter(|c| c.framing.is_none()).and_then(|c| tl.assets.get(&c.asset)) {
        if a.width >= 2 && a.height >= 2 {
            tl.settings.width = a.width & !1;
            tl.settings.height = a.height & !1;
        }
    }
}

/// The frame at `t` cropped, mirrored and turned as `p` says, sized to fit
/// inside (or, with `cover`, to cover) `w` x `h`.
fn edited_frame(decoder: &mut VideoDecoder, t: Time, w: u32, h: u32, p: &qassa_timeline::Picture, cover: bool) -> EngineResult<RgbaFrame> {
    let frame = decoder.frame_sized(t, |fw, fh| {
        let (sw, sh) = p.shown_size(fw, fh);
        let (kx, ky) = (w as f32 / sw as f32, h as f32 / sh as f32);
        let k = if cover { kx.max(ky) } else { kx.min(ky) };
        let size = |v: u32| ((v as f32 * k).round() as u32).clamp(2, 8192);
        (size(fw), size(fh))
    })?;
    let (x0, y0, cw, ch) = p.crop_rect(frame.width, frame.height);
    let turned = p.rotate % 180 == 90;
    let (ow, oh) = if turned { (ch, cw) } else { (cw, ch) };
    let mut out = RgbaFrame { width: ow, height: oh, data: vec![0; (ow * oh * 4) as usize], time: frame.time };
    let fw = frame.width as usize;
    for oy in 0..oh {
        for ox in 0..ow {
            // Where this output pixel comes from in the cropped source.
            let (mut cx, mut cy) = match p.rotate {
                90 => (oy, ch - 1 - ox),
                180 => (cw - 1 - ox, ch - 1 - oy),
                270 => (cw - 1 - oy, ox),
                _ => (ox, oy),
            };
            if p.flip_x {
                cx = cw - 1 - cx;
            }
            if p.flip_y {
                cy = ch - 1 - cy;
            }
            let s = ((y0 + cy) as usize * fw + (x0 + cx) as usize) * 4;
            let d = (oy * ow + ox) as usize * 4;
            out.data[d..d + 4].copy_from_slice(&frame.data[s..s + 4]);
        }
    }
    Ok(out)
}

/// Fills `dst` with the part of `src` whose top-left corner is (`x`, `y`),
/// keeping the window inside `src` (it may be a pixel or two smaller than asked).
/// A clip whose green screen shows the tracks below it.
/// Lays `src` over `dst` with its top-left corner at (`x0`, `y0`), corners
/// rounded by `radius` pixels (softened over one pixel), and a white edge
/// `edge` pixels wide just outside it.
fn paste_box(dst: &mut RgbaFrame, src: &RgbaFrame, x0: i64, y0: i64, radius: f32, edge: f32) {
    let (bw, bh) = (src.width as f32, src.height as f32);
    let r = radius.clamp(0.0, bw.min(bh) / 2.0);
    // Signed distance to a rounded box centred on the box: negative inside.
    let dist = |px: f32, py: f32, grow: f32| -> f32 {
        let (hx, hy) = (bw / 2.0 + grow, bh / 2.0 + grow);
        let rr = r + grow;
        let qx = (px - bw / 2.0).abs() - (hx - rr);
        let qy = (py - bh / 2.0).abs() - (hy - rr);
        let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        outside + qx.max(qy).min(0.0) - rr
    };
    let pad = edge.ceil() as i64 + 1;
    let (dw, dh) = (dst.width as i64, dst.height as i64);
    for y in (y0 - pad).max(0)..(y0 + src.height as i64 + pad).min(dh) {
        for x in (x0 - pad).max(0)..(x0 + src.width as i64 + pad).min(dw) {
            let (px, py) = ((x - x0) as f32 + 0.5, (y - y0) as f32 + 0.5);
            let d = dist(px, py, 0.0);
            let inside = (0.5 - d).clamp(0.0, 1.0);
            let o = ((y * dw + x) * 4) as usize;
            if edge > 0.0 {
                let ring = (0.5 - dist(px, py, edge)).clamp(0.0, 1.0) * (1.0 - inside);
                if ring > 0.0 {
                    for c in 0..3 {
                        dst.data[o + c] = (dst.data[o + c] as f32 * (1.0 - ring) + 255.0 * ring).round() as u8;
                    }
                }
            }
            if inside <= 0.0 || px < 0.0 || py < 0.0 || px >= bw || py >= bh {
                continue;
            }
            let i = (((y - y0) * src.width as i64 + (x - x0)) * 4) as usize;
            let a = src.data[i + 3] as f32 / 255.0 * inside;
            for c in 0..3 {
                dst.data[o + c] = (dst.data[o + c] as f32 * (1.0 - a) + src.data[i + c] as f32 * a).round() as u8;
            }
            // On a clear layer the box makes its own pixels solid.
            dst.data[o + 3] = dst.data[o + 3].max((a * 255.0).round() as u8);
        }
    }
}

/// Takes away what the mask hides, through the picture's alpha.
fn apply_mask(frame: &mut RgbaFrame, m: &qassa_timeline::Mask) {
    let (w, h) = (frame.width as f32, frame.height as f32);
    let fw = frame.width as usize;
    for (i, px) in frame.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % fw) as f32 + 0.5, (i / fw) as f32 + 0.5);
        let c = m.coverage(x / w, y / h, w, h);
        if c < 1.0 {
            px[3] = (px[3] as f32 * c).round() as u8;
        }
    }
}

/// Lays `top` over `dst` by its alpha times `opacity`, mixed by `blend`.
fn blend_onto(dst: &mut RgbaFrame, top: &RgbaFrame, opacity: f32, blend: qassa_timeline::Blend) {
    let o = opacity.clamp(0.0, 1.0);
    for (d, s) in dst.data.as_chunks_mut::<4>().0.iter_mut().zip(top.data.as_chunks::<4>().0.iter()) {
        let a = o * s[3] as f32 / 255.0;
        if a <= 0.0 {
            continue;
        }
        for c in 0..3 {
            let below = d[c] as f32 / 255.0;
            let mixed = blend.mix(below, s[c] as f32 / 255.0);
            d[c] = ((below + (mixed - below) * a) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn see_through(clip: &qassa_timeline::Clip) -> bool {
    clip.green_screen.is_some() && clip.backdrop.is_none()
}

/// Copies a row of pixels, or with `over` lays them over what is there by
/// their alpha.
fn put_row(dst: &mut [u8], src: &[u8], over: bool) {
    if !over {
        dst.copy_from_slice(src);
        return;
    }
    for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0.iter()) {
        match s[3] {
            255 => d.copy_from_slice(s),
            0 => {}
            a => {
                let a = a as u32;
                for c in 0..3 {
                    d[c] = ((s[c] as u32 * a + d[c] as u32 * (255 - a) + 127) / 255) as u8;
                }
                d[3] = d[3].max(s[3]);
            }
        }
    }
}

/// The `w` by `h` part of `src` at (`x`, `y`), kept inside `src` the way
/// [`blit_crop`] does.
fn crop(src: &RgbaFrame, x: u32, y: u32, w: u32, h: u32) -> RgbaFrame {
    let (w, h) = (w.min(src.width), h.min(src.height));
    let x = x.min(src.width - w) as usize;
    let y = y.min(src.height - h) as usize;
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h as usize {
        let s = ((y + row) * src.width as usize + x) * 4;
        data.extend_from_slice(&src.data[s..s + w as usize * 4]);
    }
    RgbaFrame { width: w, height: h, data, time: src.time }
}

fn blit_crop(dst: &mut RgbaFrame, src: &RgbaFrame, x: u32, y: u32, over: bool) {
    let w = dst.width.min(src.width) as usize;
    let h = dst.height.min(src.height) as usize;
    let x = (x as usize).min(src.width as usize - w);
    let y = (y as usize).min(src.height as usize - h);
    for row in 0..h {
        let d = row * dst.width as usize * 4;
        let s = ((y + row) * src.width as usize + x) * 4;
        put_row(&mut dst.data[d..d + w * 4], &src.data[s..s + w * 4], over);
    }
}

/// Copies `src` into the middle of `dst` (both RGBA, `src` no larger).
/// `w` x `h` scaled to fit inside `max_w` x `max_h`, up or down, aspect
/// kept, in even sizes (like [`fit`], which never makes a picture bigger).
pub fn fit_any(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (2, 2);
    }
    let k = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    let even = |v: f64| ((v.round() as u32) / 2 * 2).clamp(2, 8192);
    (even(w as f64 * k).min(max_w.max(2)), even(h as f64 * k).min(max_h.max(2)))
}

fn blit_centered(dst: &mut RgbaFrame, src: &RgbaFrame, over: bool) {
    let x0 = (dst.width.saturating_sub(src.width) / 2) as usize;
    let y0 = (dst.height.saturating_sub(src.height) / 2) as usize;
    let row = src.width.min(dst.width) as usize * 4;
    for y in 0..src.height.min(dst.height) as usize {
        let d = ((y0 + y) * dst.width as usize + x0) * 4;
        let s = y * src.width as usize * 4;
        put_row(&mut dst.data[d..d + row], &src.data[s..s + row], over);
    }
}

/// Draws `src` (the same size as `dst`) over `dst`, `scale` times as big
/// around the middle, moved by (`dx`, `dy`) frames, and `opacity` solid.
/// Where the moved picture does not reach, `dst` shows through.
fn blit_transformed(dst: &mut RgbaFrame, src: &RgbaFrame, scale: f32, dx: f32, dy: f32, opacity: f32) {
    let (w, h) = (src.width.min(dst.width) as usize, src.height.min(dst.height) as usize);
    if w < 2 || h < 2 || scale <= 0.0 {
        return;
    }
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let (ox, oy) = (cx + dx * w as f32, cy + dy * h as f32);
    let inv = 1.0 / scale;
    let a = opacity.clamp(0.0, 1.0);
    let sw = src.width as usize;
    for py in 0..h {
        let sy = (py as f32 + 0.5 - oy) * inv + cy - 0.5;
        if sy < -0.5 || sy > h as f32 - 0.5 {
            continue;
        }
        let sy = sy.clamp(0.0, (h - 1) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(h - 1);
        let fy = sy - y0 as f32;
        let drow = py * dst.width as usize * 4;
        for px in 0..w {
            let sx = (px as f32 + 0.5 - ox) * inv + cx - 0.5;
            if sx < -0.5 || sx > w as f32 - 0.5 {
                continue;
            }
            let sx = sx.clamp(0.0, (w - 1) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(w - 1);
            let fx = sx - x0 as f32;
            let (i00, i01, i10, i11) = ((y0 * sw + x0) * 4, (y0 * sw + x1) * 4, (y1 * sw + x0) * 4, (y1 * sw + x1) * 4);
            let d = drow + px * 4;
            let mix = |c: usize| {
                let top = src.data[i00 + c] as f32 * (1.0 - fx) + src.data[i01 + c] as f32 * fx;
                let bottom = src.data[i10 + c] as f32 * (1.0 - fx) + src.data[i11 + c] as f32 * fx;
                top * (1.0 - fy) + bottom * fy
            };
            // The picture's own see-through parts (a green screen) let `dst` show.
            let a = a * mix(3) / 255.0;
            for c in 0..3 {
                dst.data[d + c] = (dst.data[d + c] as f32 * (1.0 - a) + mix(c) * a).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn file_name_of(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crop_takes_the_part_asked_for_and_stays_inside() {
        let mut data = Vec::new();
        for i in 0..12u8 {
            data.extend_from_slice(&[i, 0, 0, 255]);
        }
        let src = RgbaFrame { width: 4, height: 3, data, time: Time::ZERO };
        let c = crop(&src, 1, 1, 2, 2);
        assert_eq!((c.width, c.height), (2, 2));
        assert_eq!([c.data[0], c.data[4], c.data[8], c.data[12]], [5, 6, 9, 10]);
        // Too far right or down: moved back inside, like blit_crop.
        let c = crop(&src, 9, 9, 2, 2);
        assert_eq!(c.data[0], 6);
    }
}
