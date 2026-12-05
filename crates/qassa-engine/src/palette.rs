//! Brand colours from a picture: the colours a logo or photo is made of, and
//! three ready palettes with a text colour that is easy to read on each.

use serde::Serialize;

/// "#rrggbb".
pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn channel(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance.
pub fn luminance([r, g, b]: [u8; 3]) -> f64 {
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

/// WCAG contrast ratio, 1 to 21.
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Normal-size text needs 4.5:1 to be easy to read.
pub const READABLE: f64 = 4.5;
const WHITE: [u8; 3] = [255, 255, 255];
const NEAR_BLACK: [u8; 3] = [17, 17, 17];

/// White or near-black, whichever reads better on `bg`.
pub fn text_on(bg: [u8; 3]) -> [u8; 3] {
    if contrast(bg, WHITE) >= contrast(bg, NEAR_BLACK) {
        WHITE
    } else {
        NEAR_BLACK
    }
}

fn hsl([r, g, b]: [u8; 3]) -> (f64, f64, f64) {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn from_hsl(h: f64, s: f64, l: f64) -> [u8; 3] {
    if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        return [v, v, v];
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)]
}

/// The same hue, darker or lighter until `text` reads on it.
fn readable_with(bg: [u8; 3], text: [u8; 3]) -> [u8; 3] {
    let (h, s, mut l) = hsl(bg);
    let darker = luminance(text) > 0.5;
    for _ in 0..40 {
        let c = from_hsl(h, s, l);
        if contrast(c, text) >= READABLE {
            return c;
        }
        l = if darker { (l - 0.025).max(0.0) } else { (l + 0.025).min(1.0) };
    }
    from_hsl(h, s, l)
}

/// The main colours of RGBA pixels, most used first (up to `most`). Clear
/// pixels are skipped; colours close to each other count as one.
pub fn main_colours(rgba: &[u8], most: usize) -> Vec<[u8; 3]> {
    let mut counts = std::collections::HashMap::<u16, (u64, [u64; 3])>::new();
    for p in rgba.as_chunks::<4>().0.iter() {
        if p[3] < 128 {
            continue;
        }
        let key = ((p[0] as u16 >> 4) << 8) | ((p[1] as u16 >> 4) << 4) | (p[2] as u16 >> 4);
        let e = counts.entry(key).or_insert((0, [0; 3]));
        e.0 += 1;
        for i in 0..3 {
            e.1[i] += p[i] as u64;
        }
    }
    let mut buckets: Vec<(u64, [u8; 3])> = counts.into_values().map(|(n, s)| (n, [(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8])).collect();
    buckets.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out: Vec<[u8; 3]> = Vec::new();
    for (_, c) in buckets {
        let close = out.iter().any(|o| o.iter().zip(c).map(|(a, b)| (*a as i32 - b as i32).pow(2)).sum::<i32>() < 40 * 40);
        if !close {
            out.push(c);
            if out.len() == most {
                break;
            }
        }
    }
    out
}

/// A ready palette: an accent with a text colour that reads on it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    /// "picture", "bold" or "soft".
    pub id: &'static str,
    pub accent: String,
    pub text: String,
    /// The picture's colours, for quick picks.
    pub colours: Vec<String>,
    /// The text on the accent, as a WCAG ratio (4.5 or more).
    pub contrast: f64,
}

/// Three palettes from a picture's pixels: its own main colour, a bold one
/// with white text, and a soft tint with dark text. Empty when the picture
/// has no visible pixels.
pub fn palettes(rgba: &[u8]) -> Vec<Palette> {
    let colours = main_colours(rgba, 6);
    let Some(&first) = colours.first() else { return Vec::new() };
    // Accents want colour: the most used colour that isn't nearly grey,
    // black or white, else the most used one.
    let vivid = colours.iter().copied().find(|c| {
        let (_, s, l) = hsl(*c);
        s > 0.25 && (0.12..0.9).contains(&l)
    });
    let base = vivid.unwrap_or(first);
    let most_vivid = colours.iter().copied().max_by(|a, b| hsl(*a).1.total_cmp(&hsl(*b).1)).unwrap_or(base);
    let swatches: Vec<String> = colours.iter().map(|c| hex(*c)).collect();
    let make = |id, bg: [u8; 3], text: [u8; 3]| Palette {
        id,
        accent: hex(bg),
        text: hex(text),
        colours: swatches.clone(),
        contrast: (contrast(bg, text) * 10.0).floor() / 10.0,
    };
    let own_text = text_on(base);
    let own = readable_with(base, own_text);
    let bold = readable_with(most_vivid, WHITE);
    let (h, s, _) = hsl(base);
    let soft = readable_with(from_hsl(h, (s * 0.6).min(0.7), 0.82), NEAR_BLACK);
    vec![make("picture", own, own_text), make("bold", bold, WHITE), make("soft", soft, NEAR_BLACK)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(parts: &[([u8; 4], usize)]) -> Vec<u8> {
        parts.iter().flat_map(|(c, n)| std::iter::repeat_n(*c, *n).flatten()).collect()
    }

    #[test]
    fn contrast_matches_wcag() {
        assert!((contrast([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 0.01);
        assert!((contrast([255, 255, 255], [255, 255, 255]) - 1.0).abs() < 0.01);
        assert_eq!(text_on([255, 220, 0]), NEAR_BLACK, "dark text on yellow");
        assert_eq!(text_on([20, 40, 120]), WHITE, "white text on navy");
    }

    #[test]
    fn finds_a_logos_colours_and_skips_clear_pixels() {
        let logo = picture(&[([0, 0, 0, 0], 5000), ([230, 60, 40, 255], 600), ([255, 255, 255, 255], 300), ([30, 30, 30, 255], 100)]);
        let found = main_colours(&logo, 6);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0], [230, 60, 40]);
        assert!(main_colours(&picture(&[([9, 9, 9, 0], 10)]), 6).is_empty());
    }

    #[test]
    fn every_palette_is_easy_to_read() {
        for logo in [
            picture(&[([230, 60, 40, 255], 600), ([255, 255, 255, 255], 300)]),
            picture(&[([255, 230, 0, 255], 500)]),
            picture(&[([250, 250, 250, 255], 500), ([10, 10, 10, 255], 100)]),
            picture(&[([40, 180, 120, 255], 50), ([70, 90, 200, 255], 40)]),
        ] {
            let p = palettes(&logo);
            assert_eq!(p.iter().map(|p| p.id).collect::<Vec<_>>(), ["picture", "bold", "soft"]);
            for x in &p {
                assert!(x.contrast >= READABLE, "{x:?}");
                assert!(x.accent.starts_with('#') && x.accent.len() == 7);
            }
        }
        assert!(palettes(&[]).is_empty());
    }

    #[test]
    fn the_own_palette_keeps_the_logo_colour_when_it_already_reads() {
        let p = palettes(&picture(&[([20, 40, 120, 255], 100)]));
        assert_eq!(p[0].accent, "#142878");
        assert_eq!(p[0].text, "#ffffff");
    }
}
