//! Keyframes: a clip's picture moving over time (zoom, position, fade).
//! Keys are at times in the source file, like framing, so they stay on the
//! same picture when the clip is trimmed, split or sped up.
use crate::Time;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionKey {
    /// Source time.
    pub at: Time,
    /// 1 = as framed; 2 = twice as big.
    pub scale: f32,
    /// Where the middle of the picture moves to, as a part of the frame
    /// (0, 0 = centred; 0.5 = half a frame right or down).
    pub x: f32,
    pub y: f32,
    /// 1 = solid, 0 = gone.
    pub opacity: f32,
    /// Turned clockwise, in degrees (-360 to 360).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotate: f32,
    /// 3D: tipped back (positive) or forward, in degrees (-85 to 85).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tilt_x: f32,
    /// 3D: turned to the right (positive) or left, in degrees (-180 to 180).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tilt_y: f32,
    /// 3D: pushed away from the camera (1 = twice as far, -0.5 = closer).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub depth: f32,
    /// How the picture travels from this key to the next.
    #[serde(default, skip_serializing_if = "Ease::is_smooth")]
    pub ease: Ease,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// How the picture travels from one key to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ease {
    /// Starts and stops gently.
    #[default]
    Smooth,
    /// The same speed all the way (good for slow drifts and spins).
    Linear,
    /// Stays put, then jumps at the next key.
    Hold,
}

impl Ease {
    fn is_smooth(&self) -> bool {
        *self == Ease::Smooth
    }

    /// How far along (0 to 1) at part `p` (0 to 1) of the way.
    pub fn apply(self, p: f32) -> f32 {
        match self {
            Ease::Smooth => p * p * (3.0 - 2.0 * p),
            Ease::Linear => p,
            Ease::Hold => 0.0,
        }
    }
}

impl MotionKey {
    pub const REST: MotionKey =
        MotionKey { at: Time::ZERO, scale: 1.0, x: 0.0, y: 0.0, opacity: 1.0, rotate: 0.0, tilt_x: 0.0, tilt_y: 0.0, depth: 0.0, ease: Ease::Smooth };

    pub fn at(at: Time) -> MotionKey {
        MotionKey { at, ..MotionKey::REST }
    }

    /// True when the picture leaves the flat screen (tipped, turned or pushed away).
    pub fn is_3d(&self) -> bool {
        self.tilt_x.abs() >= 1e-3 || self.tilt_y.abs() >= 1e-3 || self.depth.abs() >= 1e-4
    }

    pub fn is_rest(&self) -> bool {
        (self.scale - 1.0).abs() < 1e-4
            && self.x.abs() < 1e-4
            && self.y.abs() < 1e-4
            && (self.opacity - 1.0).abs() < 1e-4
            && self.rotate.abs() < 1e-3
            && !self.is_3d()
    }
}

pub const MIN_SCALE: f32 = 0.25;
pub const MAX_SCALE: f32 = 4.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Motion {
    /// Sorted by time, at least one.
    pub keys: Vec<MotionKey>,
}

impl Motion {
    pub fn validate(&self) -> Result<(), String> {
        if self.keys.is_empty() || self.keys.len() > 200 {
            return Err("motion needs between 1 and 200 keyframes".into());
        }
        for k in &self.keys {
            if !(MIN_SCALE..=MAX_SCALE).contains(&k.scale)
                || !(-1.0..=1.0).contains(&k.x)
                || !(-1.0..=1.0).contains(&k.y)
                || !(0.0..=1.0).contains(&k.opacity)
                || !(-360.0..=360.0).contains(&k.rotate)
                || !(-85.0..=85.0).contains(&k.tilt_x)
                || !(-180.0..=180.0).contains(&k.tilt_y)
                || !(-0.5..=5.0).contains(&k.depth)
            {
                return Err("a keyframe is out of range".into());
            }
            if k.at.is_negative() {
                return Err("a keyframe is before the file starts".into());
            }
        }
        if self.keys.windows(2).any(|w| w[1].at <= w[0].at) {
            return Err("keyframes must be in time order, one per moment".into());
        }
        Ok(())
    }

    /// Motion that changes nothing.
    pub fn is_still(&self) -> bool {
        self.keys.iter().all(MotionKey::is_rest)
    }

