//! Pinning: a title or sticker that follows something moving in the video
//! (a cup handed across the table, a car, a face). The path is found by the
//! tracker once and kept as points in timeline time; between points the
//! words glide straight.
use crate::Time;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathKey {
    /// Timeline time.
    pub at: Time,
    /// Where the thing is, as fractions of the frame (0 to 1).
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    /// Sorted by time, at least one.
    pub keys: Vec<PathKey>,
    /// Where the words sit from the thing, as fractions of the frame
    /// (0, -0.08: a little above it).
    #[serde(default)]
    pub dx: f32,
    #[serde(default)]
    pub dy: f32,
}

impl Pin {
    pub fn validate(&self) -> Result<(), String> {
        if self.keys.is_empty() || self.keys.len() > 20_000 {
            return Err("a pin needs at least one point".into());
        }
        if self.keys.iter().any(|k| !(-0.5..=1.5).contains(&k.x) || !(-0.5..=1.5).contains(&k.y) || k.at.is_negative()) {
            return Err("a pin point is outside the frame".into());
        }
        if self.keys.windows(2).any(|w| w[1].at <= w[0].at) {
            return Err("pin points must be in time order".into());
        }
        if !(-1.0..=1.0).contains(&self.dx) || !(-1.0..=1.0).contains(&self.dy) {
            return Err("the pin's offset is too far".into());
        }
        Ok(())
    }

    /// Where the words go at timeline time `t` (centre, as fractions).
    pub fn at(&self, t: Time) -> (f32, f32) {
        let k = &self.keys;
        let (x, y) = if t <= k[0].at {
            (k[0].x, k[0].y)
        } else if let Some(w) = k.windows(2).find(|w| t < w[1].at) {
            let p = (t.0 - w[0].at.0) as f32 / (w[1].at.0 - w[0].at.0) as f32;
            (w[0].x + (w[1].x - w[0].x) * p, w[0].y + (w[1].y - w[0].y) * p)
        } else {
            (k[k.len() - 1].x, k[k.len() - 1].y)
        };
        (x + self.dx, y + self.dy)
    }

    /// The same path, `by` later (a title moved on the timeline keeps its pin on the picture only when the clip moves too).
    pub fn shifted(&self, by: Time) -> Pin {
        Pin { keys: self.keys.iter().map(|k| PathKey { at: Time((k.at + by).0.max(0)), ..*k }).collect(), ..self.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_points() {
        let s = Time::from_seconds;
        let pin = Pin { keys: vec![PathKey { at: s(0.0), x: 0.2, y: 0.5 }, PathKey { at: s(2.0), x: 0.8, y: 0.5 }], dx: 0.0, dy: -0.1 };
        pin.validate().unwrap();
        let (x, y) = pin.at(s(1.0));
        assert!((x - 0.5).abs() < 1e-4 && (y - 0.4).abs() < 1e-4);
        assert_eq!(pin.at(s(5.0)), (0.8, 0.4));
        assert!(Pin { keys: vec![], ..pin.clone() }.validate().is_err());
    }
}
