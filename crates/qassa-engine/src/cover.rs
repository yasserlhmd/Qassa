//! The cover maker: finds frames worth putting on a cover (sharp, well lit,
//! a face in them), crops one to the cover's shape around the face, and
//! puts big words on it.

use qassa_media::RgbaFrame;
use qassa_timeline::Time;
use serde::{Deserialize, Serialize};

/// The cover's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum CoverShape {
    /// 1280 x 720, a YouTube thumbnail.
    #[default]
    Wide,
    /// 1080 x 1920, Reels, TikTok and Shorts.
    Tall,
    /// 1080 x 1080, a feed post.
    Square,
}

impl CoverShape {
    pub fn size(self) -> (u32, u32) {
        match self {
            CoverShape::Wide => (1280, 720),
            CoverShape::Tall => (1080, 1920),
            CoverShape::Square => (1080, 1080),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            CoverShape::Wide => "wide",
            CoverShape::Tall => "tall",
            CoverShape::Square => "square",
        }
    }
}

/// A frame that would make a good cover.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverMoment {
    pub at: Time,
    /// 0 to 1, higher is better.
    pub score: f32,
    /// Where the face is, as fractions of the picture, when there is one.
    pub face: Option<(f32, f32)>,
}

fn luma(p: &[u8]) -> f32 {
    (p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114) / 255.0
}

/// How sharp the picture is: the spread of its edges (variance of the
/// Laplacian on the grey picture). Blurry frames, mid-movement, score low.
pub fn sharpness(f: &RgbaFrame) -> f32 {
    let (w, h) = (f.width as usize, f.height as usize);
    if w < 3 || h < 3 {
        return 0.0;
    }
    let g: Vec<f32> = f.data.as_chunks::<4>().0.iter().map(|p| luma(p)).collect();
    let (mut sum, mut sq, mut n) = (0.0f64, 0.0f64, 0.0f64);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let l = (g[i - 1] + g[i + 1] + g[i - w] + g[i + w] - 4.0 * g[i]) as f64;
            sum += l;
            sq += l * l;
            n += 1.0;
        }
    }
    let mean = sum / n;
    (sq / n - mean * mean).max(0.0) as f32
}

/// How well lit the picture is, 0 to 1: not too dark, not washed out, with
/// some contrast.
pub fn exposure(f: &RgbaFrame) -> f32 {
    let n = (f.data.len() / 4).max(1) as f32;
    let (mut sum, mut sq) = (0.0f32, 0.0f32);
    for p in f.data.as_chunks::<4>().0.iter() {
        let l = luma(p);
        sum += l;
        sq += l * l;
    }
    let mean = sum / n;
    let spread = (sq / n - mean * mean).max(0.0).sqrt();
    let level = 1.0 - ((mean - 0.5).abs() / 0.5).powf(1.5);
    (level * 0.7 + (spread / 0.25).min(1.0) * 0.3).clamp(0.0, 1.0)
}

/// Scores looked-at frames: sharpness (against the sharpest one), light, and
/// a face, best of all near the middle.
pub fn score(sharp: f32, sharpest: f32, light: f32, face: Option<(f32, f32)>) -> f32 {
    let s = if sharpest > 0.0 { (sharp / sharpest).min(1.0) } else { 0.0 };
    let f = face.map(|(x, y)| 1.0 - ((x - 0.5).abs() + (y - 0.4).abs()).min(1.0) * 0.5).unwrap_or(0.0);
    (s * 0.35 + light * 0.25 + f * 0.4).clamp(0.0, 1.0)
}

/// The best `n`, at least `gap` apart, best first.
pub fn pick(mut all: Vec<CoverMoment>, n: usize, gap: Time) -> Vec<CoverMoment> {
    all.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.at.cmp(&b.at)));
    let mut out: Vec<CoverMoment> = Vec::new();
    for m in all {
        if out.len() == n {
            break;
        }
        if out.iter().all(|o| (o.at.0 - m.at.0).abs() >= gap.0) {
            out.push(m);
        }
    }
    out
}

/// The times to look at: `n` spread over the video, away from the very
/// start and end (often a black frame or a fade).
pub fn sample_times(length: Time, n: usize) -> Vec<Time> {
    if length.0 <= 0 || n == 0 {
        return Vec::new();
    }
    let from = length.0 as f64 * 0.04;
    let to = length.0 as f64 * 0.96;
    (0..n).map(|i| Time((from + (to - from) * (i as f64 + 0.5) / n as f64) as i64)).collect()
}

