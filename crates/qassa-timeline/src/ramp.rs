//! Speed ramps: a clip's speed changing as it plays (fast, then slow motion
//! on the moment that matters, then fast again). Keys sit at times in the
//! source file, like motion keys, so they stay on the same picture when the
//! clip is trimmed or split; between keys the speed changes evenly.
use crate::Time;
use serde::{Deserialize, Serialize};

/// Slowest and fastest a ramp can go.
pub const MIN_RAMP: f64 = 0.1;
pub const MAX_RAMP: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedKey {
    /// Source time.
    pub at: Time,
    /// 1 = normal, 0.25 = slow motion, 4 = fast.
    pub speed: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ramp {
    /// Sorted by time, at least two.
    pub keys: Vec<SpeedKey>,
}

/// Ready-made ramps, laid over the part of the file the clip shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RampPreset {
    /// Normal, slow motion in the middle, normal again.
    SlowMiddle,
    /// Fast, then slow motion at the end (a landing).
    SlowEnd,
    /// Slow, then speeding up (a launch).
    SpeedUp,
    /// Fast, slow on the middle, fast: the music-video "bullet".
    Bullet,
}

impl Ramp {
    pub fn validate(&self) -> Result<(), String> {
        if self.keys.len() < 2 || self.keys.len() > 64 {
            return Err("a speed curve needs between 2 and 64 points".into());
        }
        if self.keys.iter().any(|k| !k.speed.is_finite() || !(MIN_RAMP..=MAX_RAMP).contains(&k.speed) || k.at.is_negative()) {
            return Err(format!("a speed curve goes from {MIN_RAMP} to {MAX_RAMP} times"));
        }
        if self.keys.windows(2).any(|w| w[1].at <= w[0].at) {
            return Err("speed curve points must be in time order, one per moment".into());
        }
        Ok(())
    }

    /// A ready-made ramp over source times `a` to `b`.
    pub fn preset(p: RampPreset, a: Time, b: Time) -> Ramp {
        let at = |f: f64| Time(a.0 + ((b.0 - a.0) as f64 * f).round() as i64);
        let pts: &[(f64, f64)] = match p {
            RampPreset::SlowMiddle => &[(0.0, 1.0), (0.35, 1.0), (0.45, 0.3), (0.6, 0.3), (0.7, 1.0), (1.0, 1.0)],
            RampPreset::SlowEnd => &[(0.0, 2.0), (0.6, 2.0), (0.8, 0.35), (1.0, 0.35)],
            RampPreset::SpeedUp => &[(0.0, 0.5), (0.4, 0.5), (0.7, 3.0), (1.0, 3.0)],
            RampPreset::Bullet => &[(0.0, 3.0), (0.35, 3.0), (0.45, 0.2), (0.55, 0.2), (0.65, 3.0), (1.0, 3.0)],
        };
        Ramp { keys: pts.iter().map(|&(f, speed)| SpeedKey { at: at(f), speed }).collect() }
    }

    /// The speed at source time `s`: held before the first and after the last key.
    pub fn speed_at(&self, s: Time) -> f64 {
        let k = &self.keys;
        if s <= k[0].at {
            return k[0].speed;
        }
        for w in k.windows(2) {
            if s < w[1].at {
                let p = (s.0 - w[0].at.0) as f64 / (w[1].at.0 - w[0].at.0) as f64;
                return w[0].speed + (w[1].speed - w[0].speed) * p;
            }
        }
        k[k.len() - 1].speed
    }

    /// How long source times `a` to `b` (a ≤ b) take to play, in timeline
    /// ticks: the sum of ds / speed, worked out exactly on each straight piece.
    pub fn play_length(&self, a: Time, b: Time) -> f64 {
        if b <= a {
            return 0.0;
        }
        let mut edges = vec![a.0];
        edges.extend(self.keys.iter().map(|k| k.at.0).filter(|&x| x > a.0 && x < b.0));
        edges.push(b.0);
        edges.windows(2).map(|w| piece(w[1] - w[0], self.speed_at(Time(w[0])), self.speed_at(Time(w[1])))).sum()
    }

