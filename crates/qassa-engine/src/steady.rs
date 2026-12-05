//! Steadying shaky video. The picture's movement from frame to frame is
//! measured once (small grey frames, matched by shifting one over the
//! other), the camera's path is smoothed, and each frame is then moved by
//! the difference and zoomed in a little so the moved edges stay hidden.
//! Only the shake goes: slow pans and walks stay.

use crate::{EngineError, EngineResult};
use qassa_media::{RgbaFrame, VideoDecoder};
use qassa_timeline::{Asset, Time};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The most a frame is moved, as a share of its width or height. The
/// picture is zoomed in by this much on each side to hide the edges.
pub const MARGIN: f32 = 0.06;
/// Frames are measured this many times a second.
const RATE: f64 = 30.0;
/// Measured at this width (and its height in proportion).
const SIZE: u32 = 192;
/// An area whose best match is not at least this much better than the
/// average (in grey levels) is too plain to measure.
const PLAIN: f32 = 1.5;
/// Movement slower than about this many seconds counts as the camera's
/// own path, not shake.
const SMOOTH_SECONDS: f64 = 0.6;

/// How to move a clip's frames to take the shake out: one step per 1/30 s
/// of source time, as shares of the frame's width and height.
#[derive(Clone, Debug, PartialEq)]
pub struct Shake {
    pub dx: Vec<f32>,
    pub dy: Vec<f32>,
}

impl Shake {
    /// The move at source time `t`, between the measured steps.
    pub fn at(&self, t: Time) -> (f32, f32) {
        let n = self.dx.len();
        if n == 0 {
            return (0.0, 0.0);
        }
        let x = (t.as_seconds() * RATE).clamp(0.0, (n - 1) as f64);
        let (i, f) = (x as usize, (x - x.floor()) as f32);
        let j = (i + 1).min(n - 1);
        (self.dx[i] * (1.0 - f) + self.dx[j] * f, self.dy[i] * (1.0 - f) + self.dy[j] * f)
    }

    pub fn save(&self, path: &Path) -> EngineResult<()> {
        let mut bytes = Vec::with_capacity(8 + self.dx.len() * 8);
        bytes.extend_from_slice(b"QSHK");
        bytes.extend_from_slice(&(self.dx.len() as u32).to_le_bytes());
        for (x, y) in self.dx.iter().zip(&self.dy) {
            bytes.extend_from_slice(&x.to_le_bytes());
            bytes.extend_from_slice(&y.to_le_bytes());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| io(path, e))?;
        }
        // Written under another name, then moved: never read half-written.
        let tmp = path.with_extension("part");
        std::fs::write(&tmp, bytes).map_err(|e| io(path, e))?;
        std::fs::rename(&tmp, path).map_err(|e| io(path, e))
    }

    pub fn load(path: &Path) -> Option<Shake> {
        let bytes = std::fs::read(path).ok()?;
        if bytes.get(..4)? != b"QSHK" {
            return None;
        }
        let n = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
        let body = bytes.get(8..8 + n * 8)?;
        let f = |c: &[u8]| f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        let (dx, dy) = body.as_chunks::<8>().0.iter().map(|c| (f(&c[..4]), f(&c[4..]))).unzip();
        Some(Shake { dx, dy })
    }
}

fn io(path: &Path, e: std::io::Error) -> EngineError {
    EngineError::File { path: path.display().to_string(), message: e.to_string() }
}

static CACHE: OnceLock<PathBuf> = OnceLock::new();

/// Where measured shake is kept. Set once at start-up; defaults to a folder
/// in the system's temporary directory.
pub fn set_cache_dir(dir: impl Into<PathBuf>) {
    let _ = CACHE.set(dir.into());
}

/// The file with an asset's measured shake. Its name changes when the
/// original file changes.
pub fn shake_path(asset: &Asset) -> PathBuf {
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
    CACHE.get_or_init(|| std::env::temp_dir().join("qassa-steady")).join(format!("{h:016x}.shake"))
}

