//! Colour: how bright, contrasty, colourful and warm the video is, and how
//! lifted its blacks are, turned into the timeline's Look sliders (the
//! amounts that would give an ordinary video the same feel).

use crate::recipe::StyleLook;
use crate::shots::median;

/// The brightness an ordinary, well exposed video sits around.
const NORMAL_LUMA: f32 = 0.46;
/// Its usual spread of brightness.
const NORMAL_SPREAD: f32 = 0.21;
/// Its usual saturation.
const NORMAL_SATURATION: f32 = 0.33;
/// How far each Look slider moves the picture at its end (as in the renderer).
const WARMTH: f32 = 0.16;
const CONTRAST: f32 = 0.7;
const FADE: f32 = 0.14;

/// Measures of one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameColour {
    pub luma: f32,
    pub spread: f32,
    pub saturation: f32,
    /// Red over blue: above 0 warm, below 0 cool (-1 to 1).
    pub cast: f32,
    /// The brightness only the darkest 2 % of pixels are below.
    pub black: f32,
}

pub fn measure(data: &[u8]) -> FrameColour {
    let (mut sum, mut sq, mut r, mut b, mut s, mut n) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
    let mut lumas = [0u32; 256];
    for px in data.as_chunks::<4>().0 {
        let (pr, pg, pb) = (px[0] as f64 / 255.0, px[1] as f64 / 255.0, px[2] as f64 / 255.0);
        let y = pr * 0.2126 + pg * 0.7152 + pb * 0.0722;
        let (hi, lo) = (pr.max(pg).max(pb), pr.min(pg).min(pb));
        sum += y;
        sq += y * y;
        r += pr;
        b += pb;
        s += if hi > 0.0 { (hi - lo) / hi } else { 0.0 };
        n += 1.0;
        lumas[(y * 255.0).round().clamp(0.0, 255.0) as usize] += 1;
    }
    let n = n.max(1.0);
    let luma = sum / n;
    let mut seen = 0u32;
    let cut = (n * 0.02) as u32;
    let black = lumas.iter().position(|&c| {
        seen += c;
        seen > cut
    });
    FrameColour {
        luma: luma as f32,
        spread: (sq / n - luma * luma).max(0.0).sqrt() as f32,
        saturation: (s / n) as f32,
        cast: ((r - b) / (r + b).max(1e-6)) as f32,
        black: black.unwrap_or(0) as f32 / 255.0,
    }
}

/// The Look that gives an ordinary video the feel of frames like these.
pub fn look_of(frames: &[FrameColour]) -> StyleLook {
    if frames.is_empty() {
        return StyleLook::default();
    }
    let mid = |f: &dyn Fn(&FrameColour) -> f32| median(&mut frames.iter().map(f).collect::<Vec<f32>>());
    let (luma, spread, sat, cast, black) = (mid(&|f| f.luma), mid(&|f| f.spread), mid(&|f| f.saturation), mid(&|f| f.cast), mid(&|f| f.black));
    // Light bends the middle tones: normal^gamma = luma, gamma = 2^(-1.2 light).
    let gamma = luma.clamp(0.03, 0.97).ln() / NORMAL_LUMA.ln();
    let light = -gamma.log2() / 1.2;
    let contrast = (spread / NORMAL_SPREAD - 1.0) / CONTRAST;
    let colour = sat / NORMAL_SATURATION - 1.0;
    // Warmth's gains move red up and blue down by WARMTH each at full.
    let warmth = cast / WARMTH;
    let fade = (black - 0.03) / FADE;
    let r = |v: f32, lo: f32, hi: f32| {
        let v = (v.clamp(lo, hi) * 100.0).round() / 100.0;
        if v.abs() < 0.04 {
            0.0
        } else {
            v
        }
    };
    StyleLook {
        light: r(light * 0.8, -0.6, 0.6),
        contrast: r(contrast * 0.8, -0.6, 0.6),
        colour: r(colour * 0.7, -1.0, 0.6),
        warmth: r(warmth * 0.7, -0.7, 0.7),
        fade: r(fade, 0.0, 0.6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(f: impl Fn(usize) -> [u8; 3]) -> Vec<u8> {
        (0..64 * 64)
            .flat_map(|i| {
                let p = f(i);
                [p[0], p[1], p[2], 255]
            })
            .collect()
    }

    #[test]
    fn warm_bright_and_faded_pictures_read_as_such() {
        // A spread of tones, like a real scene.
        let ramp = |i: usize| (i % 64) as u8 * 4;
        let plain = look_of(&[measure(&frame(|i| [ramp(i), ramp(i), ramp(i)]))]);
        assert!(plain.warmth == 0.0 && plain.fade < 0.2, "{plain:?}");
        let warm = look_of(&[measure(&frame(|i| [ramp(i).saturating_add(30), ramp(i), ramp(i).saturating_sub(30)]))]);
        assert!(warm.warmth > 0.3, "{warm:?}");
        let cool = look_of(&[measure(&frame(|i| [ramp(i).saturating_sub(30), ramp(i), ramp(i).saturating_add(30)]))]);
        assert!(cool.warmth < -0.3, "{cool:?}");
        let faded = look_of(&[measure(&frame(|i| [ramp(i) / 2 + 60, ramp(i) / 2 + 60, ramp(i) / 2 + 60]))]);
        assert!(faded.fade > 0.2 && faded.contrast < 0.0, "{faded:?}");
        let dark = look_of(&[measure(&frame(|i| [ramp(i) / 3, ramp(i) / 3, ramp(i) / 3]))]);
        assert!(dark.light < -0.2, "{dark:?}");
    }
}
