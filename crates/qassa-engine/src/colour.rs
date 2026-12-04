//! Colouring a clip's picture: light, contrast, saturation, warmth and fade,
//! done with one lookup table per channel and a saturation mix, so it is
//! cheap enough for live preview. "Auto fix" measures a frame and suggests a
//! gentle look that brings it to a normal exposure and neutral colour.

use qassa_media::RgbaFrame;
use qassa_timeline::Look;

/// How far each slider can go at its end.
const WARMTH: f32 = 0.16;
const CONTRAST: f32 = 0.7;
const FADE: f32 = 0.14;

/// Rec. 709 luma weights.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

fn tables(look: &Look) -> [[u8; 256]; 3] {
    // Light bends the middle tones and keeps black and white where they are.
    let gamma = 2f32.powf(-look.light * 1.2);
    let k = 1.0 + look.contrast * CONTRAST;
    let gains = [1.0 + look.warmth * WARMTH, 1.0 + look.warmth * WARMTH * 0.15, 1.0 - look.warmth * WARMTH];
    let lift = look.fade.max(0.0) * FADE;
    let mut out = [[0u8; 256]; 3];
    for (c, table) in out.iter_mut().enumerate() {
        for (i, v) in table.iter_mut().enumerate() {
            let mut x = (i as f32 / 255.0).powf(gamma);
            // Contrast pivots on the middle grey, with soft ends instead of clipping.
            x = 0.5 + (x - 0.5) * k;
            x = if k > 1.0 { soft_clip(x) } else { x.clamp(0.0, 1.0) };
            x = (x * gains[c]).clamp(0.0, 1.0);
            x = lift + x * (1.0 - lift);
            *v = (x * 255.0).round() as u8;
        }
    }
    out
}

/// Rolls values past 0 or 1 back in smoothly over the last tenth.
fn soft_clip(x: f32) -> f32 {
    let knee = 0.1;
    if x > 1.0 - knee {
        1.0 - knee * (-(x - (1.0 - knee)) / knee).exp()
    } else if x < knee {
        knee * ((x - knee) / knee).exp()
    } else {
        x
    }
}

/// Colours the frame in place.
pub fn apply(frame: &mut RgbaFrame, look: &Look) {
    if look.is_plain() {
        return;
    }
    let t = tables(look);
    let sat = 1.0 + look.colour;
    for px in frame.data.chunks_exact_mut(4) {
        let mut rgb = [t[0][px[0] as usize] as f32, t[1][px[1] as usize] as f32, t[2][px[2] as usize] as f32];
        if (sat - 1.0).abs() > 1e-4 {
            let y = rgb[0] * LUMA[0] + rgb[1] * LUMA[1] + rgb[2] * LUMA[2];
            for v in rgb.iter_mut() {
                *v = (y + (*v - y) * sat).clamp(0.0, 255.0);
            }
        }
        px[0] = rgb[0].round() as u8;
        px[1] = rgb[1].round() as u8;
        px[2] = rgb[2].round() as u8;
    }
}

/// Simple measures of a frame, all from 0 to 1.
#[derive(Debug, Clone, Copy)]
pub struct Measure {
    pub luma: f32,
    pub spread: f32,
    pub red: f32,
    pub blue: f32,
    pub saturation: f32,
}

pub fn measure(frame: &RgbaFrame) -> Measure {
    let (mut sum, mut sq, mut r, mut b, mut s, mut n) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
    // Every fourth pixel is plenty.
    for px in frame.data.chunks_exact(4).step_by(4) {
        let (pr, pg, pb) = (px[0] as f64 / 255.0, px[1] as f64 / 255.0, px[2] as f64 / 255.0);
        let y = pr * 0.2126 + pg * 0.7152 + pb * 0.0722;
        let (hi, lo) = (pr.max(pg).max(pb), pr.min(pg).min(pb));
        sum += y;
        sq += y * y;
        r += pr;
        b += pb;
        s += if hi > 0.0 { (hi - lo) / hi } else { 0.0 };
        n += 1.0;
    }
    let n = n.max(1.0);
    let luma = sum / n;
    Measure {
        luma: luma as f32,
        spread: (sq / n - luma * luma).max(0.0).sqrt() as f32,
        red: (r / n) as f32,
        blue: (b / n) as f32,
        saturation: (s / n) as f32,
    }
}