/// `f` cropped to `w` x `h`'s shape around `focus` (fractions; the middle
/// when there is none) and scaled to `w` x `h`.
pub fn crop_to(f: &RgbaFrame, w: u32, h: u32, focus: Option<(f32, f32)>) -> RgbaFrame {
    let (fw, fh) = (f.width as f32, f.height as f32);
    let want = w as f32 / h as f32;
    let (cw, ch) = if fw / fh > want { (fh * want, fh) } else { (fw, fw / want) };
    let (fx, fy) = focus.unwrap_or((0.5, 0.45));
    let x0 = (fx * fw - cw / 2.0).clamp(0.0, fw - cw);
    let y0 = (fy * fh - ch / 2.0).clamp(0.0, fh - ch);
    let mut out = RgbaFrame { width: w, height: h, data: vec![0; (w * h * 4) as usize], time: f.time };
    let sx = cw / w as f32;
    let sy = ch / h as f32;
    for y in 0..h {
        let src_y = y0 + (y as f32 + 0.5) * sy - 0.5;
        let y1 = src_y.floor().clamp(0.0, fh - 1.0);
        let y2 = (y1 + 1.0).min(fh - 1.0);
        let ty = (src_y - y1).clamp(0.0, 1.0);
        for x in 0..w {
            let src_x = x0 + (x as f32 + 0.5) * sx - 0.5;
            let x1 = src_x.floor().clamp(0.0, fw - 1.0);
            let x2 = (x1 + 1.0).min(fw - 1.0);
            let tx = (src_x - x1).clamp(0.0, 1.0);
            let at = |xx: f32, yy: f32, c: usize| f.data[((yy as usize) * f.width as usize + xx as usize) * 4 + c] as f32;
            let o = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                let top = at(x1, y1, c) * (1.0 - tx) + at(x2, y1, c) * tx;
                let bottom = at(x1, y2, c) * (1.0 - tx) + at(x2, y2, c) * tx;
                out.data[o + c] = (top * (1.0 - ty) + bottom * ty).round() as u8;
            }
            out.data[o + 3] = 255;
        }
    }
    out
}

/// The part of `f` that isn't black bars: (x, y, w, h). The whole frame
/// when there are no bars, or when it is all dark.
pub fn content_box(f: &RgbaFrame) -> (u32, u32, u32, u32) {
    let (w, h) = (f.width as usize, f.height as usize);
    let bright = |x: usize, y: usize| {
        let p = &f.data[(y * w + x) * 4..(y * w + x) * 4 + 3];
        p.iter().any(|&c| c > 24)
    };
    // A row or column with a few lit pixels is picture.
    let row_lit = |y: usize| (0..w).step_by((w / 64).max(1)).filter(|&x| bright(x, y)).count() >= 2;
    let col_lit = |x: usize| (0..h).step_by((h / 64).max(1)).filter(|&y| bright(x, y)).count() >= 2;
    let (Some(y0), Some(y1)) = ((0..h).find(|&y| row_lit(y)), (0..h).rev().find(|&y| row_lit(y))) else {
        return (0, 0, f.width, f.height);
    };
    let (Some(x0), Some(x1)) = ((0..w).find(|&x| col_lit(x)), (0..w).rev().find(|&x| col_lit(x))) else {
        return (0, 0, f.width, f.height);
    };
    let (bw, bh) = (x1 + 1 - x0, y1 + 1 - y0);
    // Tiny or nearly whole: keep the frame as it is.
    if bw < w / 8 || bh < h / 8 || (bw * bh) as f32 > (w * h) as f32 * 0.97 {
        return (0, 0, f.width, f.height);
    }
    (x0 as u32, y0 as u32, bw as u32, bh as u32)
}

/// The `(x, y, w, h)` part of `f`.
pub fn sub(f: &RgbaFrame, (x, y, w, h): (u32, u32, u32, u32)) -> RgbaFrame {
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let i = ((row * f.width + x) * 4) as usize;
        data.extend_from_slice(&f.data[i..i + (w * 4) as usize]);
    }
    RgbaFrame { width: w, height: h, data, time: f.time }
}

