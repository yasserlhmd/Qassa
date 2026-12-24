//! # qassa-web
//!
//! Qassa in the browser: the same engine as the desktop app, compiled to
//! WebAssembly. The web app's platform layer (apps/desktop/src/web) calls
//! these functions where the desktop app calls Tauri commands, so the
//! screens are the same on both.
//!
//! [`Session`] is the plain-Rust core (tested on the computer like the rest
//! of the engine); the `wasm` module wraps it for JavaScript. Values cross
//! as JSON text, pictures as bytes in the desktop's layout (width and
//! height as u32 little-endian, then RGBA), so the screens decode them
//! with the same code.
//!
//! The crate is empty on computers and phones (the media layer there is
//! FFmpeg, which the browser does not have). Its tests run in WebAssembly:
//! `cargo test -p qassa-web --target wasm32-unknown-unknown` (the runner is
//! wasm-bindgen-test-runner, see .cargo/config.toml).
#![cfg(target_arch = "wasm32")]

use qassa_draft::{backdrop, text_video_ops, Files, TextVideo, IDEA_LABEL};
use qassa_engine::loudness::Master;
use qassa_engine::{resized, to_samples, AudioMixer, Engine, Renderer};
use qassa_media::MediaInfo;
use qassa_timeline::{AssetKind, Command, Framing, Rational, Settings, Time, Timeline, TrackKind, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};

/// What the screens get after every change: the same fields as the
/// desktop app's `Snapshot`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    timeline: Timeline,
    revision: u64,
    can_undo: bool,
    undo_depth: usize,
    can_redo: bool,
    undo_label: Option<String>,
    redo_label: Option<String>,
    project_path: Option<String>,
    dirty: bool,
    missing_media: Vec<String>,
    read_only: bool,
}

/// A file the page opened and probed with the browser's own tools.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebMedia {
    pub kind: AssetKind,
    /// Seconds.
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f64>,
    pub has_audio: bool,
}

impl WebMedia {
    fn info(&self) -> MediaInfo {
        MediaInfo {
            kind: self.kind,
            duration: if self.kind == AssetKind::Image { Time::ZERO } else { Time::from_seconds(self.duration.max(0.0)) },
            width: self.width,
            height: self.height,
            fps: self.fps.filter(|f| f.is_finite() && *f > 0.0).map(|f| Rational::new((f * 1000.0).round() as i64, 1000)),
            has_audio: self.has_audio,
            audio_tracks: u32::from(self.has_audio),
            video_codec: None,
        }
    }
}

fn qassa_matte_cache(dir: &str) {
    qassa_matte::set_cache_dir(dir);
}

/// Pictures as the desktop sends them: width, height (u32 LE), RGBA.
pub fn frame_bytes(frame: &qassa_media::RgbaFrame) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 + frame.data.len());
    bytes.extend_from_slice(&frame.width.to_le_bytes());
    bytes.extend_from_slice(&frame.height.to_le_bytes());
    bytes.extend_from_slice(&frame.data);
    bytes
}

/// The longest request read, as on the desktop.
fn cut(text: &str) -> String {
    text.chars().take(2000).collect()
}

/// The painted background of an idea's card, in the pictures' layout.
pub fn card_picture(width: u32, height: u32, look: usize, card: usize) -> Vec<u8> {
    frame_bytes(&backdrop(width, height, look, card))
}

/// Music written for a video `seconds` long, as a WAV file.
pub fn music_wav(mood: qassa_music::Mood, seconds: f32, seed: u64) -> Vec<u8> {
    const RATE: u32 = 48_000;
    qassa_music::wav(&qassa_music::compose(mood, seconds, seed, RATE), RATE)
}

/// One open project in the page, with the player's sound mixer.
pub struct Session {
    engine: Engine,
    /// Where the page keeps the project (its key in the browser's storage).
    path: Option<String>,
    saved: u64,
    mixer: Option<AudioMixer>,
}

impl Default for Session {
    fn default() -> Session {
        Session::new()
    }
}

