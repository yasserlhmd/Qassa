//! Meme transitions: a cut in the middle with an effect over it (a flash, a
//! punch in, a shake, a spin, a whip pan, a glitch), strongest on the cut.

use qassa_media::RgbaFrame;
use qassa_timeline::TransitionKind;

/// How strong the effect is at progress `p`: 0 at the ends, 1 on the cut.
pub fn strength(p: f32) -> f32 {
    (1.0 - (2.0 * p - 1.0).abs()).clamp(0.0, 1.0)
}

/// The picture with `kind`'s effect at progress `p` (0 to 1). `rtl` turns
/// sideways moves around for right-to-left videos.
pub fn over_cut(picture: &RgbaFrame, kind: TransitionKind, p: f32, rtl: bool) -> RgbaFrame {
    let e = strength(p);
    let (w, h) = (picture.width as f32, picture.height as f32);
    match kind {
        TransitionKind::Flash => {
            let mut out = picture.clone();
            let k = (e * 1.6).min(1.0);
            for px in out.data.as_chunks_mut::<4>().0.iter_mut() {
                for c in px.iter_mut().take(3) {
                    *c = (*c as f32 + (255.0 - *c as f32) * k).round() as u8;
                }
            }
            out
        }
        TransitionKind::ZoomPunch => transform(picture, 1.0 + 0.35 * e, 0.0, 0.0, 0.0),
        TransitionKind::Shake => {
            let a = 0.03 * w.min(h) * e;
            let s = p * 40.0;
            transform(picture, 1.0 + 0.06 * e, 0.0, a * s.sin(), a * (s * 1.3 + 1.0).cos())
        }
        TransitionKind::Spin => {
            // Out: turns half a turn away; in: comes from the other half.
            let turn = if p < 0.5 { p * 2.0 } else { (p - 1.0) * 2.0 };
            transform(picture, 1.0 - 0.45 * e, turn * std::f32::consts::PI, 0.0, 0.0)
        }
        TransitionKind::WhipPan => {
            // The old picture leaves to one side, the new comes from the other.
            let side = if rtl { -1.0 } else { 1.0 };
            let shift = if p < 0.5 { -e } else { e } * 0.5 * w * side;
            blur_x(&transform(picture, 1.0, 0.0, shift, 0.0), (e * 0.06 * w) as usize)
        }
        TransitionKind::Glitch => glitch(picture, e, p),
        TransitionKind::Fade | TransitionKind::Dip => picture.clone(),
    }
}

/// Scaled by `scale` and turned by `angle` about the centre, then moved by
/// (`dx`, `dy`) pixels. Outside the picture is clear (black, alpha 0).
pub fn transform(src: &RgbaFrame, scale: f32, angle: f32, dx: f32, dy: f32) -> RgbaFrame {
    let (w, h) = (src.width as usize, src.height as usize);
    let mut out = RgbaFrame { width: src.width, height: src.height, data: vec![0; w * h * 4], time: src.time };
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let (sin, cos) = angle.sin_cos();
    let k = 1.0 / scale.max(0.01);
    for y in 0..h {
        for x in 0..w {
            // Where this pixel comes from in the source.
            let (rx, ry) = (x as f32 + 0.5 - cx - dx, y as f32 + 0.5 - cy - dy);
            let sx = (rx * cos + ry * sin) * k + cx - 0.5;
            let sy = (-rx * sin + ry * cos) * k + cy - 0.5;
            let o = (y * w + x) * 4;
            if sx < 0.0 || sy < 0.0 || sx > (w - 1) as f32 || sy > (h - 1) as f32 {
                continue;
            }
            let (x0, y0) = (sx as usize, sy as usize);
            let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
            let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
            for c in 0..4 {
                let at = |xx: usize, yy: usize| src.data[(yy * w + xx) * 4 + c] as f32;
                let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
                let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
                out.data[o + c] = (top * (1.0 - fy) + bottom * fy).round() as u8;
            }
        }
    }
    out
}

