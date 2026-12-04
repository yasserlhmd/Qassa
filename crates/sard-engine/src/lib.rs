//! # sard-engine
//!
//! Owns an open project: the [`Editor`] with its undo history, the media
//! decoders, and the preview compositor. Front ends (the Tauri desktop app,
//! later the web and mobile apps, the AI assistant, tests) talk only to
//! [`Engine`].

mod audio;
mod backdrop;
pub mod colour;
mod captions;
mod export;
pub mod faces;
pub mod voice;
pub mod stickers;

pub use audio::{to_samples, AudioMixer, DUCK_GAIN};
pub use captions::CaptionPainter;
pub use export::{export, ExportError, ExportOptions};
use sard_media::{fit, MediaError, RgbaFrame, VideoDecoder};
use sard_timeline::{cover_crop,
    AssetKind, Brand, Clip, Command, EditError, Editor, Id, Op, Time, Timeline, Track, TrackKind,
};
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
    #[error("{0} is not a Sard project or is damaged: {1}")]
    BadProject(String, String),
    #[error("stopped")]
    Cancelled,
}

pub type EngineResult<T> = Result<T, EngineError>;

/// How long a still image lasts when first placed on the timeline.
pub const DEFAULT_IMAGE_DURATION: Time = Time(5 * sard_timeline::TICKS_PER_SECOND);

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
        Engine {
            editor: Editor::new(timeline),
            renderer: Renderer::default(),
            next_id: 1,
            path: None,
            saved_revision: 0,
        }
    }

    /// Opens a saved project. Undo history starts fresh.
    pub fn open(path: impl AsRef<Path>) -> EngineResult<Engine> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|e| file_error(path, e))?;
        let timeline = Timeline::from_json(&text)
            .map_err(|e| EngineError::BadProject(path.display().to_string(), e.to_string()))?;
        let mut engine = Engine::new(timeline);
        engine.path = Some(path.to_owned());
        Ok(engine)
    }

    /// Writes the project to `path` and remembers it as the project file.
    /// Writes to a temporary file first, so a crash never leaves half a project.
    pub fn save_as(&mut self, path: impl AsRef<Path>) -> EngineResult<()> {
        let path = path.as_ref();
        write_atomically(path, &self.timeline().to_json())?;
        self.path = Some(path.to_owned());
        self.saved_revision = self.editor.revision();
        Ok(())
    }

    /// Writes a copy elsewhere (an autosave) without changing the project file.
    pub fn save_copy(&self, path: impl AsRef<Path>) -> EngineResult<()> {
        write_atomically(path.as_ref(), &self.timeline().to_json())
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
        self.timeline()
            .assets
            .values()
            .filter(|a| !Path::new(&a.path).exists())
            .map(|a| a.path.clone())
            .collect()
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

    /// Puts a music file under the whole video on its own "Music" track,
    /// quieter while someone talks. Music added this way before (from
    /// `sard-music`, file names starting `sard-music-`) is replaced, so
    /// trying another mood is one step and one undo.
    pub fn add_music(&mut self, path: impl AsRef<Path>) -> EngineResult<Id> {
        let asset_id = self.new_id("asset");
        let asset = sard_media::asset_from_file(asset_id.clone(), path.as_ref())?;
        let tl = self.timeline();
        let ours = |c: &Clip| tl.assets.get(&c.asset).is_some_and(|a| file_name_of(&a.path).starts_with("sard-music-"));
        let existing = tl.tracks.iter().find(|t| t.kind == TrackKind::Audio && t.name == "Music" && t.clips.iter().all(|c| ours(c)));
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
                ops.push(Op::AddTrack { index: self.timeline().tracks.len(), track: t });
                id
            }
        };
        let clip_id = self.new_id("clip");
        // Never longer than the video (very short videos get a 2 s piece).
        let length = self.length();
        let duration = if length > Time::ZERO { asset.duration.min(length) } else { asset.duration };
        let mut clip = Clip::new(clip_id.clone(), asset_id, Time::ZERO, Time::ZERO, duration);
        clip.volume = 0.35;
        ops.push(Op::InsertClip { track: track_id, clip });
        self.editor.apply("Add music", ops)?;
        Ok(clip_id)
    }

    /// How long the video is (the end of the last picture, or of anything).
    pub fn length(&self) -> Time {
        let tl = self.timeline();
        let video = tl.tracks.iter().filter(|t| t.kind == TrackKind::Video).map(Track::end).max().unwrap_or(Time::ZERO);
        if video > Time::ZERO {
            video
        } else {
            tl.tracks.iter().map(Track::end).max().unwrap_or(Time::ZERO)
        }
    }

    fn first_track(&self, kind: TrackKind) -> Option<Id> {
        self.timeline().tracks.iter().find(|t| t.kind == kind).map(|t| t.id.clone())
    }

    /// Renders the project at time `t`, fitted inside `max_w` x `max_h`.
    pub fn render_frame(&mut self, t: Time, max_w: u32, max_h: u32) -> EngineResult<RgbaFrame> {
        self.renderer.render(self.editor.timeline(), t, max_w, max_h)
    }

    /// The frame at `t` as it would look with each of `looks` on `clips`
    /// (the clips showing then, when empty): small pictures to choose from.
    pub fn look_previews(&mut self, t: Time, max_w: u32, max_h: u32, clips: &[Id], looks: &[Option<sard_timeline::Look>]) -> EngineResult<Vec<RgbaFrame>> {
        let mut tl = self.editor.timeline().clone();
        tl.titles.clear();
        tl.captions.enabled = false;
        tl.brand = None;
        // Show the clip's own picture, not the black bars around it in a tall frame.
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

    /// A gentle "Auto fix" look for a clip, measured on its middle frame
    /// in its original colours.
    pub fn auto_look(&mut self, clip: &Id) -> EngineResult<sard_timeline::Look> {
        let tl = self.editor.timeline();
        let c = tl
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .find(|c| &c.id == clip)
            .ok_or_else(|| EngineError::Edit(EditError::UnknownClip(clip.clone())))?;
        let asset = tl.assets.get(&c.asset).ok_or_else(|| EngineError::Edit(EditError::UnknownAsset(c.asset.clone())))?;
        let mid = c.source_at(c.start + Time(c.duration.0 / 2));
        let mut decoder = VideoDecoder::open(&asset.path)?;
        let frame = decoder.frame_at(mid, 320, 320)?;
        Ok(colour::auto_look(&frame))
    }
}

