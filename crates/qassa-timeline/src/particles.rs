//! Particles: confetti, snow, sparkles and the like falling or floating over
//! the picture for a while. Each piece's path comes from a seed, so the same
//! project always draws the same pieces (preview = export).
use crate::{Id, Time};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParticleKind {
    Confetti,
    Snow,
    Sparkles,
    Bubbles,
    Rain,
    Hearts,
    Dust,
    Embers,
}

impl ParticleKind {
    pub const ALL: [ParticleKind; 8] = [
        ParticleKind::Confetti,
        ParticleKind::Snow,
        ParticleKind::Sparkles,
        ParticleKind::Bubbles,
        ParticleKind::Rain,
        ParticleKind::Hearts,
        ParticleKind::Dust,
        ParticleKind::Embers,
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Particles {
    pub id: Id,
    pub kind: ParticleKind,
    pub start: Time,
    pub duration: Time,
    /// How many pieces (0 to 1: a few to a storm).
    #[serde(default = "half")]
    pub amount: f32,
    /// How big each piece is (0.25 to 3; 1 is the kind's own size).
    #[serde(default = "one")]
    pub size: f32,
    /// One colour for every piece ("#ffcc00"); none uses the kind's colours
    /// (confetti takes the brand colour among its own).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// Sideways drift (-1 left to 1 right).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wind: f32,
    /// Only in this part of the frame (x, y, w, h as fractions); none: everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<[f32; 4]>,
    /// Which pieces: another seed throws them differently.
    #[serde(default)]
    pub seed: u32,
}

fn half() -> f32 {
    0.5
}

fn one() -> f32 {
    1.0
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl Particles {
    pub fn new(id: impl Into<Id>, kind: ParticleKind, start: Time, duration: Time) -> Particles {
        Particles { id: id.into(), kind, start, duration, amount: 0.5, size: 1.0, colour: None, wind: 0.0, area: None, seed: 0 }
    }

    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    pub fn shows_at(&self, t: Time) -> bool {
        self.start <= t && t < self.end()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.start.is_negative() || self.duration.0 <= 0 || self.duration > Time::from_seconds(600.0) {
            return Err("particles last between a moment and 10 minutes".into());
        }
        if !(0.0..=1.0).contains(&self.amount) || !(0.25..=3.0).contains(&self.size) || !(-1.0..=1.0).contains(&self.wind) {
            return Err("particle settings are out of range".into());
        }
        if let Some(c) = &self.colour {
            let hex = c.strip_prefix('#').unwrap_or(c);
            if hex.len() != 6 || u32::from_str_radix(hex, 16).is_err() {
                return Err("a particle colour is a #rrggbb colour".into());
            }
        }
        if let Some([x, y, w, h]) = self.area {
            if ![x, y, w, h].iter().all(|v| v.is_finite()) || x < 0.0 || y < 0.0 || w <= 0.01 || h <= 0.01 || x + w > 1.001 || y + h > 1.001 {
                return Err("the particles' area must be inside the frame".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_its_settings() {
        let p = Particles::new("p1", ParticleKind::Snow, Time::ZERO, Time::from_seconds(3.0));
        p.validate().unwrap();
        assert!(Particles { amount: 2.0, ..p.clone() }.validate().is_err());
        assert!(Particles { colour: Some("red".into()), ..p.clone() }.validate().is_err());
        assert!(Particles { colour: Some("#ff0000".into()), ..p.clone() }.validate().is_ok());
        assert!(Particles { area: Some([0.5, 0.5, 0.6, 0.2]), ..p.clone() }.validate().is_err());
        assert!(p.shows_at(Time::from_seconds(1.0)) && !p.shows_at(Time::from_seconds(3.0)));
    }
}
