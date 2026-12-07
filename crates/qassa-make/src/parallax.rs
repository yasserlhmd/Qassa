//! Depth motion (2.5D): a camera moving through a still photo. Each pixel
//! moves by how near it is, so near things slide and grow more than far
//! ones, as when a real camera moves.
//!
//! Every output pixel looks back into the photo ("where did this come
//! from?"): since how far a pixel moves depends on its own depth, that place
//! is found in a few steps, each using the depth where the last one landed.
//! The photo is shown a little larger than the frame (`OVERSCAN`), and no
//! move goes further than that margin, so its edges never come into view.

use crate::{MakeError, MakeResult};
use qassa_media::{Mp4Writer, RgbaFrame, VideoQuality};
use qassa_timeline::Time;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// How near each part of a picture is: 0 far away, 1 nearest.
#[derive(Clone, Debug, PartialEq)]
pub struct DepthMap {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

impl DepthMap {
    /// From any values where bigger means nearer (what depth models give):
    /// stretched to 0..1, ignoring the most extreme 1% at each end.
    pub fn from_relative(width: u32, height: u32, raw: &[f32]) -> DepthMap {
        let mut sorted: Vec<f32> = raw.iter().copied().filter(|v| v.is_finite()).collect();
        sorted.sort_by(f32::total_cmp);
        let pick = |q: f32| sorted.get(((sorted.len().max(1) - 1) as f32 * q) as usize).copied().unwrap_or(0.0);
        let (lo, hi) = (pick(0.01), pick(0.99));
        let span = (hi - lo).max(1e-6);
        let data = raw.iter().map(|v| if v.is_finite() { ((v - lo) / span).clamp(0.0, 1.0) } else { 0.0 }).collect();
        DepthMap { width, height, data }
    }

    /// Bilinear depth at (x, y) in parts of the picture (0..1).
    pub fn at(&self, x: f32, y: f32) -> f32 {
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 || self.data.len() < w * h {
            return 0.0;
        }
        let fx = (x.clamp(0.0, 1.0) * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
        let fy = (y.clamp(0.0, 1.0) * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (ax, ay) = (fx - x0 as f32, fy - y0 as f32);
        let v = |x: usize, y: usize| self.data[y * w + x];
        let top = v(x0, y0) * (1.0 - ax) + v(x1, y0) * ax;
        let bottom = v(x0, y1) * (1.0 - ax) + v(x1, y1) * ax;
        top * (1.0 - ay) + bottom * ay
    }

    /// Softened edges (a small box blur), so near and far meet without tears.
    pub fn smoothed(&self, radius: usize) -> DepthMap {
        let (w, h) = (self.width as usize, self.height as usize);
        if radius == 0 || w == 0 || h == 0 {
            return self.clone();
        }
        let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
            let mut out = vec![0.0; w * h];
            for y in 0..h {
                for x in 0..w {
                    let (mut sum, mut n) = (0.0, 0.0);
                    for k in -(radius as isize)..=radius as isize {
                        let (sx, sy) = if horizontal { (x as isize + k, y as isize) } else { (x as isize, y as isize + k) };
                        if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                            sum += src[sy as usize * w + sx as usize];
                            n += 1.0;
                        }
                    }
                    out[y * w + x] = sum / n;
                }
            }
            out
        };
        let data = pass(&pass(&self.data, true), false);
        DepthMap { width: self.width, height: self.height, data }
    }
}

/// How the camera moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Move {
    /// Slowly in, near things growing more.
    #[default]
    Push,
    /// Sideways, left to right.
    Pan,
    /// Gently upwards.
    Rise,
}

/// How much bigger than the frame the photo is shown.
pub const OVERSCAN: f32 = 1.1;
/// The furthest any pixel slides sideways, in parts of the frame: inside
/// the overscan's margin, so no edge shows.
pub const MAX_SHIFT: f32 = 0.035;
/// How much the nearest things grow on a push.
pub const MAX_PUSH: f32 = 0.12;

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The camera at `t` (0..1): how a pixel of depth `d` is scaled and shifted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub push: f32,
    pub shift: [f32; 2],
}

