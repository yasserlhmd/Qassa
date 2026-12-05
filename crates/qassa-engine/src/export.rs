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
    /// The video can't be made that small; the number is the least, in MB.
    #[error("this video needs at least {0} MB")]
    TooSmall(u32),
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
        ExportOptions { quality: VideoQuality::default(), size: None, loudness: Some(crate::loudness::TARGET_LUFS) }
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

/// How to make a video fit a file size: bit rates and the size of the
/// picture's short side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizePlan {
    pub video_bps: u64,
    pub audio_bps: u32,
    /// The short side, lowered from the asked size when the bits would be too
    /// few for it to look good.
    pub short: u32,
}

/// Lowest video bit rate worth making.
const MIN_VIDEO_BPS: u64 = 120_000;
/// Below this many bits per pixel a picture turns blocky, so a smaller one looks better.
const MIN_BITS_PER_PIXEL: f64 = 0.035;

/// Bit rates and picture size for a file of at most `target_bytes`, or
/// `None` when even the smallest picture would not fit.
pub fn size_plan(target_bytes: u64, seconds: f64, width: u32, height: u32, fps: f64) -> Option<SizePlan> {
    let seconds = seconds.max(0.1);
    // A little room for the MP4's own bytes and the encoder missing its aim.
    let total = target_bytes as f64 * 8.0 * 0.93 / seconds;
    let audio_bps: u32 = if total >= 1_500_000.0 {
        128_000
    } else if total >= 400_000.0 {
        96_000
    } else {
        64_000
    };
    let video_bps = total - audio_bps as f64;
    if video_bps < MIN_VIDEO_BPS as f64 {
        return None;
    }
    let long_per_short = width.max(height) as f64 / width.min(height).max(1) as f64;
    let bits_per_pixel = |short: u32| video_bps / (short as f64 * short as f64 * long_per_short * fps.max(1.0));
    let mut short = width.min(height);
    for step in [1080, 720, 480, 360] {
        if bits_per_pixel(short) >= MIN_BITS_PER_PIXEL {
            break;
        }
        short = short.min(step);
    }
    Some(SizePlan { video_bps: video_bps as u64, audio_bps, short })
}

/// The least file size, in whole MB, a video of `seconds` can be made in.
pub fn least_megabytes(seconds: f64) -> u32 {
    ((MIN_VIDEO_BPS + 64_000) as f64 * seconds.max(0.1) / 8.0 / 0.93 / 1_000_000.0).ceil() as u32
}

/// Exports like [`export`], but at most `target_bytes` big: a lower bit
/// rate, and a smaller picture when that looks better. If the file still
/// comes out too big, it is made once more with less.
pub fn export_to_size(
    timeline: &Timeline,
    path: impl AsRef<Path>,
    options: ExportOptions,
    target_bytes: u64,
    mut progress: impl FnMut(f32) -> bool,
) -> Result<SizePlan, ExportError> {
    let path = path.as_ref();
    let (w, h) = options.size.unwrap_or((timeline.settings.width, timeline.settings.height));
    let seconds = timeline.duration().as_seconds();
    let fps = timeline.settings.fps.num as f64 / timeline.settings.fps.den.max(1) as f64;
    let mut plan = size_plan(target_bytes, seconds, w, h, fps).ok_or(ExportError::TooSmall(least_megabytes(seconds)))?;
    let scale = plan.short as f64 / w.min(h).max(1) as f64;
    let size = ((w as f64 * scale / 2.0).round() as u32 * 2, (h as f64 * scale / 2.0).round() as u32 * 2);
    const TRIES: usize = 3;
    for attempt in 0..TRIES {
        // The software encoder keeps to a bit rate most closely.
        let quality = VideoQuality { bitrate: Some(plan.video_bps), audio_bitrate: Some(plan.audio_bps), hardware: false, ..options.quality };
        let half = |p: f32| if attempt == 0 { p * 0.9 } else { 0.9 + p * 0.05 };
        export(timeline, path, ExportOptions { quality, size: Some(size), ..options }, |p| progress(half(p)))?;
        let made = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if made <= target_bytes || attempt + 1 == TRIES {
            break;
        }
        let less = target_bytes as f64 / made as f64 * 0.95;
        let video = (plan.video_bps as f64 + plan.audio_bps as f64) * less - plan.audio_bps as f64;
        plan.video_bps = (video as u64).max(MIN_VIDEO_BPS);
    }
    progress(1.0);
    Ok(plan)
}

/// Renders `timeline` to `path` at the project's size, frame rate and
/// sample rate. `progress` gets a fraction from 0 to 1 after each frame
/// and returns false to cancel, in which case the partial file is deleted.
///
/// The video is written to `<path>.part` and only renamed over `path` once
/// it is whole, so a file already there (even one of the videos being used)
/// is never emptied by a failed or cancelled export, and a hard link to an
/// earlier export keeps its own copy.
pub fn export(timeline: &Timeline, path: impl AsRef<Path>, options: ExportOptions, mut progress: impl FnMut(f32) -> bool) -> Result<(), ExportError> {
    let path = path.as_ref();
    let timeline = &resized(timeline, options.size);
    let duration = timeline.duration();
    if duration <= Time::ZERO {
        return Err(ExportError::Empty);
    }
    let s = &timeline.settings;
    let (num, den) = (s.fps.num, s.fps.den);
    // Time of frame i, exactly: i * den / num seconds.
    let frame_time = |i: i64| Time((i as i128 * TICKS_PER_SECOND as i128 * den as i128 / num as i128) as i64);
    let mut frames = 0;
    while frame_time(frames) < duration {
        frames += 1;
    }

    // Voices set to be cleaned are cleaned now if that hasn't happened yet.
    for track in timeline.tracks.iter().filter(|t| !t.muted) {
        for clip in track.clips.iter().filter(|c| c.clean_voice) {
            if let Some(asset) = timeline.assets.get(&clip.asset) {
                if asset.has_audio && !crate::voice::is_ready(asset, clip.voice) {
                    crate::voice::prepare(asset, clip.voice, &mut |_| progress(0.0)).map_err(|e| match e {
                        EngineError::Cancelled => ExportError::Cancelled,
                        e => e.into(),
                    })?;
                }
            }
        }
    }

    let part = part_path(path);
    let result = (|| {
        let mut writer = Mp4Writer::create(&part, s.width, s.height, (num as i32, den as i32), s.sample_rate, options.quality)?;
        // Measuring the loudness is the first tenth of the progress bar.
        let mut mixer = Master::new(timeline, s.sample_rate, options.loudness, &mut |p| progress(p * 0.1))?;
        let mut audio = Vec::new();
        // Pictures are drawn on their own thread, a few frames ahead, while
        // this one converts and encodes: the two overlap instead of taking turns.
        std::thread::scope(|scope| -> Result<(), ExportError> {
            let (tx, rx) = std::sync::mpsc::sync_channel::<Result<qassa_media::RgbaFrame, EngineError>>(3);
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
        std::fs::rename(&part, path).map_err(|e| EngineError::File { path: path.display().to_string(), message: e.to_string() })?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Where a video is written before it is whole: "name.mp4.part" beside it.
pub fn part_path(path: &Path) -> std::path::PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "video.mp4".into());
    name.push(".part");
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_file_sits_beside_the_video() {
        assert_eq!(part_path(Path::new("/x/My video.mp4")), Path::new("/x/My video.mp4.part"));
        assert_eq!(part_path(Path::new("a.mp4")), Path::new("a.mp4.part"));
    }
}
