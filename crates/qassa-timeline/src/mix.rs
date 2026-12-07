//! What pro editors give a clip beyond cutting: how its sound is mixed
//! (fades, left/right balance, bass and treble, volume that changes over
//! time) and how its picture is laid over what is below (blend modes and
//! shape masks).
use crate::{Time, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};

/// A clip's volume at one moment (source time, so it stays on the same
/// sound when the clip is trimmed, split or sped up).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GainKey {
    pub at: Time,
    /// Times the clip's volume: 1 = as set, 0 = silent, 2 = twice as loud.
    pub gain: f32,
}

/// Longest fade in or out offered.
pub const MAX_FADE: Time = Time(TICKS_PER_SECOND * 10);
/// Most bass or treble added or taken away, in decibels.
pub const MAX_EQ_DB: f32 = 12.0;

/// How a clip's sound is mixed. Every field at its default changes nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sound {
    /// Rises from silence over this long at the clip's start.
    pub fade_in: Time,
    /// Falls to silence over this long at the clip's end.
    pub fade_out: Time,
    /// Left (-1) to right (1); 0 is the middle.
    pub pan: f32,
    /// Low shelf near 150 Hz, in dB (-12 to 12).
    pub bass: f32,
    /// High shelf near 5 kHz, in dB (-12 to 12).
    pub treble: f32,
    /// Volume over time, sorted by time; between keys it changes in a
    /// straight line, before the first and after the last it holds.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<GainKey>,
}

impl Sound {
    pub fn validate(&self) -> Result<(), String> {
        if self.fade_in.is_negative() || self.fade_out.is_negative() || self.fade_in > MAX_FADE || self.fade_out > MAX_FADE {
            return Err("a fade lasts up to 10 seconds".into());
        }
        if !self.pan.is_finite() || !(-1.0..=1.0).contains(&self.pan) {
            return Err("left and right balance goes from -1 to 1".into());
        }
        for v in [self.bass, self.treble] {
            if !v.is_finite() || !(-MAX_EQ_DB..=MAX_EQ_DB).contains(&v) {
                return Err("bass and treble go from -12 to 12 dB".into());
            }
        }
        if self.keys.len() > 500 {
            return Err("too many volume moments".into());
        }
        if self.keys.iter().any(|k| k.at.is_negative() || !k.gain.is_finite() || !(0.0..=4.0).contains(&k.gain)) {
            return Err("a volume moment is out of range".into());
        }
        if self.keys.windows(2).any(|w| w[1].at <= w[0].at) {
            return Err("volume moments must be in time order, one per moment".into());
        }
        Ok(())
    }

    pub fn is_plain(&self) -> bool {
        self.fade_in.0 == 0
            && self.fade_out.0 == 0
            && self.pan.abs() < 1e-4
            && self.bass.abs() < 1e-3
            && self.treble.abs() < 1e-3
            // Keys stay even at full volume: the next one is measured from them.
            && self.keys.is_empty()
    }

    pub fn has_eq(&self) -> bool {
        self.bass.abs() >= 1e-3 || self.treble.abs() >= 1e-3
    }

    /// The volume keys' gain at source time `t`.
    pub fn key_gain(&self, t: Time) -> f32 {
        let Some(first) = self.keys.first() else { return 1.0 };
        if t <= first.at {
            return first.gain;
        }
        for w in self.keys.windows(2) {
            if t < w[1].at {
                let p = (t.0 - w[0].at.0) as f32 / (w[1].at.0 - w[0].at.0) as f32;
                return w[0].gain + (w[1].gain - w[0].gain) * p;
            }
        }
        self.keys.last().map_or(1.0, |k| k.gain)
    }

    /// The fades' gain at timeline time `t` for a clip from `start` to `end`.
    pub fn fade_gain(&self, t: Time, start: Time, end: Time) -> f32 {
        let mut g = 1.0;
        if self.fade_in.0 > 0 && t < start + self.fade_in {
            g *= ((t - start).0 as f32 / self.fade_in.0 as f32).clamp(0.0, 1.0);
        }
        if self.fade_out.0 > 0 && t > end - self.fade_out {
            g *= ((end - t).0 as f32 / self.fade_out.0 as f32).clamp(0.0, 1.0);
        }
        g
    }

    /// Left and right gains for the balance: the far side gets quieter, the
    /// near side stays as it is.
    pub fn pan_gains(&self) -> (f32, f32) {
        let p = self.pan.clamp(-1.0, 1.0);
        ((1.0 - p).min(1.0), (1.0 + p).min(1.0))
    }

