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
const TINT: f32 = 0.12;
/// How far shadows and highlights move the tones they touch, at most.
const TONES: f32 = 0.22;

/// Rec. 709 luma weights.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// One channel's curve: light, contrast, warmth and fade, for a value from
/// 0 to 1. Shared by the picture and the .cube file so they match.
fn curve(x: f32, c: usize, look: &Look) -> f32 {
    // Light bends the middle tones and keeps black and white where they are.
    let gamma = 2f32.powf(-look.light * 1.2);
    let k = 1.0 + look.contrast * CONTRAST;
    let tint = [1.0 + look.tint * TINT * 0.35, 1.0 - look.tint * TINT, 1.0 + look.tint * TINT * 0.35][c];
    let gain = [1.0 + look.warmth * WARMTH, 1.0 + look.warmth * WARMTH * 0.15, 1.0 - look.warmth * WARMTH][c] * tint;
    let lift = look.fade.max(0.0) * FADE;
    let mut x = x.clamp(0.0, 1.0).powf(gamma);
    // Shadows touch the dark third and highlights the bright third; black
    // and white stay put (6.75 makes each bump peak at 1).
    if look.shadows != 0.0 {
        x += look.shadows * TONES * 6.75 * x * (1.0 - x) * (1.0 - x);
    }
    if look.highlights != 0.0 {
        x += look.highlights * TONES * 6.75 * x * x * (1.0 - x);
    }
    x = x.clamp(0.0, 1.0);
    // Contrast pivots on the middle grey, with soft ends instead of clipping.
    x = 0.5 + (x - 0.5) * k;
    x = if k > 1.0 { soft_clip(x) } else { x.clamp(0.0, 1.0) };
    x = (x * gain).clamp(0.0, 1.0);
    lift + x * (1.0 - lift)
}

/// The saturation mix after the curves (values from 0 to 1).
fn saturate(rgb: [f32; 3], look: &Look) -> [f32; 3] {
    let sat = 1.0 + look.colour;
    if (sat - 1.0).abs() <= 1e-4 {
        return rgb;
    }
    let y = rgb[0] * LUMA[0] + rgb[1] * LUMA[1] + rgb[2] * LUMA[2];
    rgb.map(|v| (y + (v - y) * sat).clamp(0.0, 1.0))
}

/// The look's colours for one colour (each channel 0 to 1).
pub fn grade(rgb: [f32; 3], look: &Look) -> [f32; 3] {
    if look.colour_is_plain() {
        return rgb.map(|v| v.clamp(0.0, 1.0));
    }
    let graded = saturate([curve(rgb[0], 0, look), curve(rgb[1], 1, look), curve(rgb[2], 2, look)], look);
    let graded = match lut_of(look) {
        Some((lut, k)) => mix_lut(graded, &lut, k),
        None => graded,
    };
    // A step inside a shape depends on where the pixel is: not part of a colour table.
    qassa_timeline::run_nodes(&look.nodes, graded, |n| if n.mask.is_some() { 0.0 } else { 1.0 })
}

/// The look's .cube grade and how much of it shows, when it has one that reads.
fn lut_of(look: &Look) -> Option<(std::sync::Arc<crate::lut::Lut3d>, f32)> {
    let k = look.lut_strength();
    if k < 1e-4 {
        return None;
    }
    crate::lut::load(look.lut.as_deref()?).ok().map(|l| (l, k))
}

fn mix_lut(rgb: [f32; 3], lut: &crate::lut::Lut3d, k: f32) -> [f32; 3] {
    let out = lut.sample(rgb);
    [0, 1, 2].map(|c| rgb[c] + (out[c] - rgb[c]) * k)
}