impl Camera {
    pub fn at(m: Move, t: f32) -> Camera {
        let e = ease(t);
        let side = (e - 0.5) * 2.0 * MAX_SHIFT;
        match m {
            Move::Push => Camera { push: e * MAX_PUSH, shift: [0.0, 0.0] },
            Move::Pan => Camera { push: 0.02, shift: [side, 0.0] },
            Move::Rise => Camera { push: 0.02, shift: [0.0, -side] },
        }
    }
    /// Far things move a little, near ones the most.
    fn scale(&self, d: f32) -> f32 {
        1.0 + self.push * (0.35 + 0.65 * d)
    }
    fn offset(&self, d: f32) -> [f32; 2] {
        let k = 0.25 + 0.75 * d;
        [self.shift[0] * k, self.shift[1] * k]
    }
}

/// Where in a photo `sw` x `sh` a frame `fw` x `fh` looks, filling the frame
/// (cropped, never stretched) around `focus`: (x, y, w, h) in parts of the photo.
pub fn cover(sw: u32, sh: u32, fw: u32, fh: u32, focus: [f32; 2]) -> [f32; 4] {
    let (sa, fa) = (sw.max(1) as f32 / sh.max(1) as f32, fw.max(1) as f32 / fh.max(1) as f32);
    let (w, h) = if sa > fa { (fa / sa, 1.0) } else { (1.0, sa / fa) };
    let x = (focus[0] - w / 2.0).clamp(0.0, 1.0 - w);
    let y = (focus[1] - h / 2.0).clamp(0.0, 1.0 - h);
    [x, y, w, h]
}

/// Where output point `u` (parts of the frame) comes from in the frame's
/// own crop of the photo (parts of the crop), through the camera.
pub fn source_point(u: [f32; 2], cam: &Camera, depth_at: &dyn Fn([f32; 2]) -> f32) -> [f32; 2] {
    let p = [0.5 + (u[0] - 0.5) / OVERSCAN, 0.5 + (u[1] - 0.5) / OVERSCAN];
    let mut s = p;
    for _ in 0..4 {
        let d = depth_at(s);
        let (k, o) = (cam.scale(d), cam.offset(d));
        s = [0.5 + (p[0] - 0.5) / k - o[0], 0.5 + (p[1] - 0.5) / k - o[1]];
    }
    [s[0].clamp(0.0, 1.0), s[1].clamp(0.0, 1.0)]
}