/// A picture as a flat card in 3D: tipped back or forward (`tilt_x`, in
/// radians), turned left or right (`tilt_y`), turned flat (`angle`), pushed
/// away (`depth`, 1 = twice as far), scaled and moved, seen by a camera with
/// a natural lens. Each output pixel looks along its ray to the card.
#[allow(clippy::too_many_arguments)]
pub fn transform3d(src: &RgbaFrame, scale: f32, angle: f32, tilt_x: f32, tilt_y: f32, depth: f32, dx: f32, dy: f32) -> RgbaFrame {
    let (w, h) = (src.width as usize, src.height as usize);
    let mut out = RgbaFrame { width: src.width, height: src.height, data: vec![0; w * h * 4], time: src.time };
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    // About a 50 mm lens on the frame's longer side.
    let f = 1.4 * w.max(h) as f32;
    let (sa, ca) = angle.sin_cos();
    let (sx, cxr) = tilt_x.sin_cos();
    let (sy, cyr) = tilt_y.sin_cos();
    // R = Ry · Rx · Rz, columns are the card's right, down and facing axes.
    let rz = [[ca, -sa, 0.0], [sa, ca, 0.0], [0.0, 0.0, 1.0]];
    let rx = [[1.0, 0.0, 0.0], [0.0, cxr, -sx], [0.0, sx, cxr]];
    let ry = [[cyr, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cyr]];
    let mul = |a: [[f32; 3]; 3], b: [[f32; 3]; 3]| {
        let mut m = [[0.0f32; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
            }
        }
        m
    };
    let r = mul(ry, mul(rx, rz));
    let col = |j: usize| [r[0][j], r[1][j], r[2][j]];
    let (ux, uy, n) = (col(0), col(1), col(2));
    let p0 = [dx, dy, depth.max(-0.8) * f];
    let k = 1.0 / scale.max(0.01);
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // Camera at (0, 0, -f); the card's plane: n · (X - p0) = 0.
    let num = dot(n, [p0[0], p0[1], p0[2] + f]);
    for y in 0..h {
        for x in 0..w {
            let d = [x as f32 + 0.5 - cx, y as f32 + 0.5 - cy, f];
            let den = dot(n, d);
            if den.abs() < 1e-6 {
                continue;
            }
            let t = num / den;
            if t <= 0.0 {
                continue;
            }
            let hit = [d[0] * t - p0[0], d[1] * t - p0[1], d[2] * t - f - p0[2]];
            let su = dot(hit, ux) * k + cx - 0.5;
            let sv = dot(hit, uy) * k + cy - 0.5;
            if su < 0.0 || sv < 0.0 || su > (w - 1) as f32 || sv > (h - 1) as f32 {
                continue;
            }
            let o = (y * w + x) * 4;
            let (x0, y0) = (su as usize, sv as usize);
            let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
            let (fx, fy) = (su - x0 as f32, sv - y0 as f32);
            for c in 0..4 {
                let at = |xx: usize, yy: usize| src.data[(yy * w + xx) * 4 + c] as f32;
                let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
                let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
                out.data[o + c] = (top * (1.0 - fy) + bottom * fy).round() as u8;
            }
        }
    }
    out
}

/// A sideways blur `r` pixels each way (motion blur of a fast pan).
pub fn blur_x(src: &RgbaFrame, r: usize) -> RgbaFrame {
    if r == 0 {
        return src.clone();
    }
    let (w, h) = (src.width as usize, src.height as usize);
    let mut out = src.clone();
    let mut sums = vec![0u32; (w + 1) * 3];
    for y in 0..h {
        let row = &src.data[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            for c in 0..3 {
                sums[(x + 1) * 3 + c] = sums[x * 3 + c] + row[x * 4 + c] as u32;
            }
        }
        for x in 0..w {
            let (a, b) = (x.saturating_sub(r), (x + r + 1).min(w));
            for c in 0..3 {
                out.data[(y * w + x) * 4 + c] = ((sums[b * 3 + c] - sums[a * 3 + c]) / (b - a) as u32) as u8;
            }
        }
    }
    out
}

