//! A character that looks like someone, from one photo or a frame of their
//! video: the skin, hair and clothes colours are read around the face, and
//! a head cover is noticed when the same cloth colour frames the face. It
//! is a cartoon likeness, not a copy, and is only made with the person's
//! consent; the look is marked so the video gets the AI label.

use qassa_timeline::{FigureKind, FigureLook, HairStyle, HeadCover};

/// The middle colour of a box of the picture (x, y, w, h as shares of it).
fn median(rgba: &[u8], width: u32, height: u32, b: [f32; 4]) -> Option<[u8; 3]> {
    let (w, h) = (width as f32, height as f32);
    let x0 = (b[0] * w).max(0.0) as u32;
    let y0 = (b[1] * h).max(0.0) as u32;
    let x1 = ((b[0] + b[2]) * w).min(w) as u32;
    let y1 = ((b[1] + b[3]) * h).min(h) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let mut px: Vec<[u8; 3]> = Vec::new();
    let step = (((x1 - x0) * (y1 - y0)) as f32 / 4000.0).sqrt().max(1.0) as u32;
    for y in (y0..y1).step_by(step as usize) {
        for x in (x0..x1).step_by(step as usize) {
            let i = ((y * width + x) * 4) as usize;
            if i + 3 < rgba.len() && rgba[i + 3] > 128 {
                px.push([rgba[i], rgba[i + 1], rgba[i + 2]]);
            }
        }
    }
    if px.is_empty() {
        return None;
    }
    let mut out = [0u8; 3];
    for (k, o) in out.iter_mut().enumerate() {
        let mut ch: Vec<u8> = px.iter().map(|p| p[k]).collect();
        ch.sort_unstable();
        *o = ch[ch.len() / 2];
    }
    Some(out)
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn distance(a: [u8; 3], b: [u8; 3]) -> f32 {
    let d = |i: usize| (a[i] as f32 - b[i] as f32).powi(2);
    (d(0) + d(1) + d(2)).sqrt()
}

/// Colours a little brighter and cleaner, as a cartoon would draw them.
fn cartoon(c: [u8; 3]) -> [u8; 3] {
    let mean = (c[0] as f32 + c[1] as f32 + c[2] as f32) / 3.0;
    c.map(|v| (mean + (v as f32 - mean) * 1.15 + 8.0).clamp(0.0, 255.0) as u8)
}

/// A look like the person in the picture. `face` is the face's box
/// (left, top, width, height as shares of the picture), from face finding.
pub fn look_from_photo(rgba: &[u8], width: u32, height: u32, face: [f32; 4], kind: FigureKind) -> FigureLook {
    let [fx, fy, fw, fh] = face;
    let skin = median(rgba, width, height, [fx + fw * 0.3, fy + fh * 0.45, fw * 0.4, fh * 0.25]).unwrap_or([224, 172, 138]);
    let above = median(rgba, width, height, [fx + fw * 0.2, fy - fh * 0.25, fw * 0.6, fh * 0.2]);
    let left = median(rgba, width, height, [fx - fw * 0.22, fy + fh * 0.3, fw * 0.16, fh * 0.4]);
    let right = median(rgba, width, height, [fx + fw * 1.06, fy + fh * 0.3, fw * 0.16, fh * 0.4]);
    let below = median(rgba, width, height, [fx + fw * 0.1, fy + fh * 1.45, fw * 0.8, fh * 0.6]);
    let far = median(rgba, width, height, [fx - fw * 1.2, fy - fh * 0.2, fw * 0.4, fh * 0.4]);
    let mut l = crate::words::base_look(kind);
    l.skin = hex(cartoon(skin));
    l.from_photo = true;
    if let Some(top) = below {
        l.top = hex(cartoon(top));
    }
    // The same cloth colour above and on both sides of the face, not skin and
    // not the background: a hijab (or a ghutra when light and on a man).
    if let (Some(a), Some(lf), Some(rt)) = (above, left, right) {
        let cloth = distance(a, lf) < 60.0 && distance(a, rt) < 60.0 && distance(a, skin) > 70.0 && far.is_none_or(|b| distance(a, b) > 50.0);
        if cloth {
            let light = a.iter().map(|&v| v as u32).sum::<u32>() > 600;
            l.cover = if kind == FigureKind::Man && light { HeadCover::Ghutra } else { HeadCover::Hijab };
            l.cover_colour = hex(cartoon(a));
            if l.cover == HeadCover::Ghutra {
                l.robe = true;
            }
            return l;
        }
    }
    match above {
        // Hair above the face, unless it looks like the background or skin.
        Some(a) if distance(a, skin) > 45.0 && far.is_none_or(|b| distance(a, b) > 40.0) => {
            l.hair_colour = hex(a);
            if kind == FigureKind::Woman || kind == FigureKind::Girl {
                // Long hair shows beside the face too.
                let beside = [left, right].iter().flatten().filter(|c| distance(**c, a) < 50.0).count();
                l.hair = if beside >= 1 { HairStyle::Long } else { HairStyle::Bun };
            }
        }
        Some(_) if kind == FigureKind::Man => l.hair = HairStyle::Bald,
        _ => {}
    }
    // A beard: the lower face much darker than the cheeks.
    if kind == FigureKind::Man {
        if let Some(chin) = median(rgba, width, height, [fx + fw * 0.3, fy + fh * 0.85, fw * 0.4, fh * 0.15]) {
            let lum = |c: [u8; 3]| c[0] as f32 * 0.3 + c[1] as f32 * 0.59 + c[2] as f32 * 0.11;
            if lum(chin) < lum(skin) * 0.6 {
                l.beard = true;
                l.hair_colour = hex(chin);
            }
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain picture: background, then a face box with things around it.
    fn picture(paint: impl Fn(f32, f32) -> [u8; 3]) -> Vec<u8> {
        let (w, h) = (200u32, 200u32);
        let mut v = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let c = paint(x as f32 / w as f32, y as f32 / h as f32);
                v.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        v
    }

    const FACE: [f32; 4] = [0.4, 0.3, 0.2, 0.25];

    #[test]
    fn skin_hair_and_shirt_colours_are_read() {
        let img = picture(|x, y| {
            if (0.4..0.6).contains(&x) && (0.3..0.55).contains(&y) {
                [210, 160, 130]
            } else if (0.38..0.62).contains(&x) && (0.2..0.3).contains(&y) {
                [30, 20, 15]
            } else if y > 0.62 && (0.3..0.7).contains(&x) {
                [200, 40, 40]
            } else {
                [120, 200, 240]
            }
        });
        let l = look_from_photo(&img, 200, 200, FACE, FigureKind::Woman);
        assert!(l.from_photo);
        assert_eq!(l.cover, HeadCover::None);
        let skin = qassa_timeline::hex_rgb(&l.skin).unwrap();
        assert!(skin[0] > 190 && skin[2] < 160, "{skin:?}");
        let top = qassa_timeline::hex_rgb(&l.top).unwrap();
        assert!(top[0] > 180 && top[1] < 80, "{top:?}");
        assert_eq!(l.hair_colour, "#1e140f");
    }

    #[test]
    fn a_hijab_is_noticed() {
        let img = picture(|x, y| {
            if (0.4..0.6).contains(&x) && (0.3..0.55).contains(&y) {
                [215, 170, 140]
            } else if (0.3..0.7).contains(&x) && (0.15..0.65).contains(&y) {
                [40, 70, 160]
            } else {
                [235, 235, 230]
            }
        });
        let l = look_from_photo(&img, 200, 200, FACE, FigureKind::Woman);
        assert_eq!(l.cover, HeadCover::Hijab);
        let c = qassa_timeline::hex_rgb(&l.cover_colour).unwrap();
        assert!(c[2] > 140 && c[0] < 80, "{c:?}");
    }
}