impl Session {
    pub fn new() -> Session {
        // Caches would default to the temporary folder, which the browser
        // does not have; nothing is written there in the browser anyway.
        static CACHES: std::sync::Once = std::sync::Once::new();
        CACHES.call_once(|| {
            qassa_engine::proxy::set_cache_dir("/browser/cache/proxies");
            qassa_engine::voice::set_cache_dir("/browser/cache/voice");
            qassa_engine::steady::set_cache_dir("/browser/cache/steady");
            qassa_matte_cache("/browser/cache/masks");
        });
        Session { engine: Engine::default(), path: None, saved: 0, mixer: None }
    }

    pub fn snapshot(&self) -> Snapshot {
        let ed = self.engine.editor();
        Snapshot {
            timeline: ed.timeline().clone(),
            revision: ed.revision(),
            can_undo: ed.can_undo(),
            undo_depth: ed.undo_depth(),
            can_redo: ed.can_redo(),
            undo_label: ed.undo_label().map(str::to_owned),
            redo_label: ed.redo_label().map(str::to_owned),
            project_path: self.path.clone(),
            dirty: ed.revision() != self.saved,
            // The browser has no file system: a file is there when the page opened it.
            missing_media: self.engine.timeline().assets.values().filter(|a| !qassa_media::is_registered(&a.path)).map(|a| a.path.clone()).collect(),
            read_only: self.engine.read_only(),
        }
    }

    pub fn snapshot_json(&self) -> String {
        serde_json::to_string(&self.snapshot()).unwrap_or_default()
    }

    /// Opens a project from its JSON (as saved by [`Session::timeline_json`]).
    pub fn load(&mut self, json: &str, path: Option<String>) -> Result<(), String> {
        let timeline = Timeline::from_json(json).map_err(|e| e.to_string())?;
        self.engine = Engine::new(timeline);
        self.path = path;
        self.saved = self.engine.editor().revision();
        self.mixer = None;
        Ok(())
    }

    /// A new, empty project with these settings.
    pub fn start(&mut self, timeline: Timeline, path: Option<String>) {
        self.engine = Engine::new(timeline);
        self.path = path;
        self.saved = self.engine.editor().revision();
        self.mixer = None;
    }

    pub fn timeline(&self) -> &Timeline {
        self.engine.timeline()
    }

    pub fn timeline_json(&self) -> String {
        self.engine.timeline().to_json()
    }

    /// The page saved the project under `path`.
    pub fn saved_as(&mut self, path: String) {
        self.path = Some(path);
        self.saved = self.engine.editor().revision();
    }

    pub fn register(&self, path: &str, media: &WebMedia) {
        qassa_media::register(path, media.info());
    }

