//! Rendering a whole timeline to an MP4 file.

use crate::loudness::Master;
use crate::{to_samples, EngineError, Renderer};
use qassa_media::{Mp4Writer, VideoQuality};
use qassa_timeline::{Time, Timeline, TICKS_PER_SECOND};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("the timeline is empty")]
    Empty,
    #[error("export cancelled")]
    Cancelled,
    #[error(transparent)]
    Engine(#[from] EngineError),
}

impl From<qassa_media::MediaError> for ExportError {
    fn from(e: qassa_media::MediaError) -> Self {
        ExportError::Engine(e.into())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExportOptions {
    pub quality: VideoQuality,
    /// Width and height to render at instead of the project's own (even numbers).
    pub size: Option<(u32, u32)>,
    /// Loudness to master the sound to (LUFS); `None` keeps the mix as it is.
    pub loudness: Option<f32>,
}

impl Default for ExportOptions {
    fn default() -> ExportOptions {
        ExportOptions {
            quality: VideoQuality::default(),
            size: None,
            loudness: Some(crate::loudness::TARGET_LUFS),
        }
    }
}

/// The timeline at another size: the picture is laid out for the new frame
/// the same way (framing, captions and titles scale with it).
pub fn resized(timeline: &Timeline, size: Option<(u32, u32)>) -> Timeline {
    let mut tl = timeline.clone();
    if let Some((w, h)) = size {
        tl.settings.width = (w.max(2) / 2) * 2;
        tl.settings.height = (h.max(2) / 2) * 2;
    }
    tl
}

/// Renders `timeline` to `path` at the project's size, frame rate and
/// sample rate. `progress` gets a fraction from 0 to 1 after each frame
/// and returns false to cancel, in which case the partial file is deleted.
pub fn export(
    timeline: &Timeline,
    path: impl AsRef<Path>,
    options: ExportOptions,
    mut progress: impl FnMut(f32) -> bool,
) -> Result<(), ExportError> {
    let path = path.as_ref();
    let timeline = &resized(timeline, options.size);
    let duration = timeline.duration();
    if duration <= Time::ZERO {
        return Err(ExportError::Empty);
    }
    let s = &timeline.settings;
    let (num, den) = (s.fps.num, s.fps.den);
    // Time of frame i, exactly: i * den / num seconds.
    let frame_time =
        |i: i64| Time((i as i128 * TICKS_PER_SECOND as i128 * den as i128 / num as i128) as i64);
    let mut frames = 0;
    while frame_time(frames) < duration {
        frames += 1;
    }

    // Voices set to be cleaned are cleaned now if that hasn't happened yet.
    for track in timeline.tracks.iter().filter(|t| !t.muted) {
        for clip in track.clips.iter().filter(|c| c.clean_voice) {
            if let Some(asset) = timeline.assets.get(&clip.asset) {
                if asset.has_audio && !crate::voice::is_ready(asset, clip.voice) {
                    crate::voice::prepare(asset, clip.voice, &mut |_| progress(0.0)).map_err(
                        |e| match e {
                            EngineError::Cancelled => ExportError::Cancelled,
                            e => e.into(),
                        },
                    )?;
                }
            }
        }
    }

    let result = (|| {
        let mut writer = Mp4Writer::create(
            path,
            s.width,
            s.height,
            (num as i32, den as i32),
            s.sample_rate,
            options.quality,
        )?;
        // Measuring the loudness is the first tenth of the progress bar.
        let mut mixer = Master::new(timeline, s.sample_rate, options.loudness, &mut |p| {
            progress(p * 0.1)
        })?;
        let mut audio = Vec::new();
        // Pictures are drawn on their own thread, a few frames ahead, while
        // this one converts and encodes: the two overlap instead of taking turns.
        std::thread::scope(|scope| -> Result<(), ExportError> {
            let (tx, rx) =
                std::sync::mpsc::sync_channel::<Result<qassa_media::RgbaFrame, EngineError>>(3);
            scope.spawn(move || {
                let mut renderer = Renderer::default();
                for i in 0..frames {
                    let frame = renderer.render(timeline, frame_time(i), s.width, s.height);
                    let failed = frame.is_err();
                    // A closed channel means the export stopped: stop drawing.
                    if tx.send(frame).is_err() || failed {
                        return;
                    }
                }
            });
            for i in 0..frames {
                let t = frame_time(i);
                let frame = rx.recv().map_err(|_| ExportError::Cancelled)??;
                writer.write_video(&frame, i)?;
                let a = to_samples(t, s.sample_rate);
                let b = to_samples(frame_time(i + 1).min(duration), s.sample_rate);
                audio.resize(((b - a).max(0) * 2) as usize, 0.0);
                mixer.mix(a, &mut audio);
                writer.write_audio(&audio)?;
                if !progress(0.1 + 0.9 * (i + 1) as f32 / frames as f32) {
                    return Err(ExportError::Cancelled);
                }
            }
            Ok(())
        })?;
        writer.finish()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}