    /// The source time reached `d` timeline ticks after source time `a`.
    pub fn source_after(&self, a: Time, d: f64) -> Time {
        if d <= 0.0 {
            return a;
        }
        let mut left = d;
        let mut at = a.0;
        let mut edges: Vec<i64> = self.keys.iter().map(|k| k.at.0).filter(|&x| x > a.0).collect();
        edges.push(i64::MAX);
        for e in edges {
            let v0 = self.speed_at(Time(at));
            if e == i64::MAX {
                return Time(at + (left * v0).round() as i64);
            }
            let v1 = self.speed_at(Time(e));
            let take = piece(e - at, v0, v1);
            if take >= left {
                // Inside this piece: speed v0 + g·x, time = ln(v(x)/v0)/g.
                let len = (e - at) as f64;
                let g = (v1 - v0) / len;
                let x = if g.abs() < 1e-12 { left * v0 } else { v0 * ((g * left).exp() - 1.0) / g };
                return Time(at + x.round().min(len) as i64);
            }
            left -= take;
            at = e;
        }
        Time(at)
    }

    /// The same curve with every key's time mirrored inside `a`..`b` (for a
    /// clip played backwards).
    pub fn mirrored(&self, a: Time, b: Time) -> Ramp {
        let mut keys: Vec<SpeedKey> = self.keys.iter().map(|k| SpeedKey { at: Time((a.0 + b.0 - k.at.0).max(0)), speed: k.speed }).collect();
        keys.reverse();
        keys.dedup_by_key(|k| k.at);
        Ramp { keys }
    }
}

/// Timeline length of `len` source ticks whose speed goes evenly from v0 to v1.
fn piece(len: i64, v0: f64, v1: f64) -> f64 {
    let len = len as f64;
    if (v1 - v0).abs() < 1e-9 {
        len / v0
    } else {
        len * (v1 / v0).ln() / (v1 - v0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: f64) -> Time {
        Time::from_seconds(x)
    }

    #[test]
    fn a_flat_ramp_is_plain_speed() {
        let r = Ramp { keys: vec![SpeedKey { at: s(0.0), speed: 2.0 }, SpeedKey { at: s(10.0), speed: 2.0 }] };
        assert!((r.play_length(s(0.0), s(10.0)) - s(5.0).0 as f64).abs() < 2.0);
        assert!((r.source_after(s(0.0), s(2.5).0 as f64).0 - s(5.0).0).abs() < 2);
    }

    #[test]
    fn slow_parts_take_longer_and_the_inverse_matches() {
        let r = Ramp::preset(RampPreset::SlowMiddle, s(0.0), s(10.0));
        r.validate().unwrap();
        let len = r.play_length(s(0.0), s(10.0));
        assert!(len > s(10.0).0 as f64 * 1.4, "slow motion makes it longer");
        for f in [0.1, 0.3, 0.5, 0.77, 0.99] {
            let d = len * f;
            let src = r.source_after(s(0.0), d);
            let back = r.play_length(s(0.0), src);
            assert!((back - d).abs() < 50.0, "{f}: {back} vs {d}");
        }
        assert!((r.speed_at(s(5.0)) - 0.3).abs() < 1e-9);
    }

    #[test]
    fn bad_ramps_are_refused() {
        assert!(Ramp { keys: vec![SpeedKey { at: s(0.0), speed: 1.0 }] }.validate().is_err());
        assert!(Ramp { keys: vec![SpeedKey { at: s(1.0), speed: 1.0 }, SpeedKey { at: s(0.5), speed: 1.0 }] }.validate().is_err());
        assert!(Ramp { keys: vec![SpeedKey { at: s(0.0), speed: 0.01 }, SpeedKey { at: s(1.0), speed: 1.0 }] }.validate().is_err());
    }

    #[test]
    fn mirroring_reverses_the_order() {
        let r = Ramp::preset(RampPreset::SpeedUp, s(0.0), s(10.0)).mirrored(s(0.0), s(10.0));
        r.validate().unwrap();
        assert!(r.speed_at(s(1.0)) > 2.0 && r.speed_at(s(9.0)) < 1.0);
    }
}