    pub fn import(&mut self, paths: &[String]) -> Result<(), String> {
        self.engine.import(paths).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn execute(&mut self, command: &Command) -> Result<(), String> {
        self.engine.execute(command).map_err(|e| e.to_string())
    }

    pub fn execute_json(&mut self, json: &str) -> Result<(), String> {
        let command: Command = serde_json::from_str(json).map_err(|e| e.to_string())?;
        self.execute(&command)
    }

    /// What a chat request asks for, by the word rules (the browser has no
    /// language model).
    pub fn chat_plan(&self, request: &str) -> qassa_director::chat::Plan {
        qassa_director::chat::rules_plan_with(&cut(request), !self.engine.timeline().stages.is_empty())
    }

    /// Which parts of the video to look at for a described problem.
    pub fn chat_diagnose(symptom: &str) -> qassa_director::diagnose::Topics {
        use qassa_director::diagnose::{all_topics, rules_topics};
        let found = rules_topics(&cut(symptom));
        if found.topics.is_empty() {
            all_topics()
        } else {
            found
        }
    }

    /// Puts an idea's cards on the timeline as one undo step. `backdrops`
    /// are pictures the page already opened, one per card (see
    /// [`card_picture`]), as are the cards' own photos.
    pub fn idea_text_video(&mut self, video: &TextVideo, backdrops: &[String]) -> Result<(), String> {
        if !video.cards.iter().any(|c| !c.spoken.trim().is_empty() || !c.on_screen.trim().is_empty()) {
            return Err("idea:noCards".into());
        }
        let open = |path: &str| qassa_media::asset_from_file("card", path).map_err(|e| e.to_string());
        let mut files = Files {
            backdrops: backdrops.iter().map(|p| open(p)).collect::<Result<_, _>>()?,
            pictures: video.cards.iter().map(|c| open(&c.picture.as_ref()?.path).ok()).collect(),
            voices: Vec::new(),
        };
        files.name(&mut self.engine);
        let ops = text_video_ops(&mut self.engine, video, &files);
        self.engine.apply_ops(IDEA_LABEL, ops).map_err(|e| e.to_string())
    }

    /// Puts a sound the page made and opened under the video as its music.
    pub fn add_music(&mut self, path: &str) -> Result<(), String> {
        self.engine.add_music(path).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Makes the frame 9:16 with every clip filling it from its middle.
    /// (The desktop app also follows the speaker's face.)
    pub fn make_vertical(&mut self) -> Result<(), String> {
        let tl = self.engine.timeline();
        let framing: Vec<_> = tl
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Video && !t.locked)
            .flat_map(|t| &t.clips)
            .filter(|c| tl.assets.contains_key(&c.asset))
            .map(|c| (c.id.clone(), Some(Framing::centre())))
            .collect();
        if framing.is_empty() {
            return Err("There is no video to make vertical.".into());
        }
        let settings = Settings { width: 1080, height: 1920, ..tl.settings.clone() };
        self.execute(&Command::Reframe { settings, framing })
    }

    /// Several commands as one undo step (a check's fix). With `revision`,
    /// a project changed since is left alone ("checks:stale"), as on the desktop.
    pub fn execute_all(&mut self, label: &str, commands: &[Command], revision: Option<u64>) -> Result<(), String> {
        if revision.is_some_and(|r| r != self.engine.editor().revision()) {
            return Err("checks:stale".into());
        }
        self.engine.execute_all(label, commands).map_err(|e| e.to_string())
    }

    /// The ready-to-post checklist (JSON, with the revision it was made at).
    pub fn post_check(&self, where_to: &str) -> Result<String, String> {
        use qassa_checks::post::{placement_for, post_check, PostInput};
        let tl = self.engine.timeline().clone();
        let facts = qassa_checks::measure_post(&tl, &mut |_| true).map_err(|e| e.to_string())?;
        let input = PostInput { placement: placement_for(where_to), wide_target: where_to == "youtube", loudness: facts.loudness, seen: facts.seen };
        let mut v = serde_json::to_value(post_check(&tl, &input)).map_err(|e| e.to_string())?;
        if let Some(o) = v.as_object_mut() {
            o.insert("revision".into(), self.engine.editor().revision().into());
        }
        Ok(v.to_string())
    }

    /// What is worth fixing in these video files (all when empty), JSON.
    pub fn clip_check(&self, assets: &[qassa_timeline::Id]) -> String {
        let tl = self.engine.timeline();
        let project = (tl.settings.width, tl.settings.height);
        let reports: Vec<_> = tl
            .assets
            .values()
            .filter(|a| a.kind == AssetKind::Video && (assets.is_empty() || assets.contains(&a.id)))
            .filter_map(|a| {
                // The page opens a copy for the check (see `open_copy`).
                let mut a = a.clone();
                let copy = qassa_media::copy_path(&a.path);
                if qassa_media::is_registered(&copy) {
                    a.path = copy;
                }
                qassa_checks::check_clip(&a, project, &mut |_| true).ok()
            })
            .collect();
        serde_json::to_string(&reports).unwrap_or_else(|_| "[]".into())
    }

    pub fn undo(&mut self) -> bool {
        self.engine.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.engine.redo()
    }

    pub fn new_id(&mut self, prefix: &str) -> String {
        self.engine.new_id(prefix).0
    }

    pub fn render(&mut self, t: Time, max_w: u32, max_h: u32) -> Result<Vec<u8>, String> {
        self.engine.render_frame(t, max_w, max_h).map(|f| frame_bytes(&f)).map_err(|e| e.to_string())
    }

    /// Small pictures of the frame at `t` in each look (desktop layout:
    /// count, width, height as u32, then the pictures).
    pub fn look_previews(&mut self, t: Time, size: u32, clips: &[qassa_timeline::Id], looks: &[Option<qassa_timeline::Look>]) -> Result<Vec<u8>, String> {
        let pics = self.engine.look_previews(t, size, size, clips, looks).map_err(|e| e.to_string())?;
        let (w, h) = pics.first().map(|p| (p.width, p.height)).unwrap_or((0, 0));
        let mut bytes = Vec::new();
        for v in [pics.len() as u32, w, h] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for p in &pics {
            bytes.extend_from_slice(&p.data);
        }
        Ok(bytes)
    }

    pub fn auto_look(&mut self, clip: &qassa_timeline::Id) -> Result<qassa_timeline::Look, String> {
        self.engine.auto_look(clip).map_err(|e| e.to_string())
    }

    /// The player's sound: `frames` stereo frames from timeline sample
    /// `start` at `rate`. The mixer follows edits.
    pub fn mix(&mut self, start: i64, frames: usize, rate: u32) -> Vec<f32> {
        let timeline = self.engine.timeline().clone();
        let mixer = match &mut self.mixer {
            Some(m) if m.rate() == rate => {
                m.set_timeline(timeline);
                m
            }
            slot => slot.insert(AudioMixer::new(timeline, rate)),
        };
        let mut out = vec![0.0; frames * 2];
        mixer.mix(start, &mut out);
        out
    }
}

/// Small pictures along a file for the timeline (desktop layout).
pub fn thumbnails(path: &str, duration: i64, height: u32) -> Result<Vec<u8>, String> {
    let secs = duration as f64 / TICKS_PER_SECOND as f64;
    let interval = Time::from_seconds((secs / 60.0).max(1.0));
    let count = if duration <= 0 { 1 } else { ((duration + interval.0 - 1) / interval.0).max(1) };
    let times: Vec<Time> = (0..count).map(|i| Time(i * interval.0)).collect();
    let frames = qassa_media::thumbnails(path, &times, height).map_err(|e| e.to_string())?;
    let (w, h) = frames.first().map(|f| (f.width, f.height)).unwrap_or((0, 0));
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(frames.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&interval.0.to_le_bytes());
    bytes.extend_from_slice(&w.to_le_bytes());
    bytes.extend_from_slice(&h.to_le_bytes());
    for f in &frames {
        bytes.extend_from_slice(&f.data);
    }
    Ok(bytes)
}

/// Writing a video, one frame at a time, for the page's WebCodecs encoder.
pub struct Exporter {
    timeline: Timeline,
    renderer: Renderer,
    master: Option<Master>,
    pub frames: i64,
    pub width: u32,
    pub height: u32,
    pub fps: Rational,
    pub sample_rate: u32,
}

impl Exporter {
    /// `size` renders at another size (even numbers), like the desktop's
    /// "smaller file" choices.
    pub fn new(timeline: &Timeline, size: Option<(u32, u32)>) -> Result<Exporter, String> {
        let timeline = resized(timeline, size);
        let duration = timeline.duration();
        if duration <= Time::ZERO {
            return Err("The video is empty.".into());
        }
        let s = timeline.settings.clone();
        let mut frames = 0;
        let ex = |i: i64| Time((i as i128 * TICKS_PER_SECOND as i128 * s.fps.den as i128 / s.fps.num as i128) as i64);
        while ex(frames) < duration {
            frames += 1;
        }
        Ok(Exporter { timeline, renderer: Renderer::default(), master: None, frames, width: s.width, height: s.height, fps: s.fps, sample_rate: s.sample_rate })
    }

