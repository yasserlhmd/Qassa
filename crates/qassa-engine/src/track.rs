//! Following a point through a video (for pinning words to a moving thing):
//! a small patch around the point is looked for in each next frame near
//! where it was, on small grey frames. The patch slowly takes on the
//! thing's new look so turns and light changes don't lose it.
use crate::EngineResult;
use qassa_media::{RgbaFrame, VideoDecoder};
use qassa_timeline::{Clip, PathKey, Pin, Time, Timeline};
use std::path::Path;

/// Width of the frames the tracker looks at.
const LOOK_W: u32 = 320;
/// Patch half-size and how far it may move between looks, in look pixels.
const PATCH: i32 = 14;
const REACH: i32 = 22;
/// How often it looks (15 a second).
pub const TRACK_STEP: Time = Time(qassa_timeline::TICKS_PER_SECOND / 15);

struct Grey {
    w: i32,
    h: i32,
    v: Vec<f32>,
}

fn grey(f: &RgbaFrame) -> Grey {
    let v = f.data.chunks(4).map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).collect();
    Grey { w: f.width as i32, h: f.height as i32, v }
}

impl Grey {
    fn at(&self, x: i32, y: i32) -> f32 {
        self.v[(y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) as usize]
    }

    fn patch(&self, cx: i32, cy: i32) -> Vec<f32> {
        let mut p = Vec::with_capacity(((2 * PATCH + 1) * (2 * PATCH + 1)) as usize);
        for y in -PATCH..=PATCH {
            for x in -PATCH..=PATCH {
                p.push(self.at(cx + x, cy + y));
            }
        }
        let mean = p.iter().sum::<f32>() / p.len() as f32;
        p.iter_mut().for_each(|v| *v -= mean);
        p
    }
}

/// How different two mean-free patches are (lower is closer).
fn cost(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32
}

/// Follows the point (fractions of the picture) from source time `from` to
/// `to`. Returns (source time, x, y) every [`TRACK_STEP`]. `progress` gets 0..1
/// and returns false to stop.
pub fn track_point(
    path: impl AsRef<Path>,
    from: Time,
    to: Time,
    start: (f32, f32),
    progress: &mut dyn FnMut(f32) -> bool,
) -> EngineResult<Vec<(Time, f32, f32)>> {
    let mut decoder = VideoDecoder::open(path)?;
    let first = grey(&decoder.frame_at(from, LOOK_W, LOOK_W)?);
    let (mut cx, mut cy) = ((start.0 * first.w as f32) as i32, (start.1 * first.h as f32) as i32);
    let mut model = first.patch(cx, cy);
    let mut out = vec![(from, start.0, start.1)];
    let mut t = from + TRACK_STEP;
    let span = (to - from).0.max(1) as f32;
    while t < to {
        let g = grey(&decoder.frame_at(t, LOOK_W, LOOK_W)?);
        // Staying put wins ties, and a far jump costs a little more, so a
        // plain middle (a flat patch matches any flat spot) doesn't drift.
        let far = |dx: i32, dy: i32| ((dx * dx + dy * dy) as f32).sqrt() * 0.02;
        let mut best = (cost(&model, &g.patch(cx, cy)), cx, cy);
        // Coarse then fine: every other pixel, then round the best.
        for dy in (-REACH..=REACH).step_by(2) {
            for dx in (-REACH..=REACH).step_by(2) {
                let c = cost(&model, &g.patch(cx + dx, cy + dy)) + far(dx, dy);
                if c < best.0 {
                    best = (c, cx + dx, cy + dy);
                }
            }
        }
        let (bx, by) = (best.1, best.2);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let c = cost(&model, &g.patch(bx + dx, by + dy)) + far(bx + dx - cx, by + dy - cy);
                if c < best.0 {
                    best = (c, bx + dx, by + dy);
                }
            }
        }
        cx = best.1.clamp(0, g.w - 1);
        cy = best.2.clamp(0, g.h - 1);
        let now = g.patch(cx, cy);
        for (m, n) in model.iter_mut().zip(&now) {
            *m = *m * 0.85 + n * 0.15;
        }
        out.push((t, (cx as f32 + 0.5) / g.w as f32, (cy as f32 + 0.5) / g.h as f32));
        if !progress((t - from).0 as f32 / span) {
            break;
        }
        t = t + TRACK_STEP;
    }
    Ok(out)
}

/// Where the most is moving in the picture at source time `at` (fractions),
/// for "pin it to the moving thing" without a click. The middle if nothing moves.
pub fn moving_spot(path: impl AsRef<Path>, at: Time) -> EngineResult<(f32, f32)> {
    let mut decoder = VideoDecoder::open(path)?;
    let a = grey(&decoder.frame_at(at, LOOK_W, LOOK_W)?);
    let b = grey(&decoder.frame_at(at + Time::from_seconds(0.25), LOOK_W, LOOK_W)?);
    if a.w != b.w || a.h != b.h {
        return Ok((0.5, 0.5));
    }
    // Movement summed in blocks; the busiest block wins.
    let block = 16;
    let mut best = (0.0f32, 0.5, 0.5);
    for by in (0..a.h - block).step_by(block as usize / 2) {
        for bx in (0..a.w - block).step_by(block as usize / 2) {
            let mut sum = 0.0;
            for y in by..by + block {
                for x in bx..bx + block {
                    sum += (a.at(x, y) - b.at(x, y)).abs();
                }
            }
            if sum > best.0 {
                best = (sum, (bx + block / 2) as f32 / a.w as f32, (by + block / 2) as f32 / a.h as f32);
            }
        }
    }
    let quiet = best.0 / ((block * block) as f32) < 4.0;
    Ok(if quiet { (0.5, 0.5) } else { (best.1, best.2) })
}

