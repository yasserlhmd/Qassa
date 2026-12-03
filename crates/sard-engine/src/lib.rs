//! # sard-engine
//!
//! Owns an open project: the [`Editor`] with its undo history, the media
//! decoders, and the preview compositor. Front ends (the Tauri desktop app,
//! later the web and mobile apps, the AI assistant, tests) talk only to
//! [`Engine`].

mod audio;
mod export;

pub use audio::{to_samples, AudioMixer};
pub use export::{export, ExportError, ExportOptions};
use sard_media::{fit, MediaError, RgbaFrame, VideoDecoder};
use sard_timeline::{
    AssetKind, Clip, Command, EditError, Editor, Id, Op, Time, Timeline, Track, TrackKind,
};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Media(#[from] MediaError),
}

pub type EngineResult<T> = Result<T, EngineError>;

/// How long a still image lasts when first placed on the timeline.
pub const DEFAULT_IMAGE_DURATION: Time = Time(5 * sard_timeline::TICKS_PER_SECOND);

pub struct Engine {
    editor: Editor,
    renderer: Renderer,
    next_id: u64,
}

impl Default for Engine {
    fn default() -> Engine {
        Engine::new(Timeline::default())
    }
}

impl Engine {
    pub fn new(timeline: Timeline) -> Engine {
        Engine { editor: Editor::new(timeline), renderer: Renderer::default(), next_id: 1 }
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
    pub fn import(&mut self, paths: &[impl AsRef<Path>]) -> EngineResult<Vec<Id>> {
        let mut ops = Vec::new();
        let mut clip_ids = Vec::new();
        let mut video_track = self.first_track(TrackKind::Video);
        let mut audio_track = self.first_track(TrackKind::Audio);
        let mut video_end = video_track.as_ref().and_then(|t| self.timeline().track(t)).map(Track::end).unwrap_or(Time::ZERO);
        let mut audio_end = audio_track.as_ref().and_then(|t| self.timeline().track(t)).map(Track::end).unwrap_or(Time::ZERO);

        for path in paths {
            let asset_id = self.new_id("asset");
            let asset = sard_media::asset_from_file(asset_id.clone(), path)?;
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
            let clip = Clip::new(clip_id.clone(), asset_id, *end, Time::ZERO, duration);
            *end = *end + duration;
            ops.push(Op::AddAsset { asset });
            ops.push(Op::InsertClip { track: track_id, clip });
            clip_ids.push(clip_id);
        }
        // Assets must exist before the clips that use them.
        ops.sort_by_key(|op| match op {
            Op::AddAsset { .. } => 0,
            Op::AddTrack { .. } => 1,
            _ => 2,
        });
        self.editor.apply("Import", ops)?;
        Ok(clip_ids)
    }

    fn first_track(&self, kind: TrackKind) -> Option<Id> {
        self.timeline().tracks.iter().find(|t| t.kind == kind).map(|t| t.id.clone())
    }

    /// Renders the project at time `t`, fitted inside `max_w` x `max_h`.
    pub fn render_frame(&mut self, t: Time, max_w: u32, max_h: u32) -> EngineResult<RgbaFrame> {
        self.renderer.render(self.editor.timeline(), t, max_w, max_h)
    }
}

/// Draws timeline frames. Holds its own decoders, so an export can run on
/// another thread with a copy of the timeline while editing goes on.
#[derive(Default)]
pub struct Renderer {
    decoders: HashMap<Id, VideoDecoder>,
}

impl Renderer {
    /// Video tracks are drawn bottom-up, so the first track is on top.
    pub fn render(&mut self, timeline: &Timeline, t: Time, max_w: u32, max_h: u32) -> EngineResult<RgbaFrame> {
        let settings = &timeline.settings;
        let (w, h) = fit(settings.width, settings.height, max_w, max_h);
        let mut canvas = RgbaFrame { width: w, height: h, data: vec![0; (w * h * 4) as usize], time: t };
        for px in canvas.data.chunks_exact_mut(4) {
            px[3] = 255;
        }
        let layers = timeline
            .tracks
            .iter()
            .rev()
            .filter(|tr| tr.kind == TrackKind::Video && !tr.hidden)
            .filter_map(|tr| tr.clips.iter().find(|c| c.start <= t && t < c.end()))
            .filter_map(|c| timeline.assets.get(&c.asset).map(|a| (c, a)));
        for (clip, asset) in layers {
            let decoder = match self.decoders.entry(clip.asset.clone()) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => e.insert(VideoDecoder::open(&asset.path)?),
            };
            let frame = decoder.frame_at(clip.source_in + (t - clip.start), w, h)?;
            blit_centered(&mut canvas, &frame);
        }
        Ok(canvas)
    }
}

/// Copies `src` into the middle of `dst` (both RGBA, `src` no larger).
fn blit_centered(dst: &mut RgbaFrame, src: &RgbaFrame) {
    let x0 = (dst.width.saturating_sub(src.width) / 2) as usize;
    let y0 = (dst.height.saturating_sub(src.height) / 2) as usize;
    let row = src.width.min(dst.width) as usize * 4;
    for y in 0..src.height.min(dst.height) as usize {
        let d = ((y0 + y) * dst.width as usize + x0) * 4;
        let s = y * src.width as usize * 4;
        dst.data[d..d + row].copy_from_slice(&src.data[s..s + row]);
    }
}