/// Measures a whole video's shake. `progress` hears how far it got (0 to 1)
/// and stops the work by returning false.
pub fn measure(asset: &Asset, mut progress: impl FnMut(f32) -> bool) -> EngineResult<Shake> {
    let mut decoder = VideoDecoder::open(&asset.path)?;
    let steps = ((asset.duration.as_seconds() * RATE).ceil() as usize).max(1);
    let mut prev: Option<Grey> = None;
    let mut last_time = None;
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut path_x, mut path_y) = (Vec::with_capacity(steps), Vec::with_capacity(steps));
    for i in 0..steps {
        let frame = decoder.frame_at(Time::from_seconds(i as f64 / RATE), SIZE, SIZE)?;
        // The same frame shown again (a slower video) has not moved.
        if last_time != Some(frame.time) {
            let grey = Grey::of(&frame);
            if let Some(p) = &prev {
                let (dx, dy) = grey.moved_from(p);
                x += dx / grey.w as f32;
                y += dy / grey.h as f32;
            }
            prev = Some(grey);
            last_time = Some(frame.time);
        }
        path_x.push(x);
        path_y.push(y);
        if i % 15 == 0 && !progress(i as f32 / steps as f32) {
            return Err(EngineError::Cancelled);
        }
    }
    progress(1.0);
    Ok(steady(&path_x, &path_y))
}

/// From where the picture's content was at each step to how to move it.
pub fn steady(path_x: &[f32], path_y: &[f32]) -> Shake {
    let correct = |path: &[f32]| -> Vec<f32> {
        let smooth = gaussian(path, (SMOOTH_SECONDS * RATE) as f32);
        path.iter().zip(smooth).map(|(p, s)| (s - p).clamp(-MARGIN, MARGIN)).collect()
    };
    Shake { dx: correct(path_x), dy: correct(path_y) }
}

/// A Gaussian-smoothed copy. Past the ends the path is mirrored through its
/// end point, so a steady pan or drift stays straight right to the edges.
fn gaussian(v: &[f32], sigma: f32) -> Vec<f32> {
    let n = v.len() as isize;
    if n == 0 {
        return Vec::new();
    }
    let r = (sigma * 3.0).ceil() as isize;
    let weights: Vec<f32> = (-r..=r).map(|k| (-(k as f32).powi(2) / (2.0 * sigma * sigma)).exp()).collect();
    let at = |j: isize| -> f32 {
        if j < 0 {
            2.0 * v[0] - v[(-j).min(n - 1) as usize]
        } else if j >= n {
            2.0 * v[(n - 1) as usize] - v[(2 * (n - 1) - j).max(0) as usize]
        } else {
            v[j as usize]
        }
    };
    (0..n)
        .map(|i| {
            let (mut sum, mut total) = (0.0, 0.0);
            for (k, w) in (-r..=r).zip(&weights) {
                sum += at(i + k) * w;
                total += w;
            }
            sum / total
        })
        .collect()
}

/// A small grey picture to match against the next one.
struct Grey {
    w: usize,
    h: usize,
    px: Vec<f32>,
}