/// The straight map from a point in the clip's picture (fractions of the
/// file's frame) to the finished frame (fractions) at source time `src`:
/// framing crop or fit, then the clip's zoom and move, then its box.
/// Returns (ax, bx, ay, by) for x' = ax + bx·u, y' = ay + by·v. Turns are left out.
pub fn picture_to_frame(tl: &Timeline, clip: &Clip, src: Time) -> (f32, f32, f32, f32) {
    let (w, h) = (tl.settings.width, tl.settings.height);
    let (aw, ah) = tl.assets.get(&clip.asset).map_or((w, h), |a| (a.width.max(1), a.height.max(1)));
    let (mut ax, mut bx, mut ay, mut by) = match &clip.framing {
        Some(f) => {
            let (sw, sh, ox, oy) = qassa_timeline::cover_crop(aw, ah, w, h, f.focus_at(src));
            (-(ox as f32) / w as f32, sw as f32 / w as f32, -(oy as f32) / h as f32, sh as f32 / h as f32)
        }
        None => {
            let (fw, fh) = crate::fit_any(aw, ah, w, h);
            (((w - fw) as f32 / 2.0) / w as f32, fw as f32 / w as f32, ((h - fh) as f32 / 2.0) / h as f32, fh as f32 / h as f32)
        }
    };
    if let Some(k) = clip.motion.as_ref().map(|m| m.at(src)) {
        // About the middle: x' = 0.5 + (x - 0.5)·scale + move.
        ax = 0.5 + (ax - 0.5) * k.scale + k.x;
        bx *= k.scale;
        ay = 0.5 + (ay - 0.5) * k.scale + k.y;
        by *= k.scale;
    }
    if let Some(l) = clip.layout.filter(|l| !l.is_full()) {
        ax = l.x + ax * l.w;
        bx *= l.w;
        ay = l.y + ay * l.h;
        by *= l.h;
    }
    (ax, bx, ay, by)
}

/// A pin for words shown from `from` to `to` (timeline time) on `clip`,
/// following `point` (fractions of the finished frame) found at `from`.
/// `points` is the tracker's (source time, u, v) path in the picture.
pub fn pin_from_track(tl: &Timeline, clip: &Clip, points: &[(Time, f32, f32)], dy: f32) -> Pin {
    let mut keys: Vec<PathKey> = Vec::new();
    for &(src, u, v) in points {
        let at = clip.timeline_at(src);
        if keys.last().is_some_and(|k| k.at >= at) {
            continue;
        }
        let (ax, bx, ay, by) = picture_to_frame(tl, clip, src);
        keys.push(PathKey { at, x: (ax + bx * u).clamp(-0.5, 1.5), y: (ay + by * v).clamp(-0.5, 1.5) });
    }
    Pin { keys, dx: 0.0, dy }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_is_found_where_it_moved() {
        // A bright square on a textured background, moved 5 px right.
        let make = |off: i32| {
            let (w, h) = (60, 60);
            let mut v = vec![0.0; (w * h) as usize];
            for y in 0..h {
                for x in 0..w {
                    v[(y * w + x) as usize] = ((x * 7 + y * 13) % 17) as f32;
                    if (20 + off..30 + off).contains(&x) && (20..30).contains(&y) {
                        v[(y * w + x) as usize] = 250.0;
                    }
                }
            }
            Grey { w, h, v }
        };
        let (a, b) = (make(0), make(5));
        let model = a.patch(25, 25);
        let mut best = (f32::MAX, 0, 0);
        for dy in -8..=8 {
            for dx in -8..=8 {
                let c = cost(&model, &b.patch(25 + dx, 25 + dy));
                if c < best.0 {
                    best = (c, dx, dy);
                }
            }
        }
        assert_eq!((best.1, best.2), (5, 0));
    }

    #[test]
    fn a_fitted_picture_maps_into_its_bars() {
        let mut tl = Timeline::default();
        tl.settings.width = 1080;
        tl.settings.height = 1920;
        let asset = qassa_timeline::Asset {
            id: "a".into(),
            kind: qassa_timeline::AssetKind::Video,
            path: String::new(),
            duration: Time::from_seconds(5.0),
            width: 1920,
            height: 1080,
            has_audio: false,
            audio: Default::default(),
        };
        tl.assets.insert("a".into(), asset);
        let clip = Clip::new("c", "a", Time::ZERO, Time::ZERO, Time::from_seconds(5.0));
        let (ax, bx, ay, by) = picture_to_frame(&tl, &clip, Time::ZERO);
        // Full width, a band in the middle.
        assert!(ax.abs() < 1e-3 && (bx - 1.0).abs() < 1e-3);
        let (top, bottom) = (ay, ay + by);
        assert!(top > 0.3 && bottom < 0.7 && ((top + bottom) / 2.0 - 0.5).abs() < 1e-3);
    }
}