/// Red and blue pulled apart, and bands of lines pushed sideways.
fn glitch(src: &RgbaFrame, e: f32, p: f32) -> RgbaFrame {
    let (w, h) = (src.width as usize, src.height as usize);
    let mut out = src.clone();
    let split = (0.02 * w as f32 * e) as i64;
    // The same bands every run, changing a few times over the effect.
    let seed = (p * 7.0) as u32;
    let band = (h / 12).max(1);
    for y in 0..h {
        let b = (y / band) as u32;
        let hash = (b.wrapping_mul(2_654_435_761) ^ seed.wrapping_mul(40_503)).rotate_left(13);
        let push = if hash.is_multiple_of(3) && e > 0.2 { ((hash >> 8) % 100) as i64 - 50 } else { 0 };
        let push = (push as f32 / 50.0 * 0.06 * w as f32 * e) as i64;
        for x in 0..w as i64 {
            let o = (y * w + x as usize) * 4;
            let at = |dx: i64, c: usize| src.data[(y * w + (x - push + dx).clamp(0, w as i64 - 1) as usize) * 4 + c];
            out.data[o] = at(split, 0);
            out.data[o + 1] = at(0, 1);
            out.data[o + 2] = at(-split, 2);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::Time;

    fn frame(w: u32, h: u32) -> RgbaFrame {
        // Left half red, right half blue.
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..h {
            for x in 0..w {
                data.extend_from_slice(if x < w / 2 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
            }
        }
        RgbaFrame { width: w, height: h, data, time: Time::ZERO }
    }

    fn px(f: &RgbaFrame, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * f.width + x) * 4) as usize;
        [f.data[i], f.data[i + 1], f.data[i + 2]]
    }

    #[test]
    fn effects_peak_on_the_cut_and_vanish_at_the_ends() {
        let f = frame(64, 36);
        for kind in
            [TransitionKind::Flash, TransitionKind::ZoomPunch, TransitionKind::Shake, TransitionKind::Spin, TransitionKind::WhipPan, TransitionKind::Glitch]
        {
            assert_eq!(over_cut(&f, kind, 0.0, false).data, f.data, "{kind:?} at the start");
            assert_ne!(over_cut(&f, kind, 0.45, false).data, f.data, "{kind:?} near the cut");
        }
        assert_eq!(strength(0.5), 1.0);
    }

    #[test]
    fn a_flash_goes_white_and_a_punch_zooms_in() {
        let f = frame(64, 36);
        assert_eq!(px(&over_cut(&f, TransitionKind::Flash, 0.5, false), 5, 5), [255, 255, 255]);
        // Zoomed in: a point a quarter in from the left is now nearer the
        // middle, so the left edge is still red but red reaches less far.
        let z = transform(&f, 2.0, 0.0, 0.0, 0.0);
        assert_eq!(px(&z, 20, 18), [255, 0, 0]);
        assert_eq!(px(&z, 40, 18), [0, 0, 255]);
        // Shrunk, the edges are clear so the tracks below show.
        let small = transform(&f, 0.5, 0.0, 0.0, 0.0);
        assert_eq!(small.data[3], 0);
        assert_eq!(small.data[((18 * 64 + 32) * 4 + 3) as usize], 255);
        // Half a turn swaps the sides.
        let s = transform(&f, 1.0, std::f32::consts::PI, 0.0, 0.0);
        assert_eq!(px(&s, 5, 18), [0, 0, 255]);
    }

    #[test]
    fn a_whip_pan_goes_the_other_way_in_arabic() {
        let f = frame(64, 36);
        let ltr = over_cut(&f, TransitionKind::WhipPan, 0.3, false);
        let rtl = over_cut(&f, TransitionKind::WhipPan, 0.3, true);
        assert_ne!(ltr.data, rtl.data);
    }
}
