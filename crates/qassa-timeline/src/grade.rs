//! Colour steps ("nodes"): after the main look, a chain of small grades,
//! each one on the whole picture, on one colour only (the skin, the sky,
//! the greens), on the dark or bright parts, or inside a shape. They run in
//! order, each one on what the step before made, like a colourist's nodes.
use crate::mix::Mask;
use serde::{Deserialize, Serialize};

/// The most steps a clip can have.
pub const MAX_NODES: usize = 12;

/// Which part of the picture a step changes, by its colour: a band of hues,
/// how colourful it must be, and how bright.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    /// Middle of the hue band in degrees (0 red, 120 green, 240 blue).
    pub hue: f32,
    /// How wide the band is in degrees (360: every hue).
    pub width: f32,
    /// How colourful a pixel must be (0 to 1; 0 lets greys in).
    pub sat_min: f32,
    /// Brightness band (0 to 1).
    pub luma_min: f32,
    pub luma_max: f32,
    /// How gently the edges of the pick fade (0 hard to 1 soft).
    pub soft: f32,
}

/// Ready-made picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PickPreset {
    Skin,
    Sky,
    Greens,
    Reds,
    Shadows,
    Highlights,
}

impl Pick {
    pub fn preset(p: PickPreset) -> Pick {
        let (hue, width, sat_min, luma_min, luma_max) = match p {
            PickPreset::Skin => (25.0, 40.0, 0.12, 0.15, 0.95),
            PickPreset::Sky => (210.0, 55.0, 0.12, 0.3, 1.0),
            PickPreset::Greens => (110.0, 70.0, 0.12, 0.05, 1.0),
            PickPreset::Reds => (0.0, 30.0, 0.3, 0.05, 1.0),
            PickPreset::Shadows => (0.0, 360.0, 0.0, 0.0, 0.3),
            PickPreset::Highlights => (0.0, 360.0, 0.0, 0.7, 1.0),
        };
        Pick { hue, width, sat_min, luma_min, luma_max, soft: 0.5 }
    }

    pub fn validate(&self) -> Result<(), String> {
        let ok = self.hue.is_finite()
            && (0.0..=360.0).contains(&self.hue)
            && (1.0..=360.0).contains(&self.width)
            && (0.0..=1.0).contains(&self.sat_min)
            && (0.0..=1.0).contains(&self.luma_min)
            && (0.0..=1.0).contains(&self.luma_max)
            && self.luma_min < self.luma_max
            && (0.0..=1.0).contains(&self.soft);
        if ok {
            Ok(())
        } else {
            Err("the colour pick is out of range".into())
        }
    }

    /// How much (0 to 1) a colour (0 to 1 each) belongs to the pick.
    pub fn weight(&self, rgb: [f32; 3]) -> f32 {
        let (h, s, l) = hsl(rgb);
        let soft = self.soft.max(0.02);
        // Hue: full inside the band, fading over `soft` of its half-width outside.
        let hue_w = if self.width >= 359.0 {
            1.0
        } else {
            let d = (h - self.hue).rem_euclid(360.0);
            let d = d.min(360.0 - d);
            let half = self.width / 2.0;
            let edge = (half * soft).max(2.0);
            1.0 - smooth((d - half) / edge)
        };
        let sat_edge = (0.15 * soft).max(0.01);
        let sat_w = if self.sat_min <= 0.0 { 1.0 } else { smooth((s - self.sat_min) / sat_edge + 1.0) };
        let l_edge = (0.15 * soft).max(0.01);
        let lo = if self.luma_min <= 0.0 { 1.0 } else { smooth((l - self.luma_min) / l_edge + 1.0) };
        let hi = if self.luma_max >= 1.0 { 1.0 } else { 1.0 - smooth((l - self.luma_max) / l_edge) };
        (hue_w * sat_w * lo * hi).clamp(0.0, 1.0)
    }
}

/// 0 below 0, 1 above 1, an S between.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Hue in degrees, saturation and lightness (0 to 1).
pub fn hsl(rgb: [f32; 3]) -> (f32, f32, f32) {
    let [r, g, b] = rgb.map(|v| v.clamp(0.0, 1.0));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6);
    let h = if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, s.min(1.0), l)
}

/// One colour step.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradeNode {
    /// Switched off steps are kept but change nothing (to compare).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// Only this colour (none: every colour).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<Pick>,
    /// Only inside this shape (none: the whole frame).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<Mask>,
    /// Brighter or darker, in stops (-2 to 2).
    #[serde(default)]
    pub exposure: f32,
    /// -1 to 1.
    #[serde(default)]
    pub contrast: f32,
    /// -1 (grey) to 1 (twice as colourful).
    #[serde(default)]
    pub saturation: f32,
    /// Cooler (-1) or warmer (1).
    #[serde(default)]
    pub warmth: f32,
    /// Greener (-1) or more magenta (1).
    #[serde(default)]
    pub tint: f32,
    /// Turns the hue round by degrees (-180 to 180): the sky to teal, a shirt to red.
    #[serde(default)]
    pub hue: f32,
}

impl GradeNode {
    pub fn validate(&self) -> Result<(), String> {
        let unit = [self.contrast, self.saturation, self.warmth, self.tint];
        if unit.iter().any(|v| !v.is_finite() || !(-1.0..=1.0).contains(v)) || !(-2.0..=2.0).contains(&self.exposure) || !(-180.0..=180.0).contains(&self.hue) {
            return Err("a colour step's amounts are out of range".into());
        }
        if let Some(p) = &self.pick {
            p.validate()?;
        }
        if let Some(m) = &self.mask {
            m.validate()?;
        }
        Ok(())
    }

