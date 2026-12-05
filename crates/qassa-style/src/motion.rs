//! Zooms: how much the whole picture grows from one small frame to the
//! next, found by trying a range of sizes and keeping the one that lines
//! the frames up best. Push-ins that come back again and again become
//! "a zoom every N seconds, this far".

use crate::recipe::Zoom;
use crate::shots::{median, Luma};

/// Sizes tried from one frame to the next: 4 % smaller to 4 % bigger.
const STEPS: i32 = 10;
const STEP: f32 = 0.004;

/// Mean difference between `b` and `a` grown by `scale` about the middle,
/// looked at away from the edges and on every other pixel.
fn mismatch(a: &Luma, b: &Luma, scale: f32) -> f32 {
    let (w, h) = (a.w as f32, a.h as f32);
    let (cx, cy) = ((w - 1.0) / 2.0, (h - 1.0) / 2.0);
    let (mx, my) = ((a.w / 8).max(1), (a.h / 8).max(1));
    let mut sum = 0f32;
    let mut n = 0f32;
    for y in (my..a.h - my).step_by(2) {
        let sy = cy + (y as f32 - cy) / scale;
        let y0 = sy.floor() as usize;
        let fy = sy - y0 as f32;
        if y0 + 1 >= a.h {
            continue;
        }
        for x in (mx..a.w - mx).step_by(2) {
            let sx = cx + (x as f32 - cx) / scale;
            let x0 = sx.floor() as usize;
            let fx = sx - x0 as f32;
            if x0 + 1 >= a.w {
                continue;
            }
            let p = |xx: usize, yy: usize| a.px[yy * a.w + xx] as f32;
            let top = p(x0, y0) * (1.0 - fx) + p(x0 + 1, y0) * fx;
            let bottom = p(x0, y0 + 1) * (1.0 - fx) + p(x0 + 1, y0 + 1) * fx;
            let v = top * (1.0 - fy) + bottom * fy;
            sum += (v - b.px[y * b.w + x] as f32).abs();
            n += 1.0;
        }
    }
    sum / n.max(1.0)
}

/// How much bigger the picture is in `b` than in `a` (1.0: the same). Flat
/// pictures, and changes no size explains better than none, give 1.0.
pub fn scale_between(a: &Luma, b: &Luma) -> f32 {
    if a.w != b.w || a.h != b.h || a.w < 32 || a.h < 32 {
        return 1.0;
    }
    let errors: Vec<f32> = (-STEPS..=STEPS).map(|k| mismatch(a, b, 1.0 + k as f32 * STEP)).collect();
    let (best, &e) = errors.iter().enumerate().min_by(|x, y| x.1.total_cmp(y.1)).unwrap();
    let still = errors[STEPS as usize];
    // Not clearly better than standing still: no zoom (flat or busy pictures).
    if e > still * 0.97 || still < 0.5 {
        return 1.0;
    }
    let mut k = best as f32 - STEPS as f32;
    if best > 0 && best + 1 < errors.len() {
        let (l, r) = (errors[best - 1], errors[best + 1]);
        let d = l - 2.0 * e + r;
        if d > 1e-6 {
            k += (0.5 * (l - r) / d).clamp(-0.5, 0.5);
        }
    }
    1.0 + k * STEP
}

/// A push-in: when it started and how far it went in all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PushIn {
    pub at: f64,
    pub scale: f32,
}

/// Push-ins from the size change between frames: `steps` are (time, scale
/// from the frame before), with None across a cut.
pub fn push_ins(steps: &[(f64, Option<f32>)]) -> Vec<PushIn> {
    let mut out = Vec::new();
    let mut run: Option<(f64, f32)> = None;
    for &(t, s) in steps {
        let growing = s.map(|s| s.ln()).filter(|l| *l > 0.003);
        match (growing, &mut run) {
            (Some(l), Some((_, total))) => *total += l,
            (Some(l), None) => run = Some((t, l)),
            (None, Some(_)) => {
                let (at, total) = run.take().unwrap();
                if total.exp() >= 1.03 {
                    out.push(PushIn { at, scale: total.exp() });
                }
            }
            (None, None) => {}
        }
    }
    if let Some((at, total)) = run {
        if total.exp() >= 1.03 {
            out.push(PushIn { at, scale: total.exp() });
        }
    }
    out
}

/// The zoom rhythm of a video, if it zooms: how often and how far.
pub fn zoom_rhythm(pushes: &[PushIn], duration: f64) -> Option<Zoom> {
    if pushes.is_empty() {
        return None;
    }
    let mut scales: Vec<f32> = pushes.iter().map(|p| p.scale).collect();
    let scale = median(&mut scales).clamp(1.03, 1.6);
    let every = if pushes.len() >= 2 {
        let mut gaps: Vec<f32> = pushes.windows(2).map(|w| (w[1].at - w[0].at) as f32).collect();
        median(&mut gaps)
    } else {
        // One slow zoom: once over the whole video.
        duration as f32
    };
    let r = |v: f32, k: f32| (v * k).round() / k;
    Some(Zoom { every_seconds: r(every.clamp(2.0, 60.0), 10.0), scale: r(scale, 100.0) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture with detail everywhere, grown by `scale` about the middle.
    fn textured(scale: f32) -> Luma {
        let (w, h) = (160usize, 90usize);
        let (cx, cy) = ((w - 1) as f32 / 2.0, (h - 1) as f32 / 2.0);
        let px = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                let (sx, sy) = (cx + (x - cx) / scale, cy + (y - cy) / scale);
                (128.0 + 60.0 * (sx * 0.31).sin() * (sy * 0.23).cos() + 40.0 * (sx * 0.07 + sy * 0.11).sin()) as u8
            })
            .collect();
        Luma { w, h, px }
    }

    #[test]
    fn finds_how_much_the_picture_grew() {
        let a = textured(1.0);
        assert!((scale_between(&a, &textured(1.02)) - 1.02).abs() < 0.003);
        assert!((scale_between(&a, &textured(0.985)) - 0.985).abs() < 0.003);
        assert_eq!(scale_between(&a, &a), 1.0);
        let flat = Luma { w: 160, h: 90, px: vec![90; 160 * 90] };
        assert_eq!(scale_between(&flat, &flat), 1.0);
    }

    #[test]
    fn push_ins_every_three_seconds() {
        let mut steps = Vec::new();
        for i in 0..60 {
            let t = i as f64 / 6.0;
            let phase = t % 3.0;
            let s = if phase < 1.0 {
                1.017
            } else if phase < 2.0 {
                1.0
            } else {
                0.983
            };
            steps.push((t, Some(s)));
        }
        let p = push_ins(&steps);
        assert_eq!(p.len(), 4, "{p:?}");
        let z = zoom_rhythm(&p, 10.0).unwrap();
        assert!((z.every_seconds - 3.0).abs() < 0.2 && (z.scale - 1.1).abs() < 0.02, "{z:?}");
        assert_eq!(zoom_rhythm(&[], 10.0), None);
    }
}