    /// Sets the volume key at `k.at`, replacing one within `near` of it.
    pub fn with_key(&self, k: GainKey, near: Time) -> Sound {
        let mut keys: Vec<GainKey> = self.keys.iter().copied().filter(|o| (o.at - k.at).0.abs() > near.0).collect();
        keys.push(k);
        keys.sort_by_key(|o| o.at);
        Sound { keys, ..self.clone() }
    }
}

/// How a picture mixes with what is below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Blend {
    /// Covers what is below.
    #[default]
    Normal,
    /// Only darkens: white disappears (good for paper textures, ink).
    Multiply,
    /// Only lightens: black disappears (good for light leaks, flares, dust).
    Screen,
    /// Darks get darker and lights lighter: adds contrast and texture.
    Overlay,
    /// Adds the light of both: glows.
    Add,
    /// Keeps the darker of the two.
    Darken,
    /// Keeps the lighter of the two.
    Lighten,
    /// The difference between the two (for checking that two shots line up).
    Difference,
}

impl Blend {
    pub const ALL: [Blend; 8] = [Blend::Normal, Blend::Multiply, Blend::Screen, Blend::Overlay, Blend::Add, Blend::Darken, Blend::Lighten, Blend::Difference];

    /// One channel (0 to 1) of `top` blended over `below`.
    pub fn mix(self, below: f32, top: f32) -> f32 {
        let v = match self {
            Blend::Normal => top,
            Blend::Multiply => below * top,
            Blend::Screen => 1.0 - (1.0 - below) * (1.0 - top),
            Blend::Overlay => {
                if below < 0.5 {
                    2.0 * below * top
                } else {
                    1.0 - 2.0 * (1.0 - below) * (1.0 - top)
                }
            }
            Blend::Add => below + top,
            Blend::Darken => below.min(top),
            Blend::Lighten => below.max(top),
            Blend::Difference => (below - top).abs(),
        };
        v.clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MaskShape {
    #[default]
    Rectangle,
    Ellipse,
}

/// Shows only part of a clip's picture: inside a rectangle or an oval (or
/// everything outside it), with a soft edge. In parts of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mask {
    #[serde(default)]
    pub shape: MaskShape,
    /// Left and top edges, width and height.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// How soft the edge is, as a part of the shape's short side (0 to 0.5).
    #[serde(default)]
    pub feather: f32,
    /// Show what is outside the shape instead.
    #[serde(default)]
    pub invert: bool,
}

impl Mask {
    pub fn validate(&self) -> Result<(), String> {
        if ![self.x, self.y, self.w, self.h, self.feather].iter().all(|v| v.is_finite()) {
            return Err("the mask is not a number".into());
        }
        if !(0.02..=2.0).contains(&self.w) || !(0.02..=2.0).contains(&self.h) || !(-1.0..=2.0).contains(&self.x) || !(-1.0..=2.0).contains(&self.y) {
            return Err("the mask is too small, too big or too far out".into());
        }
        if !(0.0..=0.5).contains(&self.feather) {
            return Err("the soft edge goes from 0 to 0.5".into());
        }
        Ok(())
    }

    /// How much of the picture shows (0 to 1) at point (`u`, `v`) of a
    /// `w` x `h` frame, both in parts of the frame.
    pub fn coverage(&self, u: f32, v: f32, frame_w: f32, frame_h: f32) -> f32 {
        // Distance inside the shape's edge in pixels (negative outside).
        let (px, py) = (u * frame_w, v * frame_h);
        let (x0, y0, x1, y1) = (self.x * frame_w, self.y * frame_h, (self.x + self.w) * frame_w, (self.y + self.h) * frame_h);
        let short = (x1 - x0).abs().min((y1 - y0).abs()).max(1.0);
        let inside = match self.shape {
            MaskShape::Rectangle => (px - x0).min(x1 - px).min(py - y0).min(y1 - py),
            MaskShape::Ellipse => {
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let (rx, ry) = (((x1 - x0) / 2.0).max(0.5), ((y1 - y0) / 2.0).max(0.5));
                let (dx, dy) = ((px - cx) / rx, (py - cy) / ry);
                let r = (dx * dx + dy * dy).sqrt();
                // Roughly pixels from the edge, along the short radius.
                (1.0 - r) * rx.min(ry)
            }
        };
        let soft = self.feather * short;
        let c = if soft < 0.5 {
            if inside >= 0.0 {
                1.0
            } else {
                0.0
            }
        } else {
            (inside / soft + 0.5).clamp(0.0, 1.0)
        };
        if self.invert {
            1.0 - c
        } else {
            c
        }
    }
}

/// How a clip's picture sits over what is below it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Layer {
    pub blend: Blend,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<Mask>,
}