    pub fn frame_time(&self, i: i64) -> Time {
        Time((i as i128 * TICKS_PER_SECOND as i128 * self.fps.den as i128 / self.fps.num as i128) as i64)
    }

    /// The picture of frame `i`, RGBA at the export size.
    pub fn frame(&mut self, i: i64) -> Result<Vec<u8>, String> {
        let t = self.frame_time(i);
        self.renderer.render(&self.timeline, t, self.width, self.height).map(|f| f.data).map_err(|e| e.to_string())
    }

    /// Measures the loudness (the sound must have been given to the media
    /// layer first), so the sound comes out at the same level as desktop exports.
    pub fn prepare_sound(&mut self) -> Result<(), String> {
        let master = Master::new(&self.timeline, self.sample_rate, Some(qassa_engine::loudness::TARGET_LUFS), &mut |_| true).map_err(|e| e.to_string())?;
        self.master = Some(master);
        Ok(())
    }

    /// The sound under frame `i` (interleaved stereo).
    pub fn sound(&mut self, i: i64) -> Vec<f32> {
        let duration = self.timeline.duration();
        let a = to_samples(self.frame_time(i), self.sample_rate);
        let b = to_samples(self.frame_time(i + 1).min(duration), self.sample_rate);
        let mut out = vec![0.0; ((b - a).max(0) * 2) as usize];
        if let Some(m) = &mut self.master {
            m.mix(a, &mut out);
        }
        out
    }
}

mod wasm;

#[cfg(test)]
mod tests {
    use super::*;
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn picture(path: &str) -> WebMedia {
        let m = WebMedia { kind: AssetKind::Image, duration: 0.0, width: 8, height: 8, fps: None, has_audio: false };
        qassa_media::register(path, m.info());
        qassa_media::push_frame(path, Time::ZERO, 8, 8, vec![255; 8 * 8 * 4]);
        m
    }

