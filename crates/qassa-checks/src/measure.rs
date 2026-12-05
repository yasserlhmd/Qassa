//! Gathering the facts from real files. The check works on its own copy of
//! the asset, so the engine stays free for editing while it runs.

use crate::clip::{clip_issues, picture_stats, sound_stats, touches_edge, turned, ClipFacts, ClipReport};
use qassa_engine::faces::FaceFinder;
use qassa_engine::steady::{moved_between, shakiness, SHAKE_RATE, SHAKE_SIZE};
use qassa_engine::{EngineError, EngineResult};
use qassa_media::{AudioDecoder, RgbaFrame, VideoDecoder};
use qassa_timeline::{Asset, AssetKind, Time};

/// Frames looked at for light and faces.
const LOOKS: usize = 6;
/// Their size: plenty for light and for a face that matters.
const LOOK_SIZE: u32 = 360;
/// Stretches measured for shake, and how long each is.
const SHAKE_STRETCHES: usize = 3;
const SHAKE_SECONDS: f64 = 1.5;
/// Sound listened to: this many pieces of this many seconds.
const SOUND_PIECES: i64 = 4;
const SOUND_SECONDS: i64 = 6;
const SOUND_RATE: u32 = 48_000;

fn stopped() -> EngineError {
    EngineError::Cancelled
}

/// Looks at one clip's file quickly (a few frames, a few seconds of sound)
/// and says what is worth fixing. `project` is the video's frame size.
/// `progress` gets 0 to 1 and returns false to stop.
pub fn check_clip(asset: &Asset, project: (u32, u32), progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<ClipReport> {
    let name = std::path::Path::new(&asset.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut facts = ClipFacts { width: asset.width, height: asset.height, ..ClipFacts::default() };
    let length = asset.duration.as_seconds().max(0.0);
    let mut faces_seen_anywhere = false;
    if asset.kind == AssetKind::Video {
        let mut decoder = VideoDecoder::open(&asset.path)?;
        let mut finder = FaceFinder::new();
        // Light and faces, on frames spread over the clip.
        for i in 0..LOOKS {
            let t = Time::from_seconds(length * (i as f64 + 0.5) / LOOKS as f64);
            let frame = decoder.frame_at(t, LOOK_SIZE, LOOK_SIZE)?;
            facts.pictures.push(picture_stats(&frame));
            let faces = finder.face_boxes(&frame);
            if let Some(big) = faces.first() {
                facts.faces_upright += 1;
                faces_seen_anywhere = true;
                if touches_edge(*big) {
                    facts.faces_cut += 1;
                }
            } else {
                for quarter in [90u16, 270] {
                    if !finder.face_boxes(&turned(&frame, quarter)).is_empty() {
                        faces_seen_anywhere = true;
                        match facts.faces_turned.iter_mut().find(|t| t.0 == quarter) {
                            Some(t) => t.1 += 1,
                            None => facts.faces_turned.push((quarter, 1)),
                        }
                        break;
                    }
                }
            }
            if !progress(0.5 * (i + 1) as f32 / LOOKS as f32) {
                return Err(stopped());
            }
        }
        // Shake, on a few short stretches.
        if length >= 0.5 {
            let stretches = if length < SHAKE_SECONDS * 2.0 { 1 } else { SHAKE_STRETCHES };
            let span = SHAKE_SECONDS.min(length);
            let mut worst = 0.0f32;
            for s in 0..stretches {
                let from = (length - span) * (s as f64 + 0.5) / stretches as f64;
                let steps = (span * SHAKE_RATE) as usize;
                let (mut x, mut y) = (0.0f32, 0.0f32);
                let (mut px, mut py) = (Vec::with_capacity(steps), Vec::with_capacity(steps));
                let mut prev: Option<RgbaFrame> = None;
                for i in 0..steps {
                    let frame = decoder.frame_at(Time::from_seconds(from + i as f64 / SHAKE_RATE), SHAKE_SIZE, SHAKE_SIZE)?;
                    if let Some(p) = &prev {
                        if p.time != frame.time {
                            let (dx, dy) = moved_between(p, &frame);
                            x += dx;
                            y += dy;
                        }
                    }
                    px.push(x);
                    py.push(y);
                    prev = Some(frame);
                }
                worst = worst.max(shakiness(&px, &py));
                if !progress(0.5 + 0.3 * (s + 1) as f32 / stretches as f32) {
                    return Err(stopped());
                }
            }
            facts.shake = Some(worst);
        }
    }
    if asset.has_audio {
        let mut dec = AudioDecoder::for_asset(asset, SOUND_RATE)?;
        let total = (length as i64).max(1);
        let pieces = if total <= SOUND_PIECES * SOUND_SECONDS { 1 } else { SOUND_PIECES };
        let piece = SOUND_SECONDS.min(total) * SOUND_RATE as i64;
        let mut all = Vec::with_capacity((pieces * piece * 2) as usize);
        let mut buf = vec![0.0f32; (piece * 2) as usize];
        for p in 0..pieces {
            let start = if pieces == 1 { 0 } else { (total * SOUND_RATE as i64 - piece) * p / (pieces - 1) };
            dec.read(start, &mut buf)?;
            all.extend_from_slice(&buf);
        }
        facts.sound = Some(sound_stats(&all, SOUND_RATE));
    }
    progress(1.0);
    let issues = clip_issues(&facts, project);
    Ok(ClipReport { asset: asset.id.clone(), name, issues, no_faces: asset.kind == AssetKind::Video && !faces_seen_anywhere })
}
