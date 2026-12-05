//! Smooth preview copies. 4K and phone HEVC footage is heavy to decode, so
//! a small, easy-to-seek H.264 copy is made in the background and the
//! preview plays that. Export always reads the original.

use crate::{EngineError, EngineResult};
use qassa_media::{fit, Mp4Writer, VideoDecoder, VideoQuality};
use qassa_timeline::{Asset, AssetKind, Time};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Copies fit in this square: 1280x720 landscape, 720x1280 upright.
pub const SIZE: u32 = 1280;
/// Copies never play faster than this.
const MOST_FPS: f64 = 30.0;

static CACHE: OnceLock<PathBuf> = OnceLock::new();

/// Where copies are kept. Set once at start-up; defaults to a folder in the
/// system's temporary directory.
pub fn set_cache_dir(dir: impl Into<PathBuf>) {
    let dir = dir.into();
    // Copies left half-made when the app last closed.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().ends_with(".part.mp4") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let _ = CACHE.set(dir);
}

/// Whether a video is heavy enough to want a preview copy: bigger than
/// 1080p, or HEVC, AV1, VP9 or ProRes at 720p and up.
pub fn wanted(asset: &Asset) -> bool {
    if asset.kind != AssetKind::Video {
        return false;
    }
    let pixels = asset.width as u64 * asset.height as u64;
    if pixels > 1920 * 1088 {
        return true;
    }
    pixels >= 1280 * 720
        && qassa_media::probe(&asset.path)
            .ok()
            .and_then(|i| i.video_codec)
            .is_some_and(|c| matches!(c.as_str(), "hevc" | "av1" | "vp9" | "prores" | "libdav1d"))
}

/// The copy's file. Its name changes when the original changes.
pub fn path(asset: &Asset) -> PathBuf {
    let fnv = |bytes: &[u8], mut h: u64| {
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        h
    };
    let mut h = fnv(asset.path.as_bytes(), 0xcbf2_9ce4_8422_2325);
    if let Ok(meta) = std::fs::metadata(&asset.path) {
        h = fnv(&meta.len().to_le_bytes(), h);
        if let Ok(m) = meta.modified().map(|m| m.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()) {
            h = fnv(&m.to_le_bytes(), h);
        }
    }
    CACHE.get_or_init(|| std::env::temp_dir().join("qassa-proxies")).join(format!("{h:016x}.mp4"))
}

/// The copy if it is made.
pub fn ready(asset: &Asset) -> Option<PathBuf> {
    let p = path(asset);
    p.exists().then_some(p)
}

/// Makes the copy. `progress` hears how far it got (0 to 1) and stops the
/// work by returning false. The file appears only when complete.
pub fn make(asset: &Asset, mut progress: impl FnMut(f32) -> bool) -> EngineResult<PathBuf> {
    let out = path(asset);
    if out.exists() {
        return Ok(out);
    }
    let dir = out.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| EngineError::File { path: dir.display().to_string(), message: e.to_string() })?;
    let part = out.with_extension("part.mp4");
    let result = write(asset, &part, &mut progress);
    match result {
        Ok(()) => {
            std::fs::rename(&part, &out).map_err(|e| EngineError::File { path: out.display().to_string(), message: e.to_string() })?;
            Ok(out)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

fn write(asset: &Asset, part: &Path, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<()> {
    let mut decoder = VideoDecoder::open(&asset.path)?;
    let (sw, sh) = decoder.source_size();
    let (w, h) = fit(sw, sh, SIZE, SIZE);
    let fps = qassa_media::probe(&asset.path).ok().and_then(|i| i.fps).map_or(MOST_FPS, |r| r.as_f64()).clamp(1.0, MOST_FPS);
    let rate = (fps * 1000.0).round() as i32;
    // Easy to seek: a whole picture every half second.
    let quality = VideoQuality { crf: 23, keyframe_every: Some((fps / 2.0).round().max(1.0) as u32), ..VideoQuality::default() };
    let mut writer = Mp4Writer::create(part, w, h, (rate, 1000), 0, quality)?;
    let frames = (asset.duration.as_seconds() * fps).ceil().max(1.0) as i64;
    for i in 0..frames {
        let frame = decoder.frame_at(Time::from_seconds(i as f64 / fps), w, h)?;
        writer.write_video(&frame, i)?;
        if i % 15 == 0 && !progress(i as f32 / frames as f32) {
            return Err(EngineError::Cancelled);
        }
    }
    writer.finish()?;
    progress(1.0);
    Ok(())
}