fn tables(look: &Look) -> [[u8; 256]; 3] {
    let mut out = [[0u8; 256]; 3];
    for (c, table) in out.iter_mut().enumerate() {
        for (i, v) in table.iter_mut().enumerate() {
            *v = (curve(i as f32 / 255.0, c, look) * 255.0).round() as u8;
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

/// Colours the frame in place, then adds grain, dark edges and bars.
pub fn apply(frame: &mut RgbaFrame, look: &Look) {
    if !look.colour_is_plain() {
        apply_colour(frame, look);
    }
    finish(frame, look);
}

/// Only the colours (no grain, edges or bars).
pub fn apply_colour(frame: &mut RgbaFrame, look: &Look) {
    let t = tables(look);
    let sat = 1.0 + look.colour;
    let (px, _) = frame.data.as_chunks_mut::<4>();
    for px in px {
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
    if let Some((lut, k)) = lut_of(look) {
        // The grade on a 33-point grid of this look's colours would be
        // faster, but the file's own table is already a grid: sample it.
        for px in frame.data.as_chunks_mut::<4>().0.iter_mut() {
            let rgb = mix_lut([px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0], &lut, k);
            px[0] = (rgb[0] * 255.0).round() as u8;
            px[1] = (rgb[1] * 255.0).round() as u8;
            px[2] = (rgb[2] * 255.0).round() as u8;
        }
    }
    apply_nodes(frame, &look.nodes);
}

/// The look's colour steps, in order, each in its own colour pick and shape.
pub fn apply_nodes(frame: &mut RgbaFrame, nodes: &[qassa_timeline::GradeNode]) {
    let live: Vec<&qassa_timeline::GradeNode> = nodes.iter().filter(|n| !n.is_plain()).collect();
    if live.is_empty() {
        return;
    }
    let (w, h) = (frame.width as usize, frame.height as usize);
    let (fw, fh) = (w as f32, h as f32);
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            let px = &mut frame.data[o..o + 4];
            let mut rgb = [px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0];
            for n in &live {
                let inside = n.mask.as_ref().map_or(1.0, |m| m.coverage((x as f32 + 0.5) / fw, (y as f32 + 0.5) / fh, fw, fh));
                rgb = n.apply(rgb, inside);
            }
            px[0] = (rgb[0] * 255.0).round() as u8;
            px[1] = (rgb[1] * 255.0).round() as u8;
            px[2] = (rgb[2] * 255.0).round() as u8;
        }
    }
}

/// Strongest grain: how far one pixel moves, out of 255, at amount 1.
const GRAIN: f32 = 34.0;
/// How dark the corners get at vignette 1.
const VIGNETTE: f32 = 0.65;

/// Grain, dark edges and letterbox bars, in that order (the bars stay black).
pub fn finish(frame: &mut RgbaFrame, look: &Look) {
    if look.grain > 1e-4 {
        grain(frame, look.grain);
    }
    if look.vignette > 1e-4 {
        vignette(frame, look.vignette);
    }
    if look.letterbox {
        letterbox(frame);
    }
}

/// A cheap, well-mixed hash: the same pixel at the same moment always
/// gets the same grain, so preview and export match.
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// The grain at pixel `i` of the frame at `seed`, from -1 to 1 (roughly
/// bell-shaped: the sum of two even spreads).
pub fn grain_at(seed: u32, i: u32) -> f32 {
    let h = hash(i.wrapping_mul(0x9e37_79b9) ^ seed);
    let a = (h & 0xffff) as f32 / 65535.0;
    let b = (h >> 16) as f32 / 65535.0;
    a + b - 1.0
}

/// Fine grey noise that changes every frame, strongest in the middle tones
/// (like film: deep blacks and clean whites show less).
pub fn grain(frame: &mut RgbaFrame, amount: f32) {
    let seed = hash(frame.time.0 as u32 ^ (frame.time.0 >> 32) as u32 ^ 0x51ed_270b);
    let k = amount.clamp(0.0, 1.0) * GRAIN;
    let (px, _) = frame.data.as_chunks_mut::<4>();
    for (i, px) in px.iter_mut().enumerate() {
        let y = (px[0] as f32 * LUMA[0] + px[1] as f32 * LUMA[1] + px[2] as f32 * LUMA[2]) / 255.0;
        let mid = 0.35 + 0.65 * (1.0 - (2.0 * y - 1.0).powi(2));
        let n = grain_at(seed, i as u32) * k * mid;
        for v in px.iter_mut().take(3) {
            *v = (*v as f32 + n).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// How much light is left at a point, from its distance to the middle (0 in
/// the middle, 1 at the corners): untouched in the middle, darkening
/// smoothly towards the corners.
pub fn vignette_gain(d: f32, amount: f32) -> f32 {
    let t = ((d - 0.35) / 0.65).clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    1.0 - amount.clamp(0.0, 1.0) * VIGNETTE * s
}

/// Darker edges, oval to the picture's shape.
pub fn vignette(frame: &mut RgbaFrame, amount: f32) {
    let (w, h) = (frame.width as usize, frame.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let cols: Vec<f32> = (0..w).map(|x| ((x as f32 + 0.5 - cx) / cx).powi(2)).collect();
    for y in 0..h {
        let dy = ((y as f32 + 0.5 - cy) / cy).powi(2);
        let row = &mut frame.data[y * w * 4..(y + 1) * w * 4];
        let (px, _) = row.as_chunks_mut::<4>();
        for (px, dx) in px.iter_mut().zip(&cols) {
            // 1 at the corners: the oval through them.
            let g = vignette_gain(((dx + dy) / 2.0).sqrt(), amount);
            for v in px.iter_mut().take(3) {
                *v = (*v as f32 * g).round() as u8;
            }
        }
    }
}

/// Black bars above and below, leaving a 2.39:1 band.
pub fn letterbox(frame: &mut RgbaFrame) {
    let bar = Look::letterbox_bar(frame.width, frame.height) as usize;
    if bar == 0 {
        return;
    }
    let (w, h) = (frame.width as usize, frame.height as usize);
    for y in (0..bar).chain(h - bar..h) {
        let (px, _) = frame.data[y * w * 4..(y + 1) * w * 4].as_chunks_mut::<4>();
        for px in px {
            *px = [0, 0, 0, 255];
        }
    }
}

/// Points along each side of the .cube file.
pub const CUBE_SIZE: usize = 33;

/// The look's colours as a 3D LUT in the .cube format (Adobe/Resolve), 33
/// points a side, red changing fastest. Only colour goes in: grain, dark
/// edges and bars depend on where a pixel is and when, which a LUT cannot
/// say, so they are left out.
pub fn cube(look: &Look, title: &str) -> String {
    let n = CUBE_SIZE;
    let clean: String = title.chars().filter(|c| *c != '"' && !c.is_control()).collect();
    let mut out = String::with_capacity(n * n * n * 26 + 200);
    out.push_str(&format!("TITLE \"{}\"\n", clean.trim()));
    out.push_str("# Made with Qassa. Colour only: grain, dark edges and cinema bars are not in a LUT.\n");
    out.push_str(&format!("LUT_3D_SIZE {n}\nDOMAIN_MIN 0.0 0.0 0.0\nDOMAIN_MAX 1.0 1.0 1.0\n"));
    let step = |i: usize| i as f32 / (n - 1) as f32;
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                let [r2, g2, b2] = grade([step(r), step(g), step(b)], look);
                out.push_str(&format!("{r2:.6} {g2:.6} {b2:.6}\n"));
            }
        }
    }
    out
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
    for px in frame.data.as_chunks::<4>().0.iter().step_by(4) {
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
    Measure { luma: luma as f32, spread: (sq / n - luma * luma).max(0.0).sqrt() as f32, red: (r / n) as f32, blue: (b / n) as f32, saturation: (s / n) as f32 }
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
    let colour = if m.saturation < 0.22 {
        0.2
    } else if m.saturation > 0.6 {
        -0.1
    } else {
        0.0
    };
    let r = |v: f32| (v * 100.0).round() / 100.0;
    Look { preset: Some("auto".into()), light: r(light), contrast: r(contrast), colour: r(colour), warmth: r(warmth), fade: 0.0, ..Default::default() }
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

    fn sized(w: u32, h: u32, rgb: [u8; 3]) -> RgbaFrame {
        RgbaFrame { width: w, height: h, data: [rgb[0], rgb[1], rgb[2], 255].repeat((w * h) as usize), time: Time::ZERO }
    }

    #[test]
    fn grade_matches_the_8_bit_picture() {
        let look = Look { light: 0.3, contrast: 0.4, colour: 0.5, warmth: -0.6, fade: 0.2, ..Default::default() };
        for rgb in [[10u8, 120, 240], [200, 60, 60], [128, 128, 128], [0, 0, 0], [255, 255, 255]] {
            let mut f = flat(rgb);
            apply(&mut f, &look);
            let g = grade(rgb.map(|v| v as f32 / 255.0), &look);
            for c in 0..3 {
                assert!((g[c] * 255.0 - f.data[c] as f32).abs() <= 2.5, "{rgb:?} channel {c}: {g:?} vs {:?}", &f.data[..3]);
            }
        }
        assert_eq!(grade([0.2, 0.4, 0.6], &Look::default()), [0.2, 0.4, 0.6], "no look, no change");
    }

    #[test]
    fn grain_is_even_handed_moves_each_frame_and_repeats_exactly() {
        let mut a = sized(64, 64, [128, 128, 128]);
        grain(&mut a, 0.5);
        let mean = a.data.as_chunks::<4>().0.iter().map(|p| p[0] as f64).sum::<f64>() / 4096.0;
        assert!((mean - 128.0).abs() < 1.5, "grain does not brighten or darken: {mean}");
        assert!(a.data.as_chunks::<4>().0.iter().any(|p| p[0] != 128), "grain shows");
        assert!(a.data.as_chunks::<4>().0.iter().all(|p| p[0] == p[1] && p[1] == p[2]), "grain is grey, not coloured");
        let mut again = sized(64, 64, [128, 128, 128]);
        grain(&mut again, 0.5);
        assert_eq!(a.data, again.data, "the same frame gets the same grain (preview = export)");
        let mut later = sized(64, 64, [128, 128, 128]);
        later.time = Time::from_seconds(1.0 / 30.0);
        grain(&mut later, 0.5);
        assert_ne!(a.data, later.data, "the next frame's grain differs");
        for i in 0..1000 {
            let g = grain_at(7, i);
            assert!((-1.0..=1.0).contains(&g));
        }
    }

    #[test]
    fn a_vignette_darkens_the_corners_not_the_middle() {
        assert_eq!(vignette_gain(0.0, 1.0), 1.0);
        assert_eq!(vignette_gain(0.3, 1.0), 1.0);
        assert!((vignette_gain(1.0, 1.0) - (1.0 - VIGNETTE)).abs() < 1e-6);
        assert!(vignette_gain(0.8, 0.5) > vignette_gain(0.8, 1.0));
        assert_eq!(vignette_gain(1.0, 0.0), 1.0);
        let mut f = sized(80, 40, [200, 200, 200]);
        vignette(&mut f, 1.0);
        let at = |x: usize, y: usize| f.data[(y * 80 + x) * 4];
        assert_eq!(at(40, 20), 200);
        assert!(at(0, 0) < 90, "corner {}", at(0, 0));
        assert_eq!(f.data[3], 255, "see-through stays as it was");
    }

    #[test]
    fn letterbox_bars_leave_a_cinema_band() {
        assert_eq!(Look::letterbox_bar(1920, 1080), 138);
        assert_eq!(Look::letterbox_bar(2390, 1000), 0, "already that wide");
        // Tall and square pictures get no bars: they would hide most of it.
        assert_eq!(Look::letterbox_bar(1080, 1920), 0);
        assert_eq!(Look::letterbox_bar(1080, 1080), 0);
        let mut tall = sized(90, 160, [90, 90, 90]);
        letterbox(&mut tall);
        assert!(tall.data.as_chunks::<4>().0.iter().all(|p| p[0] == 90), "nothing blacked out");
        let mut f = sized(239, 135, [90, 90, 90]);
        letterbox(&mut f);
        let bar = Look::letterbox_bar(239, 135) as usize;
        assert_eq!(bar, 17);
        let row = |y: usize| f.data[y * 239 * 4];
        assert_eq!((row(0), row(bar - 1), row(bar), row(134 - bar), row(135 - bar), row(134)), (0, 0, 90, 90, 0, 0));
    }

    #[test]
    fn finishing_touches_alone_leave_colours_and_count_as_a_look() {
        let only = Look { vignette: 0.4, ..Default::default() };
        assert!(!only.is_plain() && only.colour_is_plain() && only.has_finish());
        let mut f = sized(40, 40, [100, 150, 200]);
        apply(&mut f, &only);
        assert_eq!(&f.data[(20 * 40 + 20) * 4..][..3], &[100, 150, 200], "the middle is untouched");
        assert!(Look { grain: 1.5, ..Default::default() }.validate().is_err());
        assert!(Look { vignette: -0.1, ..Default::default() }.validate().is_err());
        assert!(Look { grain: 0.3, vignette: 0.4, letterbox: true, ..Default::default() }.validate().is_ok());
    }

    #[test]
    fn a_cube_file_has_33_points_a_side_red_fastest() {
        let warm = Look { warmth: 0.8, grain: 1.0, letterbox: true, ..Default::default() };
        let text = cube(&warm, "My \"warm\" look");
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("TITLE \"My warm look\""));
        assert!(text.contains("LUT_3D_SIZE 33\n"));
        let rows: Vec<[f32; 3]> = text
            .lines()
            .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))
            .map(|l| {
                let v: Vec<f32> = l.split(' ').map(|x| x.parse().unwrap()).collect();
                [v[0], v[1], v[2]]
            })
            .collect();
        assert_eq!(rows.len(), 33 * 33 * 33);
        // Black first, white last; the second row is a little red.
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
        assert!(near(rows[0], grade([0.0, 0.0, 0.0], &warm)));
        assert!(near(rows[1], grade([1.0 / 32.0, 0.0, 0.0], &warm)));
        assert!(rows[33 * 33 * 33 - 1].iter().all(|v| *v > 0.8));
        // Warm: middle grey comes out redder than blue.
        let mid = rows[16 + 16 * 33 + 16 * 33 * 33];
        assert!(mid[0] > mid[2] + 0.05, "{mid:?}");
        // No look: every point is itself.
        let plain = cube(&Look::default(), "x");
        let line = plain.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_digit())).nth(1).unwrap();
        assert_eq!(line, "0.031250 0.000000 0.000000");
    }

    #[test]
    fn shadows_and_highlights_touch_only_their_tones() {
        let up = Look { shadows: 1.0, ..Default::default() };
        let dark = grade([0.2, 0.2, 0.2], &up)[0];
        let bright = grade([0.9, 0.9, 0.9], &up)[0];
        assert!(dark > 0.25, "{dark}");
        assert!((bright - 0.9).abs() < 0.03, "{bright}");
        // Black and white stay where they are.
        assert!(grade([0.0; 3], &up)[0] < 0.01);
        assert!(grade([1.0; 3], &up)[0] > 0.99);
        let down = Look { highlights: -1.0, ..Default::default() };
        assert!(grade([0.8; 3], &down)[0] < 0.75);
        assert!((grade([0.1; 3], &down)[0] - 0.1).abs() < 0.02);
    }

    #[test]
    fn tint_moves_green_against_magenta() {
        let magenta = grade([0.5; 3], &Look { tint: 1.0, ..Default::default() });
        assert!(magenta[1] < magenta[0] && magenta[1] < magenta[2]);
        let green = grade([0.5; 3], &Look { tint: -1.0, ..Default::default() });
        assert!(green[1] > green[0]);
    }

    #[test]
    fn a_cube_grade_is_applied_and_mixed_by_strength() {
        // A table that makes everything its negative.
        let dir = std::env::temp_dir().join(format!("qassa-lut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("negative.cube");
        let mut s = "LUT_3D_SIZE 2\n".to_string();
        for b in 0..2 {
            for g in 0..2 {
                for r in 0..2 {
                    s.push_str(&format!("{} {} {}\n", 1 - r, 1 - g, 1 - b));
                }
            }
        }
        std::fs::write(&path, s).unwrap();
        let p = path.to_string_lossy().to_string();
        let full = Look { lut: Some(p.clone()), ..Default::default() };
        let out = grade([0.2, 0.4, 0.6], &full);
        assert!((out[0] - 0.8).abs() < 1e-4 && (out[2] - 0.4).abs() < 1e-4);
        let half = Look { lut: Some(p.clone()), lut_mix: Some(0.5), ..Default::default() };
        assert!((grade([0.2, 0.4, 0.6], &half)[0] - 0.5).abs() < 1e-4);
        let mut frame = flat([51, 102, 153]);
        apply_colour(&mut frame, &full);
        assert_eq!(&frame.data[..3], &[204, 153, 102]);
        // A missing file leaves the picture alone.
        let gone = Look { lut: Some(dir.join("gone.cube").to_string_lossy().to_string()), ..Default::default() };
        let same = grade([0.2, 0.4, 0.6], &gone);
        assert!(same.iter().zip([0.2, 0.4, 0.6]).all(|(a, b)| (a - b).abs() < 1e-5), "{same:?}");
    }
}