impl Grey {
    fn of(f: &RgbaFrame) -> Grey {
        let px = f.data.as_chunks::<4>().0.iter().map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).collect();
        Grey { w: f.width as usize, h: f.height as usize, px }
    }

    fn half(&self) -> Grey {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let a = |dx: usize, dy: usize| self.px[(2 * y + dy) * self.w + 2 * x + dx];
                px.push((a(0, 0) + a(1, 0) + a(0, 1) + a(1, 1)) / 4.0);
            }
        }
        Grey { w, h, px }
    }

    /// How different this picture is from `prev` moved by (`dx`, `dy`),
    /// over the area `x0..x1` x `y0..y1` (which stays inside both).
    fn cost_in(&self, prev: &Grey, dx: isize, dy: isize, (x0, x1, y0, y1): (isize, isize, isize, isize)) -> f32 {
        let w = self.w as isize;
        let mut sum = 0.0f32;
        for y in y0..y1 {
            let row = (y * w) as usize;
            let prow = ((y - dy) * w - dx) as usize;
            for x in x0 as usize..x1 as usize {
                sum += (self.px[row + x] - prev.px[prow + x]).abs();
            }
        }
        sum / ((x1 - x0) * (y1 - y0)).max(1) as f32
    }

    /// The (`dx`, `dy`) within `range` of `around` that matches best in
    /// `area`, between pixels. None when the area is too plain to tell (a
    /// flat wall matches anywhere).
    fn best_in(&self, prev: &Grey, around: (isize, isize), range: isize, area: (isize, isize, isize, isize)) -> Option<(f32, f32)> {
        // Ties go to the smallest move.
        let mut best = (around.0, around.1, self.cost_in(prev, around.0, around.1, area));
        let (mut total, mut count) = (0.0f32, 0u32);
        for dy in around.1 - range..=around.1 + range {
            for dx in around.0 - range..=around.0 + range {
                let c = self.cost_in(prev, dx, dy, area);
                total += c;
                count += 1;
                if c < best.2 - 1e-4 {
                    best = (dx, dy, c);
                }
            }
        }
        if total / count as f32 - best.2 < PLAIN {
            return None;
        }
        // Between pixels: the low point of a parabola through the neighbours.
        let (dx, dy, c0) = best;
        let sub = |m: f32, p: f32| {
            let d = m + p - 2.0 * c0;
            if d > 1e-6 {
                ((m - p) / (2.0 * d)).clamp(-0.5, 0.5)
            } else {
                0.0
            }
        };
        let sx = sub(self.cost_in(prev, dx - 1, dy, area), self.cost_in(prev, dx + 1, dy, area));
        let sy = sub(self.cost_in(prev, dx, dy - 1, area), self.cost_in(prev, dx, dy + 1, area));
        Some((dx as f32 + sx, dy as f32 + sy))
    }

    /// How far the content moved since `prev`, in this picture's pixels.
    /// Found roughly over the whole picture at half size, then finely in
    /// sixteen patches; the middle answer wins, so a person moving in part
    /// of the picture does not count as the camera moving.
    fn moved_from(&self, prev: &Grey) -> (f32, f32) {
        let (a, b) = (self.half(), prev.half());
        let reach = ((a.w.min(a.h) as f32 * MARGIN * 1.6) as isize).max(2);
        let e = reach + 1;
        let Some((cx, cy)) = a.best_in(&b, (0, 0), reach, (e, a.w as isize - e, e, a.h as isize - e)) else {
            return (0.0, 0.0);
        };
        let around = ((cx * 2.0).round() as isize, (cy * 2.0).round() as isize);
        let edge = 2 * reach + 4;
        let (w, h) = (self.w as isize - 2 * edge, self.h as isize - 2 * edge);
        let mut xs = Vec::with_capacity(16);
        let mut ys = Vec::with_capacity(16);
        for j in 0..4 {
            for i in 0..4 {
                let area = (edge + w * i / 4, edge + w * (i + 1) / 4, edge + h * j / 4, edge + h * (j + 1) / 4);
                if let Some((x, y)) = self.best_in(prev, around, 2, area) {
                    xs.push(x);
                    ys.push(y);
                }
            }
        }
        if xs.is_empty() {
            return (cx * 2.0, cy * 2.0);
        }
        xs.sort_by(f32::total_cmp);
        ys.sort_by(f32::total_cmp);
        let mid = |v: &[f32]| if v.len() % 2 == 1 { v[v.len() / 2] } else { (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2.0 };
        (mid(&xs), mid(&ys))
    }
}

// --- Clip check (v1.7): measuring shake on a few seconds, for the import check. ---

/// How far the picture's content moved from `prev` to `next` (frames of the
/// same size), as shares of the width and height. Used to measure shake on
/// a few short stretches of a clip, without measuring all of it.
pub fn moved_between(prev: &RgbaFrame, next: &RgbaFrame) -> (f32, f32) {
    let (a, b) = (Grey::of(prev), Grey::of(next));
    if a.w != b.w || a.h != b.h || a.w < 32 || a.h < 32 {
        return (0.0, 0.0);
    }
    let (dx, dy) = b.moved_from(&a);
    (dx / b.w as f32, dy / b.h as f32)
}

/// How shaky a camera path is (steps 1/30 s apart, shares of the frame):
/// the typical size of the move steadying would make, ignoring slow pans.
pub fn shakiness(path_x: &[f32], path_y: &[f32]) -> f32 {
    if path_x.len() < 3 {
        return 0.0;
    }
    let s = steady(path_x, path_y);
    let sum: f32 = s.dx.iter().zip(&s.dy).map(|(x, y)| x * x + y * y).sum();
    (sum / s.dx.len() as f32).sqrt()
}

/// Measured at this width for [`moved_between`]; frames for it are asked at this size.
pub const SHAKE_SIZE: u32 = SIZE;
/// Steps a second of a camera path for [`shakiness`].
pub const SHAKE_RATE: f64 = RATE;