    /// True when it changes nothing.
    pub fn is_plain(&self) -> bool {
        self.off || [self.exposure, self.contrast, self.saturation, self.warmth, self.tint, self.hue / 180.0].iter().all(|v| v.abs() < 1e-4)
    }

    /// A colour (0 to 1 each) through this step, where `inside` (0 to 1) is
    /// how far the pixel is inside the step's shape.
    pub fn apply(&self, rgb: [f32; 3], inside: f32) -> [f32; 3] {
        if self.is_plain() || inside <= 0.0 {
            return rgb;
        }
        let w = inside * self.pick.as_ref().map_or(1.0, |p| p.weight(rgb));
        if w <= 1e-4 {
            return rgb;
        }
        let mut c = rgb;
        if self.hue.abs() > 1e-3 {
            c = turn_hue(c, self.hue);
        }
        let gain = 2f32.powf(self.exposure);
        let (warm, tint) = (self.warmth * 0.12, self.tint * 0.08);
        let mul = [gain * (1.0 + warm), gain * (1.0 - tint), gain * (1.0 - warm)];
        for i in 0..3 {
            c[i] *= mul[i];
            c[i] = 0.5 + (c[i] - 0.5) * (1.0 + self.contrast);
        }
        let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        for v in c.iter_mut() {
            *v = (y + (*v - y) * (1.0 + self.saturation)).clamp(0.0, 1.0);
        }
        [0, 1, 2].map(|i| rgb[i] + (c[i] - rgb[i]) * w)
    }
}

/// Turns a colour's hue round by `deg`, keeping its brightness (a rotation
/// about the grey axis).
fn turn_hue(c: [f32; 3], deg: f32) -> [f32; 3] {
    let (s, k) = deg.to_radians().sin_cos();
    let third = (1.0 - k) / 3.0;
    let r3 = (1.0f32 / 3.0).sqrt() * s;
    let m = [[k + third, third - r3, third + r3], [third + r3, k + third, third - r3], [third - r3, third + r3, k + third]];
    [0, 1, 2].map(|i| (m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2]).clamp(0.0, 1.0))
}

/// Runs a colour through every step in order (`inside` gives each step's
/// shape coverage for this pixel).
pub fn run_nodes(nodes: &[GradeNode], mut rgb: [f32; 3], inside: impl Fn(&GradeNode) -> f32) -> [f32; 3] {
    for n in nodes {
        rgb = n.apply(rgb, inside(n));
    }
    rgb
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKY: [f32; 3] = [0.45, 0.65, 0.9];
    const GRASS: [f32; 3] = [0.25, 0.6, 0.2];
    const SKIN: [f32; 3] = [0.85, 0.62, 0.5];

    #[test]
    fn picks_find_their_colour_and_leave_others() {
        let sky = Pick::preset(PickPreset::Sky);
        assert!(sky.weight(SKY) > 0.9);
        assert!(sky.weight(GRASS) < 0.05);
        assert!(sky.weight(SKIN) < 0.05);
        let skin = Pick::preset(PickPreset::Skin);
        assert!(skin.weight(SKIN) > 0.9);
        assert!(skin.weight(SKY) < 0.05);
        let greens = Pick::preset(PickPreset::Greens);
        assert!(greens.weight(GRASS) > 0.9);
        let dark = Pick::preset(PickPreset::Shadows);
        assert!(dark.weight([0.1, 0.1, 0.12]) > 0.9 && dark.weight([0.8, 0.8, 0.8]) < 0.05);
    }

    #[test]
    fn a_sky_step_changes_the_sky_only() {
        let n = GradeNode { pick: Some(Pick::preset(PickPreset::Sky)), saturation: 0.6, hue: -15.0, ..Default::default() };
        n.validate().unwrap();
        let sky = n.apply(SKY, 1.0);
        assert!(sky != SKY);
        assert_eq!(n.apply(GRASS, 1.0), GRASS);
        assert_eq!(n.apply(SKIN, 1.0), SKIN);
        // Outside its shape, nothing.
        assert_eq!(n.apply(SKY, 0.0), SKY);
    }

    #[test]
    fn steps_run_in_order_and_off_steps_do_nothing() {
        let a = GradeNode { exposure: 1.0, ..Default::default() };
        let b = GradeNode { saturation: -1.0, ..Default::default() };
        let out = run_nodes(&[a.clone(), b.clone()], SKIN, |_| 1.0);
        assert!((out[0] - out[1]).abs() < 1e-4, "grey after the second step");
        let off = GradeNode { off: true, ..a };
        assert_eq!(run_nodes(&[off], SKIN, |_| 1.0), SKIN);
    }

    #[test]
    fn hue_turns_keep_grey_grey() {
        let g = turn_hue([0.5, 0.5, 0.5], 90.0);
        assert!(g.iter().all(|v| (v - 0.5).abs() < 1e-4));
        let red = turn_hue([1.0, 0.0, 0.0], 120.0);
        assert!(red[1] > red[0] && red[1] > red[2], "red turns towards green");
    }

    #[test]
    fn out_of_range_steps_are_refused() {
        assert!(GradeNode { exposure: 3.0, ..Default::default() }.validate().is_err());
        let bad = Pick { luma_min: 0.8, luma_max: 0.2, ..Pick::preset(PickPreset::Sky) };
        assert!(GradeNode { pick: Some(bad), ..Default::default() }.validate().is_err());
    }
}
