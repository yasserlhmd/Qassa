//! The other things an export can make besides the video: the sound alone,
//! a short GIF, and a still picture for the cover.

use crate::export::resized;
use crate::{to_samples, ExportError, Renderer};
use qassa_media::{AudioWriter, RgbaFrame};
use qassa_timeline::{Time, Timeline, TICKS_PER_SECOND};
use std::path::{Path, PathBuf};

/// The whole mix as MP3 (or M4A when there is no MP3 encoder). Returns
/// where it was written, since the extension may change.
pub fn export_audio(timeline: &Timeline, path: impl AsRef<Path>, mut progress: impl FnMut(f32) -> bool) -> Result<PathBuf, ExportError> {
    let duration = timeline.duration();
    if duration <= Time::ZERO {
        return Err(ExportError::Empty);
    }
    let rate = timeline.settings.sample_rate.max(8000);
    let mut writer = AudioWriter::create(path.as_ref(), rate)?;
    let out = writer.path.clone();
    let result = (|| {
        // Mastered like the video's sound; measuring is the first tenth.
        let mut mixer = crate::loudness::Master::new(timeline, rate, Some(crate::loudness::TARGET_LUFS), &mut |p| progress(p * 0.1))?;
        let total = to_samples(duration, rate);
        let step = rate as i64; // one second at a time
        let mut buf = Vec::new();
        let mut at = 0;
        while at < total {
            let n = step.min(total - at);
            buf.resize(n as usize * 2, 0.0);
            mixer.mix(at, &mut buf);
            writer.write(&buf)?;
            at += n;
            if !progress(0.1 + 0.9 * at as f32 / total as f32) {
                return Err(ExportError::Cancelled);
            }
        }
        writer.finish()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&out);
    }
    result.map(|_| out)
}

/// A looping GIF of `seconds` from `from`, `width` pixels wide at `fps`.
pub fn export_gif(
    timeline: &Timeline,
    path: impl AsRef<Path>,
    from: Time,
    seconds: f64,
    width: u32,
    fps: u32,
    mut progress: impl FnMut(f32) -> bool,
) -> Result<(), ExportError> {
    let duration = timeline.duration();
    if duration <= Time::ZERO {
        return Err(ExportError::Empty);
    }
    let s = &timeline.settings;
    let w = width.min(s.width).max(2) / 2 * 2;
    let h = ((s.height as u64 * w as u64 / s.width.max(1) as u64) as u32).max(2) / 2 * 2;
    let tl = resized(timeline, Some((w, h)));
    let from = if from >= duration { Time::ZERO } else { from };
    let end = (from + Time::from_seconds(seconds)).min(duration);
    let fps = fps.clamp(5, 30);
    let frames = (((end - from).as_seconds() * fps as f64).ceil() as usize).max(1);
    let path = path.as_ref();
    let result = (|| {
        let file = std::fs::File::create(path).map_err(|e| ExportError::Engine(crate::EngineError::Invalid(e.to_string())))?;
        let mut enc = gif::Encoder::new(std::io::BufWriter::new(file), w as u16, h as u16, &[]).map_err(gif_err)?;
        enc.set_repeat(gif::Repeat::Infinite).map_err(gif_err)?;
        let mut renderer = Renderer::default();
        for i in 0..frames {
            let t = from + Time((i as i128 * TICKS_PER_SECOND as i128 / fps as i128) as i64);
            let mut frame = renderer.render(&tl, t, w, h)?;
            let mut gf = gif::Frame::from_rgba_speed(frame.width as u16, frame.height as u16, &mut frame.data, 10);
            gf.delay = (100 / fps) as u16;
            enc.write_frame(&gf).map_err(gif_err)?;
            if !progress((i + 1) as f32 / frames as f32) {
                return Err(ExportError::Cancelled);
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}

fn gif_err(e: gif::EncodingError) -> ExportError {
    ExportError::Engine(crate::EngineError::Invalid(format!("could not write the GIF: {e}")))
}

/// The frame at `t`, full size, as a PNG: a cover picture.
pub fn export_still(timeline: &Timeline, path: impl AsRef<Path>, t: Time) -> Result<(), ExportError> {
    let s = &timeline.settings;
    let frame = Renderer::default().render(timeline, t.min(timeline.duration() - Time(1)).max(Time::ZERO), s.width, s.height)?;
    std::fs::write(path, png(&frame)?).map_err(|e| ExportError::Engine(crate::EngineError::Invalid(e.to_string())))
}

/// A picture as PNG bytes.
pub fn png(frame: &RgbaFrame) -> Result<Vec<u8>, ExportError> {
    let mut pixmap = resvg::tiny_skia::Pixmap::new(frame.width, frame.height)
        .ok_or_else(|| ExportError::Engine(crate::EngineError::Invalid("empty picture".into())))?;
    pixmap.data_mut().copy_from_slice(&frame.data);
    pixmap.encode_png().map_err(|e| ExportError::Engine(crate::EngineError::Invalid(format!("could not save the picture: {e}"))))
}