    #[test]
    fn import_edit_undo_and_draw() {
        let mut s = Session::new();
        picture("/web/1/a.png");
        s.import(&["/web/1/a.png".to_string()]).unwrap();
        let snap = s.snapshot();
        assert_eq!(snap.timeline.assets.len(), 1);
        assert!(snap.dirty);
        let bytes = s.render(Time::ZERO, 64, 64).unwrap();
        let w = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        let h = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        assert_eq!(bytes.len(), 8 + (w * h * 4) as usize);
        assert!(s.undo());
        assert!(s.snapshot().timeline.assets.is_empty());
    }

    #[test]
    fn saving_and_loading_keeps_the_project() {
        let mut s = Session::new();
        picture("/web/1/b.png");
        s.import(&["/web/1/b.png".to_string()]).unwrap();
        let json = s.timeline_json();
        s.saved_as("p1".into());
        assert!(!s.snapshot().dirty);
        let mut t = Session::new();
        t.load(&json, Some("p1".into())).unwrap();
        assert_eq!(t.snapshot().timeline.assets.len(), 1);
        assert_eq!(t.snapshot().project_path.as_deref(), Some("p1"));
    }

    #[test]
    fn export_draws_every_frame() {
        let mut s = Session::new();
        picture("/web/1/c.png");
        s.import(&["/web/1/c.png".to_string()]).unwrap();
        let mut ex = Exporter::new(s.timeline(), Some((64, 64))).unwrap();
        assert!(ex.frames > 0);
        assert_eq!(ex.frame(0).unwrap().len(), (ex.width * ex.height * 4) as usize);
        ex.prepare_sound().unwrap();
        assert!(!ex.sound(0).is_empty());
    }

    #[test]
    fn a_chat_request_becomes_a_plan() {
        let plan = Session::new().chat_plan("make it vertical and add calm music");
        assert_eq!(plan.steps.iter().map(|s| s.tool.as_str()).collect::<Vec<_>>(), ["vertical", "music"]);
        assert!(!Session::chat_diagnose("the sound is too quiet").topics.is_empty());
        assert!(!Session::chat_diagnose("hmm").topics.is_empty());
    }

    #[test]
    fn an_idea_becomes_a_video_in_one_undo_step() {
        let mut s = Session::new();
        picture("/web/1/card.png");
        let video: TextVideo = serde_json::from_str(
            r#"{"cards":[{"kind":"hook","spoken":"Three tips for sleep","onScreen":"3 tips"},{"kind":"cta","spoken":"Save this one","onScreen":""}],"voice":null,"background":0,"speed":1.0,"lang":"en"}"#,
        )
        .unwrap();
        s.idea_text_video(&video, &["/web/1/card.png".to_owned()]).unwrap();
        assert!(s.snapshot().timeline.tracks.iter().any(|t| !t.clips.is_empty()));
        s.make_vertical().unwrap();
        assert_eq!(s.snapshot().timeline.settings.height, 1920);
        assert!(s.undo());
        assert!(s.undo());
        assert!(s.snapshot().timeline.tracks.iter().all(|t| t.clips.is_empty()));
        assert_eq!(card_picture(8, 8, 0, 1).len(), 8 + 8 * 8 * 4);
        assert!(music_wav(qassa_music::Mood::Calm, 2.0, 1).starts_with(b"RIFF"));
    }

    #[test]
    fn an_empty_video_does_not_export() {
        assert!(Exporter::new(&Timeline::default(), None).is_err());
    }
}