/// Moves `frame` by (`dx`, `dy`) shares of its size and zooms it in to hide
/// the edges.
pub fn apply(frame: &mut RgbaFrame, dx: f32, dy: f32) {
    let (w, h) = (frame.width as usize, frame.height as usize);
    if w < 2 || h < 2 {
        return;
    }
    let zoom = 1.0 / (1.0 - 2.0 * MARGIN);
    let src = std::mem::take(&mut frame.data);
    let mut out = vec![0u8; src.len()];
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    for y in 0..h {
        let sy = ((y as f32 + 0.5 - cy) / zoom + cy - dy * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (y0, fy) = (sy as usize, sy.fract());
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..w {
            let sx = ((x as f32 + 0.5 - cx) / zoom + cx - dx * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
            let (x0, fx) = (sx as usize, sx.fract());
            let x1 = (x0 + 1).min(w - 1);
            let o = (y * w + x) * 4;
            for c in 0..4 {
                let p = |xx: usize, yy: usize| src[(yy * w + xx) * 4 + c] as f32;
                let v = (p(x0, y0) * (1.0 - fx) + p(x1, y0) * fx) * (1.0 - fy) + (p(x0, y1) * (1.0 - fx) + p(x1, y1) * fx) * fy;
                out[o + c] = v.round() as u8;
            }
        }
    }
    frame.data = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A textured picture, its content moved by (`ox`, `oy`) pixels.
    fn scene(w: usize, h: usize, ox: f32, oy: f32) -> Grey {
        let px = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32 - ox, (i / w) as f32 - oy);
                128.0 + 60.0 * (x * 0.21).sin() * (y * 0.17).cos() + 40.0 * ((x + 2.0 * y) * 0.07).sin()
            })
            .collect();
        Grey { w, h, px }
    }

    #[test]
    fn finds_how_far_the_picture_moved() {
        let a = scene(192, 108, 0.0, 0.0);
        for (ox, oy) in [(3.0, -2.0), (-7.0, 4.0), (1.5, 0.5), (0.0, 0.0)] {
            let b = scene(192, 108, ox, oy);
            let (dx, dy) = b.moved_from(&a);
            assert!((dx - ox).abs() < 0.35 && (dy - oy).abs() < 0.35, "moved ({ox}, {oy}), found ({dx}, {dy})");
        }
    }

    #[test]
    fn shake_goes_and_a_slow_pan_stays() {
        // A slow pan to the right with a fast jitter on top.
        let n = 240;
        let jitter = |i: usize| if i.is_multiple_of(2) { 0.01 } else { -0.01 };
        let path_x: Vec<f32> = (0..n).map(|i| i as f32 * 0.001 + jitter(i)).collect();
        let path_y: Vec<f32> = (0..n).map(jitter).collect();
        let s = steady(&path_x, &path_y);
        // The move undoes the jitter...
        for i in 40..200 {
            assert!((s.dx[i] + jitter(i)).abs() < 0.002, "{i}: {} vs {}", s.dx[i], jitter(i));
            assert!((s.dy[i] + jitter(i)).abs() < 0.002);
        }
        // ...and the pan itself is kept, near the ends too.
        assert!(s.dx.iter().zip(0..).all(|(d, i)| (d + jitter(i)).abs() < 0.012), "{:?}", s.dx);
    }

    #[test]
    fn saved_shake_reads_back_and_moves_frames() {
        let s = Shake { dx: vec![0.0, 0.02, -0.01], dy: vec![0.01, 0.0, 0.03] };
        let path = std::env::temp_dir().join(format!("qassa-shake-test-{}.shake", std::process::id()));
        s.save(&path).unwrap();
        assert_eq!(Shake::load(&path), Some(s.clone()));
        std::fs::remove_file(&path).unwrap();
        let (x, y) = s.at(Time::from_seconds(1.5 / RATE));
        assert!((x - 0.005).abs() < 1e-6 && (y - 0.015).abs() < 1e-6);

        // A bright dot moves right when the frame is moved right.
        let (w, h) = (100u32, 100u32);
        let mut f = RgbaFrame { width: w, height: h, data: vec![0; (w * h * 4) as usize], time: Time::ZERO };
        let at = |f: &RgbaFrame| (0..(w * h) as usize).max_by_key(|&i| f.data[i * 4]).map(|i| (i % w as usize, i / w as usize)).unwrap();
        for y in 48..52 {
            for x in 48..52 {
                f.data[(y * w as usize + x) * 4] = 255;
            }
        }
        apply(&mut f, 0.1, 0.0);
        let (x, y) = at(&f);
        assert!(x > 55 && (45..55).contains(&y), "dot at ({x}, {y})");
    }
}