/// Darkens the top or bottom of the picture, fading out towards the
/// middle, so white words on it read on any picture.
pub fn shade(f: &mut RgbaFrame, top: bool) {
    let h = f.height as f32;
    let reach = h * 0.5;
    for y in 0..f.height {
        let d = if top { y as f32 } else { h - 1.0 - y as f32 };
        if d >= reach {
            continue;
        }
        let k = 1.0 - 0.62 * (1.0 - d / reach).powf(1.6);
        let row = (y * f.width * 4) as usize;
        for p in f.data[row..row + (f.width * 4) as usize].as_chunks_mut::<4>().0.iter_mut() {
            for c in p.iter_mut().take(3) {
                *c = (*c as f32 * k) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, px: impl Fn(u32, u32) -> [u8; 3]) -> RgbaFrame {
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let [r, g, b] = px(x, y);
                data.extend_from_slice(&[r, g, b, 255]);
            }
        }
        RgbaFrame { width: w, height: h, data, time: Time::ZERO }
    }

    #[test]
    fn sharp_and_well_lit_frames_score_higher() {
        let checks = frame(64, 36, |x, y| if (x / 4 + y / 4) % 2 == 0 { [40; 3] } else { [210; 3] });
        let smooth = frame(64, 36, |x, _| [(60 + x * 2) as u8; 3]);
        assert!(sharpness(&checks) > sharpness(&smooth) * 10.0);
        let dark = frame(32, 18, |_, _| [6; 3]);
        let washed = frame(32, 18, |_, _| [252; 3]);
        assert!(exposure(&checks) > exposure(&dark) && exposure(&checks) > exposure(&washed));
        assert!(score(1.0, 1.0, 0.8, Some((0.5, 0.4))) > score(1.0, 1.0, 0.8, None));
        assert!(score(1.0, 1.0, 0.8, Some((0.5, 0.4))) > score(1.0, 1.0, 0.8, Some((0.95, 0.9))));
    }

    #[test]
    fn picks_the_best_frames_apart_from_each_other() {
        let m = |s: f64, score: f32| CoverMoment { at: Time::from_seconds(s), score, face: None };
        let got = pick(vec![m(1.0, 0.5), m(10.0, 0.9), m(10.5, 0.85), m(20.0, 0.7), m(30.0, 0.1)], 3, Time::from_seconds(2.0));
        assert_eq!(got.iter().map(|g| g.at.as_seconds().round() as i64).collect::<Vec<_>>(), [10, 20, 1]);
        let t = sample_times(Time::from_seconds(100.0), 4);
        assert_eq!(t.len(), 4);
        assert!(t[0] > Time::from_seconds(4.0) && t[3] < Time::from_seconds(96.0));
        assert!(sample_times(Time::ZERO, 4).is_empty());
    }

    #[test]
    fn crops_to_the_shape_around_the_face() {
        // Wide picture, red on the left third, blue on the right.
        let wide = frame(300, 100, |x, _| {
            if x < 100 {
                [255, 0, 0]
            } else if x >= 200 {
                [0, 0, 255]
            } else {
                [0, 255, 0]
            }
        });
        let left = crop_to(&wide, 50, 100, Some((0.1, 0.5)));
        assert_eq!((left.width, left.height), (50, 100));
        assert_eq!(&left.data[(50 * 50 + 25) * 4..(50 * 50 + 25) * 4 + 3], &[255, 0, 0]);
        let right = crop_to(&wide, 50, 100, Some((0.95, 0.5)));
        assert_eq!(&right.data[(50 * 50 + 25) * 4..(50 * 50 + 25) * 4 + 3], &[0, 0, 255]);
        let middle = crop_to(&wide, 50, 100, None);
        assert_eq!(&middle.data[(50 * 50 + 25) * 4..(50 * 50 + 25) * 4 + 3], &[0, 255, 0]);
        // A small picture in the middle of black: only the picture is kept.
        let boxed = frame(200, 400, |x, y| if (50..150).contains(&x) && (150..250).contains(&y) { [180, 90, 40] } else { [0; 3] });
        let (x, y, w, h) = content_box(&boxed);
        assert!((x as i32 - 50).abs() <= 3 && (y as i32 - 150).abs() <= 6 && (w as i32 - 100).abs() <= 6 && (h as i32 - 100).abs() <= 8, "{x} {y} {w} {h}");
        assert_eq!(sub(&boxed, (x, y, w, h)).width, w);
        assert_eq!(content_box(&wide), (0, 0, 300, 100));
        assert_eq!(content_box(&frame(40, 40, |_, _| [0; 3])), (0, 0, 40, 40));
        let mut bright = frame(10, 100, |_, _| [200; 3]);
        shade(&mut bright, false);
        assert!(bright.data[(99 * 10) * 4] < 100 && bright.data[0] == 200);
    }
}