impl Layer {
    pub fn validate(&self) -> Result<(), String> {
        self.mask.as_ref().map_or(Ok(()), Mask::validate)
    }

    pub fn is_plain(&self) -> bool {
        self.blend == Blend::Normal && self.mask.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: f64) -> Time {
        Time::from_seconds(x)
    }

    #[test]
    fn fades_rise_and_fall_at_the_clip_edges() {
        let snd = Sound { fade_in: s(1.0), fade_out: s(2.0), ..Sound::default() };
        let (a, b) = (s(10.0), s(20.0));
        assert_eq!(snd.fade_gain(a, a, b), 0.0);
        assert!((snd.fade_gain(s(10.5), a, b) - 0.5).abs() < 1e-4);
        assert_eq!(snd.fade_gain(s(15.0), a, b), 1.0);
        assert!((snd.fade_gain(s(19.0), a, b) - 0.5).abs() < 1e-4);
        assert_eq!(snd.fade_gain(b, a, b), 0.0);
    }

    #[test]
    fn volume_keys_change_in_a_straight_line_and_hold_at_the_ends() {
        let snd = Sound::default().with_key(GainKey { at: s(1.0), gain: 1.0 }, s(0.01)).with_key(GainKey { at: s(3.0), gain: 0.0 }, s(0.01));
        assert_eq!(snd.key_gain(s(0.0)), 1.0);
        assert!((snd.key_gain(s(2.0)) - 0.5).abs() < 1e-4);
        assert_eq!(snd.key_gain(s(5.0)), 0.0);
        // Replacing a key near the same moment keeps one.
        let snd = snd.with_key(GainKey { at: s(3.005), gain: 0.25 }, s(0.01));
        assert_eq!(snd.keys.len(), 2);
        assert!(snd.validate().is_ok());
    }

    #[test]
    fn pan_quietens_only_the_far_side() {
        assert_eq!(Sound { pan: 0.0, ..Sound::default() }.pan_gains(), (1.0, 1.0));
        assert_eq!(Sound { pan: 1.0, ..Sound::default() }.pan_gains(), (0.0, 1.0));
        assert_eq!(Sound { pan: -0.5, ..Sound::default() }.pan_gains(), (1.0, 0.5));
    }

    #[test]
    fn sound_out_of_range_is_refused() {
        assert!(Sound { fade_in: s(11.0), ..Sound::default() }.validate().is_err());
        assert!(Sound { pan: 2.0, ..Sound::default() }.validate().is_err());
        assert!(Sound { bass: 20.0, ..Sound::default() }.validate().is_err());
        assert!(Sound::default().is_plain());
        assert!(!Sound { treble: 3.0, ..Sound::default() }.is_plain());
    }

    #[test]
    fn blend_modes_follow_the_usual_formulas() {
        assert_eq!(Blend::Multiply.mix(0.5, 1.0), 0.5);
        assert_eq!(Blend::Screen.mix(0.5, 0.0), 0.5);
        assert!((Blend::Screen.mix(0.5, 0.5) - 0.75).abs() < 1e-6);
        assert_eq!(Blend::Overlay.mix(0.25, 0.5), 0.25);
        assert_eq!(Blend::Add.mix(0.75, 0.5), 1.0);
        assert_eq!(Blend::Darken.mix(0.3, 0.6), 0.3);
        assert_eq!(Blend::Lighten.mix(0.3, 0.6), 0.6);
        assert!((Blend::Difference.mix(0.3, 0.6) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn a_mask_shows_inside_and_softens_its_edge() {
        let m = Mask { shape: MaskShape::Rectangle, x: 0.25, y: 0.25, w: 0.5, h: 0.5, feather: 0.0, invert: false };
        assert_eq!(m.coverage(0.5, 0.5, 100.0, 100.0), 1.0);
        assert_eq!(m.coverage(0.1, 0.5, 100.0, 100.0), 0.0);
        let inv = Mask { invert: true, ..m };
        assert_eq!(inv.coverage(0.1, 0.5, 100.0, 100.0), 1.0);
        let oval = Mask { shape: MaskShape::Ellipse, ..m };
        // The corner of the box is outside the oval.
        assert_eq!(oval.coverage(0.27, 0.27, 100.0, 100.0), 0.0);
        assert_eq!(oval.coverage(0.5, 0.5, 100.0, 100.0), 1.0);
        let soft = Mask { feather: 0.2, ..m };
        // Right on the edge: half shows.
        assert!((soft.coverage(0.25, 0.5, 100.0, 100.0) - 0.5).abs() < 0.05);
        assert!(m.validate().is_ok());
        assert!(Mask { w: 0.0, ..m }.validate().is_err());
    }
}