/// A gentle correction towards a well-exposed, neutral picture. Pictures
/// that are fine already get (almost) nothing.
pub fn auto_look(frame: &RgbaFrame) -> Look {
    let m = measure(frame);
    let target = 0.46f32;
    let luma = m.luma.clamp(0.02, 0.98);
    // luma^gamma = target, gamma = 2^(-1.2 light)
    let gamma = target.ln() / luma.ln();
    let mut light = (-gamma.log2() / 1.2).clamp(-0.6, 0.7);
    if (m.luma - target).abs() < 0.04 {
        light = 0.0;
    }
    // Grey world: a blue cast is warmed, an orange cast cooled, halfway.
    let cast = (m.blue - m.red) / (m.blue + m.red).max(0.05);
    let mut warmth = (cast / (2.0 * WARMTH) * 0.5).clamp(-0.5, 0.5);
    if warmth.abs() < 0.05 {
        warmth = 0.0;
    }
    let mut contrast = ((0.21 / m.spread.max(0.03)) - 1.0).clamp(-0.2, 0.35) * 0.6;
    if contrast.abs() < 0.04 {
        contrast = 0.0;
    }
    let colour = if m.saturation < 0.22 { 0.2 } else if m.saturation > 0.6 { -0.1 } else { 0.0 };
    let r = |v: f32| (v * 100.0).round() / 100.0;
    Look { preset: Some("auto".into()), light: r(light), contrast: r(contrast), colour: r(colour), warmth: r(warmth), fade: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::Time;

    fn flat(rgb: [u8; 3]) -> RgbaFrame {
        let mut data = Vec::new();
        for _ in 0..64 * 64 {
            data.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        RgbaFrame { width: 64, height: 64, data, time: Time::ZERO }
    }

    #[test]
    fn a_plain_look_changes_nothing() {
        let mut f = flat([10, 120, 240]);
        apply(&mut f, &Look::default());
        assert_eq!(&f.data[..4], &[10, 120, 240, 255]);
    }

    #[test]
    fn each_slider_moves_the_picture_the_right_way() {
        let grey = [128, 128, 128];
        let px = |look: Look| {
            let mut f = flat(grey);
            apply(&mut f, &look);
            [f.data[0], f.data[1], f.data[2]]
        };
        assert!(px(Look { light: 0.5, ..Default::default() })[1] > 150);
        assert!(px(Look { light: -0.5, ..Default::default() })[1] < 105);
        let warm = px(Look { warmth: 1.0, ..Default::default() });
        assert!(warm[0] > warm[2] + 30, "{warm:?}");
        let mut f = flat([200, 60, 60]);
        apply(&mut f, &Look { colour: -1.0, ..Default::default() });
        assert!(f.data[0].abs_diff(f.data[1]) <= 1 && f.data[1].abs_diff(f.data[2]) <= 1, "black and white");
        let mut f = flat([0, 0, 0]);
        apply(&mut f, &Look { fade: 1.0, ..Default::default() });
        assert!(f.data[0] > 25, "faded blacks are lifted");
        // Contrast keeps the middle and pushes the ends apart, without clipping hard.
        let mut dark = flat([60, 60, 60]);
        apply(&mut dark, &Look { contrast: 1.0, ..Default::default() });
        assert!(dark.data[0] < 40);
        let mut bright = flat([250, 250, 250]);
        apply(&mut bright, &Look { contrast: 1.0, ..Default::default() });
        assert!(bright.data[0] >= 245);
    }

    #[test]
    fn auto_fix_brightens_dark_cools_orange_and_leaves_good_pictures_alone() {
        let dark = auto_look(&flat([40, 40, 40]));
        assert!(dark.light > 0.3, "{dark:?}");
        let mut f = flat([40, 40, 40]);
        apply(&mut f, &dark);
        assert!(f.data[0] > 80, "brighter after: {}", f.data[0]);

        let orange = auto_look(&flat([190, 120, 70]));
        assert!(orange.warmth < -0.2, "{orange:?}");

        // A normal, colourful scene with a spread of tones.
        let mut data = Vec::new();
        for i in 0..64 * 64 {
            let v = (i % 64) as u8 * 3 + 60;
            data.extend_from_slice(&[v, v.saturating_sub(40), v.saturating_sub(10), 255]);
        }
        let ok = auto_look(&RgbaFrame { width: 64, height: 64, data, time: Time::ZERO });
        assert!(ok.light.abs() < 0.25 && ok.warmth.abs() < 0.3, "{ok:?}");
    }
}
