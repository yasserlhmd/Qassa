//! Mask tracks: the person found in every frame of a file, made once and
//! kept in a cache folder. Each mask is small (the model's size) and stored
//! compressed; a minute of video is a few megabytes.
//!
//! File layout: "QASSAMSK1", frame count (u32), then per frame its source
//! time (i64 flicks), width and height (u32), length (u32) and the deflated
//! 8-bit alpha.

use crate::{Matter, MatteError, MatteResult};
use qassa_media::{RgbaFrame, VideoDecoder};
use qassa_timeline::{Asset, AssetKind, Time, TICKS_PER_SECOND};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

// The old name stays in the file format, so masks made before the rename still load.
const MAGIC: &[u8; 8] = b"SARDMSK1";

static CACHE: OnceLock<PathBuf> = OnceLock::new();

/// Where mask tracks are kept. Set once at start-up; defaults to a folder
/// in the system's temporary directory.
pub fn set_cache_dir(dir: impl Into<PathBuf>) {
    let _ = CACHE.set(dir.into());
}

fn cache_dir() -> &'static Path {
    CACHE.get_or_init(|| std::env::temp_dir().join("qassa-masks"))
}

fn fnv(bytes: &[u8], mut h: u64) -> u64 {
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// The mask track's file for an asset. Its name changes when the file does.
pub fn mask_path(asset: &Asset) -> PathBuf {
    let mut h = fnv(asset.path.as_bytes(), 0xcbf2_9ce4_8422_2325);
    if let Ok(meta) = fs::metadata(&asset.path) {
        h = fnv(&meta.len().to_le_bytes(), h);
        if let Ok(m) = meta.modified().map(|m| m.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()) {
            h = fnv(&m.to_le_bytes(), h);
        }
    }
    cache_dir().join(format!("{h:016x}.mask"))
}

/// One frame's mask: how much each pixel is the person, 0..255.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

impl Mask {
    /// The mask at (`x`, `y`) given as fractions of the picture, smoothly
    /// between pixels.
    pub fn sample(&self, fx: f32, fy: f32) -> f32 {
        let (w, h) = (self.width as usize, self.height as usize);
        let x = (fx * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (fy * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let a = |xx: usize, yy: usize| self.alpha[yy * w + xx] as f32;
        let top = a(x0, y0) * (1.0 - tx) + a(x1, y0) * tx;
        let bottom = a(x0, y1) * (1.0 - tx) + a(x1, y1) * tx;
        (top * (1.0 - ty) + bottom * ty) / 255.0
    }
}

/// A loaded mask track. Frames stay compressed until asked for.
pub struct MaskTrack {
    frames: Vec<(Time, u32, u32, Vec<u8>)>,
    /// The last frame unpacked, as it is often asked for again.
    last: Option<(usize, Mask)>,
}

impl MaskTrack {
    pub fn open(path: &Path) -> MatteResult<MaskTrack> {
        let mut bytes = Vec::new();
        File::open(path).and_then(|mut f| f.read_to_end(&mut bytes)).map_err(|e| MatteError::Disk(format!("{}: {e}", path.display())))?;
        let bad = || MatteError::Disk(format!("{} is damaged", path.display()));
        if bytes.len() < 12 || &bytes[..8] != MAGIC {
            return Err(bad());
        }
        let mut at = 8;
        let mut take = |n: usize| -> MatteResult<&[u8]> {
            let s = bytes.get(at..at + n).ok_or_else(bad)?;
            at += n;
            Ok(s)
        };
        let count = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let mut frames = Vec::with_capacity(count);
        for _ in 0..count {
            let t = Time(i64::from_le_bytes(take(8)?.try_into().unwrap()));
            let w = u32::from_le_bytes(take(4)?.try_into().unwrap());
            let h = u32::from_le_bytes(take(4)?.try_into().unwrap());
            let n = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
            frames.push((t, w, h, take(n)?.to_vec()));
        }
        Ok(MaskTrack { frames, last: None })
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// The mask of the frame showing at source time `t`.
    pub fn mask_at(&mut self, t: Time) -> Option<&Mask> {
        if self.frames.is_empty() {
            return None;
        }
        let i = self.frames.partition_point(|f| f.0 <= t).saturating_sub(1);
        if self.last.as_ref().map(|l| l.0) != Some(i) {
            let (_, w, h, packed) = &self.frames[i];
            let alpha = miniz_oxide::inflate::decompress_to_vec(packed).ok()?;
            if alpha.len() != (*w * *h) as usize {
                return None;
            }
            self.last = Some((i, Mask { width: *w, height: *h, alpha }));
        }
        self.last.as_ref().map(|l| &l.1)
    }
}

/// Finds the person in every frame of `asset` with the model at `model`
/// and writes its mask track. `progress(0..1)` returns false to stop.
/// Does nothing if the track is there already.
pub fn prepare(asset: &Asset, model: &Path, progress: &mut dyn FnMut(f32) -> bool) -> MatteResult<PathBuf> {
    let target = mask_path(asset);
    if target.exists() {
        return Ok(target);
    }
    fs::create_dir_all(cache_dir())?;
    let (mw, mh) = Matter::size_for(asset.width.max(1), asset.height.max(1));
    let mut matter = Matter::new(model, mw, mh)?;
    let mut decoder = VideoDecoder::open(&asset.path)?;
    let fps = qassa_media::probe(&asset.path)
        .ok()
        .and_then(|i| i.fps)
        .map(|r| r.num as f64 / r.den as f64)
        .filter(|f| *f > 1.0 && *f < 240.0)
        .unwrap_or(30.0);
    let step = Time((TICKS_PER_SECOND as f64 / fps).round() as i64);
    let count = if asset.kind == AssetKind::Image { 1 } else { ((asset.duration.0 as f64 / step.0 as f64).ceil() as usize).max(1) };

    let mut frames: Vec<(Time, u32, u32, Vec<u8>)> = Vec::with_capacity(count);
    let mut last_time: Option<Time> = None;
    for i in 0..count {
        let frame = decoder.frame_at(Time(step.0 * i as i64), mw * 2, mh * 2)?;
        if last_time == Some(frame.time) {
            continue;
        }
        last_time = Some(frame.time);
        let small = resize(&frame, mw, mh);
        let (w, h, alpha) = matter.mask(&small)?;
        frames.push((frame.time, w, h, miniz_oxide::deflate::compress_to_vec(&alpha, 6)));
        if !progress((i + 1) as f32 / count as f32) {
            return Err(MatteError::Cancelled);
        }
    }
    let part = target.with_extension("part");
    {
        let mut out = BufWriter::new(File::create(&part)?);
        out.write_all(MAGIC)?;
        out.write_all(&(frames.len() as u32).to_le_bytes())?;
        for (t, w, h, packed) in &frames {
            out.write_all(&t.0.to_le_bytes())?;
            out.write_all(&w.to_le_bytes())?;
            out.write_all(&h.to_le_bytes())?;
            out.write_all(&(packed.len() as u32).to_le_bytes())?;
            out.write_all(packed)?;
        }
        out.flush()?;
    }
    fs::rename(&part, &target)?;
    Ok(target)
}

/// Area-averaged resize to exactly `w` x `h` (the model needs an exact size).
fn resize(src: &RgbaFrame, w: u32, h: u32) -> RgbaFrame {
    let (sw, sh) = (src.width as usize, src.height as usize);
    let (w, h) = (w as usize, h as usize);
    let mut data = vec![255u8; w * h * 4];
    for y in 0..h {
        let y0 = y * sh / h;
        let y1 = ((y + 1) * sh / h).max(y0 + 1).min(sh);
        for x in 0..w {
            let x0 = x * sw / w;
            let x1 = ((x + 1) * sw / w).max(x0 + 1).min(sw);
            let mut sum = [0u32; 3];
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = (yy * sw + xx) * 4;
                    for c in 0..3 {
                        sum[c] += src.data[i + c] as u32;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let o = (y * w + x) * 4;
            for c in 0..3 {
                data[o + c] = (sum[c] / n) as u8;
            }
        }
    }
    RgbaFrame { width: w as u32, height: h as u32, data, time: src.time }
}