fn sample(src: &RgbaFrame, x: f32, y: f32) -> [u8; 4] {
    let (w, h) = (src.width as usize, src.height as usize);
    let fx = (x * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (y * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (ax, ay) = (fx - x0 as f32, fy - y0 as f32);
    let px = |x: usize, y: usize, c: usize| src.data[(y * w + x) * 4 + c] as f32;
    let mut out = [0u8; 4];
    for c in 0..4 {
        let top = px(x0, y0, c) * (1.0 - ax) + px(x1, y0, c) * ax;
        let bottom = px(x0, y1, c) * (1.0 - ax) + px(x1, y1, c) * ax;
        out[c] = (top * (1.0 - ay) + bottom * ay).round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// How far a move goes: all the way, or gently (a product in an ad: the
/// real product must not look bent, so the camera barely moves).
pub const FULL: f32 = 1.0;
pub const GENTLE: f32 = 0.3;

/// One frame `fw` x `fh` of the photo at time `t` (0..1) of the move,
/// `strength` of the way ([`FULL`] or [`GENTLE`]).
#[allow(clippy::too_many_arguments)]
pub fn frame(src: &RgbaFrame, depth: &DepthMap, fw: u32, fh: u32, m: Move, t: f32, focus: [f32; 2], strength: f32) -> RgbaFrame {
    let crop = cover(src.width, src.height, fw, fh, focus);
    let k = strength.clamp(0.0, 1.0);
    let full = Camera::at(m, t);
    let cam = Camera { push: full.push * k, shift: [full.shift[0] * k, full.shift[1] * k] };
    let to_photo = |s: [f32; 2]| [crop[0] + s[0] * crop[2], crop[1] + s[1] * crop[3]];
    let depth_at = |s: [f32; 2]| {
        let q = to_photo(s);
        depth.at(q[0], q[1])
    };
    let mut data = vec![0u8; (fw * fh * 4) as usize];
    for y in 0..fh as usize {
        for x in 0..fw as usize {
            let u = [(x as f32 + 0.5) / fw as f32, (y as f32 + 0.5) / fh as f32];
            let q = to_photo(source_point(u, &cam, &depth_at));
            let i = (y * fw as usize + x) * 4;
            data[i..i + 4].copy_from_slice(&sample(src, q[0], q[1]));
        }
    }
    RgbaFrame { width: fw, height: fh, data, time: Time::ZERO }
}

/// Writes the whole move as a silent video `seconds` long at `fps`.
/// `progress(share)` returns false to stop (the file is removed).
#[allow(clippy::too_many_arguments)]
pub fn render(
    src: &RgbaFrame,
    depth: &DepthMap,
    size: (u32, u32),
    m: Move,
    strength: f32,
    seconds: f32,
    fps: u32,
    focus: [f32; 2],
    out: &Path,
    progress: &mut dyn FnMut(f32) -> bool,
) -> MakeResult<()> {
    // Even sides, as the video encoder wants.
    let (fw, fh) = (size.0.max(2) & !1, size.1.max(2) & !1);
    let count = ((seconds.max(0.5) * fps as f32).round() as i64).max(2);
    let quality = VideoQuality { hardware: false, ..VideoQuality::default() };
    let mut writer = Mp4Writer::create(out, fw, fh, (fps as i32, 1), 0, quality)?;
    let depth = depth.smoothed(2);
    for i in 0..count {
        let t = i as f32 / (count - 1) as f32;
        writer.write_video(&frame(src, &depth, fw, fh, m, t, focus, strength), i)?;
        if !progress((i + 1) as f32 / count as f32) {
            drop(writer);
            let _ = std::fs::remove_file(out);
            return Err(MakeError::Cancelled);
        }
    }
    writer.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture whose red is its x and green its y, so where a pixel came
    /// from can be read off it.
    fn ramp(w: u32, h: u32) -> RgbaFrame {
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&[(x * 255 / (w - 1)) as u8, (y * 255 / (h - 1)) as u8, 128, 255]);
            }
        }
        RgbaFrame { width: w, height: h, data, time: Time::ZERO }
    }

    fn flat(v: f32) -> DepthMap {
        DepthMap { width: 4, height: 4, data: vec![v; 16] }
    }

    #[test]
    fn depth_from_a_model_is_stretched_to_near_and_far() {
        let raw: Vec<f32> = (0..100).map(|i| i as f32 * 3.0 + 10.0).collect();
        let d = DepthMap::from_relative(10, 10, &raw);
        assert!(d.data[0] < 0.02 && d.data[99] > 0.98);
        assert!(d.data.iter().all(|v| (0.0..=1.0).contains(v)));
        let nan = DepthMap::from_relative(2, 1, &[f32::NAN, 1.0]);
        assert_eq!(nan.data[0], 0.0);
        // Bilinear between near and far.
        let half = DepthMap { width: 2, height: 1, data: vec![0.0, 1.0] };
        assert!((half.at(0.5, 0.5) - 0.5).abs() < 1e-4);
        assert!(half.smoothed(1).data[0] > 0.0, "edges soften");
    }

    #[test]
    fn near_things_move_more_than_far_ones() {
        for m in [Move::Push, Move::Pan, Move::Rise] {
            let cam = Camera::at(m, 1.0);
            let u = [0.8, 0.8];
            let far = source_point(u, &cam, &|_| 0.0);
            let near = source_point(u, &cam, &|_| 1.0);
            let still = [0.5 + 0.3 / OVERSCAN, 0.5 + 0.3 / OVERSCAN];
            let moved = |s: [f32; 2]| ((s[0] - still[0]).powi(2) + (s[1] - still[1]).powi(2)).sqrt();
            assert!(moved(near) > moved(far) * 1.5, "{m:?}: near {near:?} far {far:?}");
            assert!(moved(far) > 0.0, "{m:?}: the background moves a little too");
        }
    }

    #[test]
    fn no_edge_ever_comes_into_view() {
        let margin = (1.0 - 1.0 / OVERSCAN) / 2.0;
        assert!(MAX_SHIFT < margin, "every slide stays inside the margin");
        for m in [Move::Push, Move::Pan, Move::Rise] {
            for t in [0.0, 0.3, 0.7, 1.0] {
                let cam = Camera::at(m, t);
                for &u in &[[0.0, 0.0], [1.0, 1.0], [0.0, 1.0], [1.0, 0.0]] {
                    for d in [0.0, 0.5, 1.0] {
                        // Unclamped: worked out again without the final clamp.
                        let p = [0.5 + (u[0] - 0.5) / OVERSCAN, 0.5 + (u[1] - 0.5) / OVERSCAN];
                        let (k, o) = (cam.scale(d), cam.offset(d));
                        let s = [0.5 + (p[0] - 0.5) / k - o[0], 0.5 + (p[1] - 0.5) / k - o[1]];
                        assert!(s.iter().all(|v| (-1e-4..=1.0001).contains(v)), "{m:?} t={t} d={d}: {s:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_push_starts_where_the_photo_is_and_ends_closer() {
        let src = ramp(64, 64);
        let depth = flat(1.0);
        let first = frame(&src, &depth, 32, 32, Move::Push, 0.0, [0.5, 0.5], FULL);
        let last = frame(&src, &depth, 32, 32, Move::Push, 1.0, [0.5, 0.5], FULL);
        let red = |f: &RgbaFrame, x: usize| f.data[(16 * 32 + x) * 4] as i32;
        // Left to right still runs left to right, a bit less wide after the push.
        assert!(red(&first, 31) - red(&first, 0) > red(&last, 31) - red(&last, 0));
        assert!(red(&first, 31) - red(&first, 0) > 150, "the start shows most of the photo");
        // The middle stays the middle.
        assert!((red(&first, 16) - red(&last, 16)).abs() <= 6);
    }

    #[test]
    fn a_product_shot_moves_only_gently() {
        let src = ramp(64, 64);
        let depth = flat(1.0);
        let still = frame(&src, &depth, 32, 32, Move::Push, 0.0, [0.5, 0.5], FULL);
        let moved = |k: f32| {
            let end = frame(&src, &depth, 32, 32, Move::Push, 1.0, [0.5, 0.5], k);
            still.data.iter().zip(&end.data).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum::<i32>()
        };
        assert!(moved(GENTLE) * 2 < moved(FULL), "gentle {} vs full {}", moved(GENTLE), moved(FULL));
        assert!(moved(GENTLE) > 0, "still a move");
    }

    #[test]
    fn a_wide_photo_fills_a_tall_frame_without_stretching() {
        let c = cover(1600, 900, 1080, 1920, [0.5, 0.5]);
        assert!((c[3] - 1.0).abs() < 1e-6 && (c[2] - (1080.0 / 1920.0) / (1600.0 / 900.0)).abs() < 1e-5);
        assert!((c[0] + c[2] / 2.0 - 0.5).abs() < 1e-6, "centred");
        let left = cover(1600, 900, 1080, 1920, [0.0, 0.5]);
        assert_eq!(left[0], 0.0, "a face on the left stays in view");
    }

    #[test]
    fn the_move_is_written_as_a_video_and_a_stop_leaves_no_file() {
        let dir = std::env::temp_dir().join(format!("qassa-parallax-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("moved.mp4");
        let depth = DepthMap { width: 2, height: 2, data: vec![0.0, 0.0, 1.0, 1.0] };
        let mut seen = 0.0;
        render(&ramp(80, 60), &depth, (64, 112), Move::Pan, FULL, 1.0, 12, [0.5, 0.5], &out, &mut |p| {
            seen = p;
            true
        })
        .unwrap();
        assert_eq!(seen, 1.0);
        let info = qassa_media::probe(&out).unwrap();
        assert_eq!((info.width, info.height), (64, 112));
        assert!((info.duration.as_seconds() - 1.0).abs() < 0.2, "{}", info.duration.as_seconds());
        let stopped = dir.join("stopped.mp4");
        let r = render(&ramp(80, 60), &depth, (64, 112), Move::Push, FULL, 1.0, 12, [0.5, 0.5], &stopped, &mut |p| p < 0.3);
        assert!(matches!(r, Err(MakeError::Cancelled)));
        assert!(!stopped.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
