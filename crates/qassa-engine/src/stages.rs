//! 3D scenes on the picture: gathers what a scene needs (the voice each
//! character speaks with, pictures, 3D files), keeps them once read, and
//! draws the scene over the frame with `qassa-stage`.

use qassa_media::{AudioDecoder, RgbaFrame, VideoDecoder};
use qassa_stage::{Inputs, Model, Texture, VoiceNow, VoiceTrack};
use qassa_timeline::{Id, Stage, Time, Timeline};
use std::collections::HashMap;
use std::sync::Arc;

/// Sound is read at this rate to measure loudness for the lips.
const VOICE_RATE: u32 = 16_000;
/// Longest voice measured, so a long file cannot stall a frame.
const MAX_VOICE_SECONDS: i64 = 60 * 60;
/// Pictures used in scenes are read at most this big.
const MAX_PICTURE: u32 = 2048;

#[derive(Default)]
pub struct StagePainter {
    voices: HashMap<Id, Option<Arc<VoiceTrack>>>,
    images: HashMap<String, Option<Arc<Texture>>>,
    models: HashMap<String, Option<Arc<Model>>>,
}

/// What a voice says and how loud it is, from the project's words and the file's sound.
pub fn voice_track(timeline: &Timeline, asset: &Id) -> Option<VoiceTrack> {
    let a = timeline.assets.get(asset)?;
    let words = timeline
        .transcripts
        .get(asset)
        .map(|t| t.words.iter().map(|w| (w.start.as_seconds(), w.end.as_seconds(), w.text.clone())).collect())
        .unwrap_or_default();
    let mut envelope = Vec::new();
    if let Ok(mut dec) = AudioDecoder::for_asset(a, VOICE_RATE) {
        let mut mono: Vec<f32> = Vec::new();
        let mut pos = 0i64;
        let mut buf = vec![0f32; VOICE_RATE as usize * 2];
        while !dec.at_end() && pos < MAX_VOICE_SECONDS * VOICE_RATE as i64 {
            if dec.read(pos, &mut buf).is_err() {
                break;
            }
            mono.extend(buf.as_chunks::<2>().0.iter().map(|p| (p[0] + p[1]) * 0.5));
            pos += VOICE_RATE as i64;
        }
        envelope = qassa_stage::envelope(&mono, VOICE_RATE);
    }
    Some(VoiceTrack { words, envelope })
}

fn texture(path: &str) -> Option<Texture> {
    let mut d = VideoDecoder::open(path).ok()?;
    let f = d.frame_at(Time::ZERO, MAX_PICTURE, MAX_PICTURE).ok()?;
    Some(Texture { width: f.width, height: f.height, data: f.data })
}

impl StagePainter {
    fn voice(&mut self, timeline: &Timeline, asset: &Id) -> Option<Arc<VoiceTrack>> {
        self.voices.entry(asset.clone()).or_insert_with(|| voice_track(timeline, asset).map(Arc::new)).clone()
    }

    /// Forgets a sound's measured voice (its words changed).
    pub fn forget_voice(&mut self, asset: &Id) {
        self.voices.remove(asset);
    }

    /// Draws `stage` as it is at `t` onto `canvas`.
    pub fn paint(&mut self, canvas: &mut RgbaFrame, timeline: &Timeline, stage: &Stage, t: Time) {
        // Voices: the clip each character speaks with, where it plays now.
        let mut tracks: Vec<(Id, Arc<VoiceTrack>, f64)> = Vec::new();
        for f in &stage.figures {
            let Some(clip_id) = &f.voice else { continue };
            let Some((ti, ci)) = timeline.find_clip(clip_id) else { continue };
            let clip = &timeline.tracks[ti].clips[ci];
            let at = if clip.start <= t && t < clip.end() { clip.source_at(t).as_seconds() } else { -1.0 };
            if let Some(track) = self.voice(timeline, &clip.asset) {
                tracks.push((f.id.clone(), track, at));
            }
        }
        let mut inputs = Inputs::default();
        for (id, track, at) in &tracks {
            inputs.voices.insert(id.clone(), VoiceNow { track, at: *at });
        }
        let files = stage.props.iter().filter_map(|p| p.image.clone()).chain(stage.backdrop.clone());
        for file in files {
            if let Some(tex) = self.images.entry(file.clone()).or_insert_with(|| texture(&file).map(Arc::new)).clone() {
                inputs.images.insert(file, tex);
            }
        }
        for file in stage.props.iter().filter_map(|p| p.model.clone()) {
            let m = self.models.entry(file.clone()).or_insert_with(|| Model::open(std::path::Path::new(&file)).ok().map(Arc::new)).clone();
            if let Some(m) = m {
                inputs.models.insert(file, m);
            }
        }
        let (cw, ch) = (canvas.width, canvas.height);
        if stage.is_full() {
            let pic = qassa_stage::render(stage, t, cw, ch, &inputs);
            blend(canvas, &pic.data, pic.width, pic.height, 0, 0);
        } else {
            // See-through: a box of the frame's shape, `size` of its width.
            let w = ((cw as f32 * stage.size).round() as u32).clamp(8, cw * 2);
            let h = ((ch as f32 * stage.size).round() as u32).clamp(8, ch * 2);
            let pic = qassa_stage::render(stage, t, w, h, &inputs);
            let x = (stage.x * cw as f32 - w as f32 / 2.0).round() as i64;
            let y = (stage.y * ch as f32 - h as f32 / 2.0).round() as i64;
            blend(canvas, &pic.data, w, h, x, y);
        }
    }
}

/// Lays straight-alpha `src` (w by h) over `canvas` with its top left at (x, y).
fn blend(canvas: &mut RgbaFrame, src: &[u8], w: u32, h: u32, x: i64, y: i64) {
    let (cw, ch) = (canvas.width as i64, canvas.height as i64);
    for sy in 0..h as i64 {
        let dy = y + sy;
        if dy < 0 || dy >= ch {
            continue;
        }
        for sx in 0..w as i64 {
            let dx = x + sx;
            if dx < 0 || dx >= cw {
                continue;
            }
            let s = ((sy * w as i64 + sx) * 4) as usize;
            let a = src[s + 3] as u32;
            if a == 0 {
                continue;
            }
            let d = ((dy * cw + dx) * 4) as usize;
            for k in 0..3 {
                canvas.data[d + k] = ((src[s + k] as u32 * a + canvas.data[d + k] as u32 * (255 - a) + 127) / 255) as u8;
            }
            canvas.data[d + 3] = 255;
        }
    }
}