fn file_error(path: &Path, e: std::io::Error) -> EngineError {
    EngineError::File { path: path.display().to_string(), message: e.to_string() }
}

fn write_atomically(path: &Path, text: &str) -> EngineResult<()> {
    let tmp = path.with_extension("sard.tmp");
    std::fs::write(&tmp, text).map_err(|e| file_error(path, e))?;
    std::fs::rename(&tmp, path).map_err(|e| file_error(path, e))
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
    masks: HashMap<Id, sard_matte::MaskTrack>,
    /// Backdrop pictures by (file, width, height).
    backdrops: HashMap<(String, u32, u32), Option<RgbaFrame>>,
    stickers: stickers::StickerPainter,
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
        let tracks: Vec<&sard_timeline::Track> = timeline.tracks.iter().rev().filter(|tr| tr.kind == TrackKind::Video && !tr.hidden).collect();
        for track in tracks {
            if let Some(x) = sard_timeline::crossing_at(track, t) {
                let (wa, wb) = x.weights(x.progress(t));
                let mut a = canvas.clone();
                self.draw_clip(&mut a, timeline, x.out, t)?;
                let mut b = canvas.clone();
                self.draw_clip(&mut b, timeline, x.into, t)?;
                // A fade blends the two pictures; a dip goes through black.
                let (wa, wb) = match x.kind {
                    sard_timeline::TransitionKind::Fade => {
                        let p = x.progress(t);
                        (1.0 - p, p)
                    }
                    sard_timeline::TransitionKind::Dip => (wa, wb),
                };
                for ((o, pa), pb) in canvas.data.chunks_exact_mut(4).zip(a.data.chunks_exact(4)).zip(b.data.chunks_exact(4)) {
                    for c in 0..3 {
                        o[c] = (pa[c] as f32 * wa + pb[c] as f32 * wb).round().min(255.0) as u8;
                    }
                }
            } else if let Some(clip) = track.clips.iter().find(|c| c.start <= t && t < c.end()) {
                self.draw_clip(&mut canvas, timeline, clip, t)?;
            }
        }
        let accent = timeline.brand.as_ref().and_then(|b| b.accent_rgb());
        let mut captions_at = None;
        if timeline.captions.enabled && !timeline.transcripts.is_empty() {
            let pages = timeline.caption_pages();
            if let Some(page) = sard_timeline::page_at(&pages, t) {
                captions_at = Some(timeline.captions.place);
                self.captions.get_or_insert_with(CaptionPainter::new).paint_with_accent(&mut canvas, page, t, &timeline.captions, accent);
            }
        }
        for title in timeline.titles.iter().filter(|x| x.shows_at(t)) {
            self.captions.get_or_insert_with(CaptionPainter::new).paint_title(&mut canvas, title, t, captions_at, accent);
        }
        for s in timeline.stickers.iter().filter(|s| stickers::shows_at(s, t)) {
            self.stickers.paint(&mut canvas, s, t);
        }
        if let Some(brand) = timeline.brand.as_ref().filter(|b| b.has_mark()) {
            self.paint_mark(&mut canvas, brand);
        }
        Ok(canvas)
    }

    /// Draws one clip's picture at timeline time `t` onto the canvas. Times
    /// outside the clip (inside a transition) hold its first or last frame
    /// when the file has nothing more.
    fn draw_clip(&mut self, canvas: &mut RgbaFrame, timeline: &Timeline, clip: &sard_timeline::Clip, t: Time) -> EngineResult<()> {
        let key = clip.motion.as_ref().map(|m| m.at(clip.source_at(t).max(Time::ZERO)));
        match key.filter(|k| !k.is_rest()) {
            None => self.draw_picture(canvas, timeline, clip, t),
            Some(k) => {
                let mut layer = RgbaFrame { width: canvas.width, height: canvas.height, data: vec![0; canvas.data.len()], time: canvas.time };
                for px in layer.data.chunks_exact_mut(4) {
                    px[3] = 255;
                }
                self.draw_picture(&mut layer, timeline, clip, t)?;
                blit_transformed(canvas, &layer, k.scale, k.x, k.y, k.opacity);
                Ok(())
            }
        }
    }

    fn draw_picture(&mut self, canvas: &mut RgbaFrame, timeline: &Timeline, clip: &sard_timeline::Clip, t: Time) -> EngineResult<()> {
        let Some(asset) = timeline.assets.get(&clip.asset) else { return Ok(()) };
        let (w, h) = (canvas.width, canvas.height);
        let decoder = match self.decoders.entry(clip.asset.clone()) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(VideoDecoder::open(&asset.path)?),
        };
        let mut src_t = clip.source_at(t);
        if src_t < Time::ZERO {
            src_t = Time::ZERO;
        }
        if asset.is_bounded() && src_t >= asset.duration {
            src_t = Time((asset.duration.0 - sard_timeline::TICKS_PER_SECOND / 50).max(0));
        }
        match &clip.framing {
            Some(framing) => {
                let mut frame = decoder.frame_covering(src_t, w, h)?;
                if let Some(l) = &clip.look {
                    colour::apply(&mut frame, l);
                }
                if let Some(b) = &clip.backdrop {
                    self.put_backdrop(&mut frame, asset, src_t, b);
                }
                let (_, _, x, y) = cover_crop(frame.width, frame.height, w, h, framing.focus_at(src_t));
                blit_crop(canvas, &frame, x, y);
            }
            _ => {
                let mut frame = decoder.frame_at(src_t, w, h)?;
                if let Some(l) = &clip.look {
                    colour::apply(&mut frame, l);
                }
                if let Some(b) = &clip.backdrop {
                    self.put_backdrop(&mut frame, asset, src_t, b);
                }
                blit_centered(canvas, &frame);
            }
        }
        Ok(())
    }

    /// Replaces what is behind the person, if their mask track is made yet;
    /// until then the clip shows as it is.
    fn put_backdrop(&mut self, frame: &mut RgbaFrame, asset: &sard_timeline::Asset, src_t: Time, b: &sard_timeline::Backdrop) {
        if !self.masks.contains_key(&asset.id) {
            let path = sard_matte::mask_path(asset);
            if !path.exists() {
                return;
            }
            match sard_matte::MaskTrack::open(&path) {
                Ok(track) => {
                    self.masks.insert(asset.id.clone(), track);
                }
                Err(_) => return,
            }
        }
        let picture = match b {
            sard_timeline::Backdrop::Image { path } => self
                .backdrops
                .entry((path.clone(), frame.width, frame.height))
                .or_insert_with(|| VideoDecoder::open(path).and_then(|mut d| d.frame_covering(Time::ZERO, frame.width, frame.height)).ok())
                .clone(),
            _ => None,
        };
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

/// Fills `dst` with the part of `src` whose top-left corner is (`x`, `y`),
/// keeping the window inside `src` (it may be a pixel or two smaller than asked).
fn blit_crop(dst: &mut RgbaFrame, src: &RgbaFrame, x: u32, y: u32) {
    let w = dst.width.min(src.width) as usize;
    let h = dst.height.min(src.height) as usize;
    let x = (x as usize).min(src.width as usize - w);
    let y = (y as usize).min(src.height as usize - h);
    for row in 0..h {
        let d = row * dst.width as usize * 4;
        let s = ((y + row) * src.width as usize + x) * 4;
        dst.data[d..d + w * 4].copy_from_slice(&src.data[s..s + w * 4]);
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
            for c in 0..3 {
                let top = src.data[i00 + c] as f32 * (1.0 - fx) + src.data[i01 + c] as f32 * fx;
                let bottom = src.data[i10 + c] as f32 * (1.0 - fx) + src.data[i11 + c] as f32 * fx;
                let v = top * (1.0 - fy) + bottom * fy;
                dst.data[d + c] = (dst.data[d + c] as f32 * (1.0 - a) + v * a).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn file_name_of(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}