    /// The picture's state at source time `t`, eased in and out between keys
    /// (smoothstep), held before the first and after the last.
    pub fn at(&self, t: Time) -> MotionKey {
        let Some(first) = self.keys.first() else { return MotionKey::at(t) };
        if t <= first.at {
            return MotionKey { at: t, ..*first };
        }
        for w in self.keys.windows(2) {
            let (a, b) = (w[0], w[1]);
            if t < b.at {
                let p = (t.0 - a.at.0) as f32 / (b.at.0 - a.at.0) as f32;
                let e = a.ease.apply(p);
                let mix = |u: f32, v: f32| u + (v - u) * e;
                // Zoom feels even when it changes by the same ratio per second.
                let scale = (a.scale.ln() + (b.scale.ln() - a.scale.ln()) * e).exp();
                return MotionKey {
                    at: t,
                    scale,
                    x: mix(a.x, b.x),
                    y: mix(a.y, b.y),
                    opacity: mix(a.opacity, b.opacity),
                    rotate: mix(a.rotate, b.rotate),
                    tilt_x: mix(a.tilt_x, b.tilt_x),
                    tilt_y: mix(a.tilt_y, b.tilt_y),
                    depth: mix(a.depth, b.depth),
                    ease: a.ease,
                };
            }
        }
        MotionKey { at: t, ..*self.keys.last().unwrap() }
    }

    /// Sets the key at `k.at`, replacing one within `near` of it.
    pub fn with_key(&self, k: MotionKey, near: Time) -> Motion {
        let mut keys: Vec<MotionKey> = self.keys.iter().copied().filter(|o| (o.at - k.at).0.abs() > near.0).collect();
        keys.push(k);
        keys.sort_by_key(|o| o.at);
        Motion { keys }
    }

    pub fn without_key(&self, at: Time, near: Time) -> Motion {
        Motion { keys: self.keys.iter().copied().filter(|o| (o.at - at).0.abs() > near.0).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: f64) -> Time {
        Time::from_seconds(x)
    }

    #[test]
    fn eases_between_keys_and_holds_outside() {
        let m = Motion { keys: vec![MotionKey::at(s(1.0)), MotionKey { scale: 2.0, x: 0.2, opacity: 0.5, ..MotionKey::at(s(3.0)) }] };
        m.validate().unwrap();
        assert_eq!(m.at(s(0.0)).scale, 1.0);
        assert_eq!(m.at(s(5.0)).scale, 2.0);
        let mid = m.at(s(2.0));
        assert!((mid.scale - 2f32.sqrt()).abs() < 1e-4, "even zoom: {}", mid.scale);
        assert!((mid.x - 0.1).abs() < 1e-5 && (mid.opacity - 0.75).abs() < 1e-5);
        let early = m.at(s(1.2));
        assert!(early.x < 0.02, "eases in: {}", early.x);
    }

    #[test]
    fn keys_are_set_and_taken_off_by_time() {
        let m = Motion { keys: vec![MotionKey::at(s(1.0))] };
        let m = m.with_key(MotionKey { scale: 1.5, ..MotionKey::at(s(1.02)) }, s(0.05));
        assert_eq!(m.keys.len(), 1);
        assert_eq!(m.keys[0].scale, 1.5);
        let m = m.with_key(MotionKey::at(s(0.5)), s(0.05));
        assert_eq!(m.keys[0].at, s(0.5));
        assert_eq!(m.without_key(s(0.51), s(0.05)).keys.len(), 1);
        assert!(Motion { keys: vec![MotionKey { scale: 9.0, ..MotionKey::REST }] }.validate().is_err());
        assert!(Motion { keys: vec![MotionKey::at(s(1.0)), MotionKey::at(s(1.0))] }.validate().is_err());
    }

    #[test]
    fn rotation_and_easing_follow_each_key() {
        let lin = MotionKey { ease: Ease::Linear, ..MotionKey::at(s(0.0)) };
        let m = Motion { keys: vec![lin, MotionKey { rotate: 90.0, ..MotionKey::at(s(2.0)) }] };
        assert!(m.validate().is_ok());
        assert!((m.at(s(0.5)).rotate - 22.5).abs() < 1e-3);
        let held = Motion { keys: vec![MotionKey { ease: Ease::Hold, ..MotionKey::at(s(0.0)) }, MotionKey { scale: 2.0, ..MotionKey::at(s(2.0)) }] };
        assert_eq!(held.at(s(1.9)).scale, 1.0);
        assert_eq!(held.at(s(2.0)).scale, 2.0);
        assert!(!MotionKey { rotate: 10.0, ..MotionKey::REST }.is_rest());
        assert!(Motion { keys: vec![MotionKey { rotate: 400.0, ..MotionKey::REST }] }.validate().is_err());
    }
}
