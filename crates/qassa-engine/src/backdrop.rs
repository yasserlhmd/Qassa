//! Putting something else behind the person: the frame is blended with a
//! new background through the clip's mask (made beforehand by qassa-matte).

use qassa_matte::Mask;
use qassa_media::RgbaFrame;
use qassa_timeline::Backdrop;

/// Blends `frame` over its new background. `picture` is the backdrop image
/// already sized to cover the frame, for an image backdrop.
pub fn apply(frame: &mut RgbaFrame, mask: &Mask, backdrop: &Backdrop, picture: Option<&RgbaFrame>) {
    let (w, h) = (frame.width as usize, frame.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let blurred = matches!(backdrop, Backdrop::Blur).then(|| blur(frame));
    let colour = backdrop.rgb();
    // Images are centred if a pixel or two larger than the frame.
    let pic_at = |x: usize, y: usize| -> Option<[u8; 3]> {
        let p = picture?;
        let ox = (p.width as usize).saturating_sub(w) / 2;
        let oy = (p.height as usize).saturating_sub(h) / 2;
        let (px, py) = ((x + ox).min(p.width as usize - 1), (y + oy).min(p.height as usize - 1));
        let i = (py * p.width as usize + px) * 4;
        Some([p.data[i], p.data[i + 1], p.data[i + 2]])
    };
    for y in 0..h {
        let fy = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let a = mask.sample((x as f32 + 0.5) / w as f32, fy);
            if a >= 0.999 {
                continue;
            }
            let i = (y * w + x) * 4;
            let bg = match (&blurred, colour) {
                (Some(b), _) => [b.data[i], b.data[i + 1], b.data[i + 2]],
                (None, Some(c)) => c,
                (None, None) => pic_at(x, y).unwrap_or([0, 0, 0]),
            };
            for c in 0..3 {
                frame.data[i + c] = (frame.data[i + c] as f32 * a + bg[c] as f32 * (1.0 - a)).round() as u8;
            }
        }
    }
}

/// A strong, cheap blur: shrink a lot, smooth, and grow back smoothly.
pub fn blur(src: &RgbaFrame) -> RgbaFrame {
    let (w, h) = (src.width as usize, src.height as usize);
    let f = (w.max(h) / 48).max(1);
    let (sw, sh) = (w.div_ceil(f), h.div_ceil(f));
    let mut small = vec![[0f32; 3]; sw * sh];
    let mut count = vec![0f32; sw * sh];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let j = (y / f) * sw + x / f;
            for c in 0..3 {
                small[j][c] += src.data[i + c] as f32;
            }
            count[j] += 1.0;
        }
    }
    for (p, n) in small.iter_mut().zip(&count) {
        for v in p.iter_mut() {
            *v /= n.max(1.0);
        }
    }
    // Two passes of a 5-wide box each way.
    for _ in 0..2 {
        small = box_pass(&small, sw, sh, true);
        small = box_pass(&small, sw, sh, false);
    }
    let mut out = src.clone();
    for y in 0..h {
        let sy = ((y as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
        let (y0, ty) = (sy as usize, sy.fract());
        let y1 = (y0 + 1).min(sh - 1);
        for x in 0..w {
            let sx = ((x as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
            let (x0, tx) = (sx as usize, sx.fract());
            let x1 = (x0 + 1).min(sw - 1);
            let i = (y * w + x) * 4;
            for c in 0..3 {
                let top = small[y0 * sw + x0][c] * (1.0 - tx) + small[y0 * sw + x1][c] * tx;
                let bottom = small[y1 * sw + x0][c] * (1.0 - tx) + small[y1 * sw + x1][c] * tx;
                out.data[i + c] = (top * (1.0 - ty) + bottom * ty).round() as u8;
            }
        }
    }
    out
}

fn box_pass(src: &[[f32; 3]], w: usize, h: usize, across: bool) -> Vec<[f32; 3]> {
    let r = 2i64;
    let mut out = vec![[0f32; 3]; src.len()];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0f32; 3];
            let mut n = 0f32;
            for d in -r..=r {
                let (xx, yy) = if across { (x as i64 + d, y as i64) } else { (x as i64, y as i64 + d) };
                if xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64 {
                    continue;
                }
                let p = src[yy as usize * w + xx as usize];
                for c in 0..3 {
                    sum[c] += p[c];
                }
                n += 1.0;
            }
            out[y * w + x] = [sum[0] / n, sum[1] / n, sum[2] / n];
        }
    }
    out
}
