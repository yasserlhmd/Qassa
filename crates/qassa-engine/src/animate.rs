//! Loops a sticker or a small library item keeps doing while it shows:
//! bounce, pulse, wiggle, spin and float.

use qassa_timeline::Animate;
use std::f32::consts::TAU;

/// Where the item is drawn at a moment of its loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Moved sideways and down, as fractions of the item's size.
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
    /// Turned clockwise, in degrees.
    pub angle: f32,
}

pub const STILL: Motion = Motion { dx: 0.0, dy: 0.0, scale: 1.0, angle: 0.0 };

/// The loop `kind` at `secs` seconds after the item's start. Every loop
/// starts still, so the item sits where it was placed on its first frame.
pub fn motion(kind: Option<Animate>, secs: f32) -> Motion {
    let m = loop_at(kind, secs.max(0.0));
    // Sizes in 2% steps, so a pulsing item reuses its pictures.
    Motion { scale: (m.scale * 50.0).round() / 50.0, ..m }
}

fn loop_at(kind: Option<Animate>, t: f32) -> Motion {
    match kind {
        None => STILL,
        // Hops up and lands, once every 0.6 s.
        Some(Animate::Bounce) => {
            let p = (t / 0.6).fract();
            let up = (p * std::f32::consts::PI).sin();
            // A little squash on landing.
            let squash = if (0.12..=0.88).contains(&p) { 1.0 } else { 0.96 };
            Motion { dy: -0.18 * up, scale: squash, ..STILL }
        }
        Some(Animate::Pulse) => Motion { scale: 1.0 + 0.08 * (1.0 - (t * TAU / 0.9).cos()), ..STILL },
        Some(Animate::Wiggle) => Motion { angle: 10.0 * (t * TAU / 0.5).sin(), ..STILL },
        Some(Animate::Spin) => Motion { angle: (t / 2.0).fract() * 360.0, ..STILL },
        Some(Animate::Float) => Motion { dx: 0.03 * (t * TAU / 4.0).sin(), dy: -0.06 * (t * TAU / 2.6).sin(), ..STILL },
        // Drawing on is not a move: the item stays where it is (see `draw_part`).
        Some(Animate::Draw) => STILL,
    }
}

/// How long a line icon takes to draw itself on.
pub const DRAW_SECONDS: f32 = 0.9;

/// How much of a drawing-on item is drawn `secs` after its start (0 to 1),
/// in 24 steps so the pictures can be reused; 1 for every other loop.
pub fn draw_part(kind: Option<Animate>, secs: f32) -> f32 {
    if kind != Some(Animate::Draw) {
        return 1.0;
    }
    let p = (secs / DRAW_SECONDS).clamp(0.0, 1.0);
    // Ease out: quick at first, slowing into the last line.
    let eased = 1.0 - (1.0 - p).powi(2);
    (eased * 24.0).round() / 24.0
}

/// `angle` rounded to whole steps, so turning pictures can be reused.
pub fn step(angle: f32) -> i32 {
    ((angle / 3.0).round() as i32 * 3).rem_euclid(360)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_loop_starts_still_and_then_moves() {
        for kind in [Animate::Bounce, Animate::Pulse, Animate::Wiggle, Animate::Spin, Animate::Float] {
            let m = motion(Some(kind), 0.0);
            assert!(m.dx.abs() < 1e-4 && m.dy.abs() < 1e-4 && (m.angle).abs() < 1e-4, "{kind:?} at the start: {m:?}");
            let moved = (1..20).map(|i| motion(Some(kind), i as f32 * 0.07)).any(|m| m != STILL);
            assert!(moved, "{kind:?} never moves");
        }
        assert_eq!(motion(None, 1.3), STILL);
        assert_eq!(motion(Some(Animate::Draw), 0.4), STILL, "drawing on does not move");
    }

    #[test]
    fn drawing_on_grows_then_stays_whole() {
        assert_eq!(draw_part(Some(Animate::Draw), 0.0), 0.0);
        let parts: Vec<f32> = (0..12).map(|i| draw_part(Some(Animate::Draw), i as f32 * 0.1)).collect();
        assert!(parts.windows(2).all(|w| w[1] >= w[0]), "{parts:?}");
        assert_eq!(draw_part(Some(Animate::Draw), DRAW_SECONDS), 1.0);
        assert_eq!(draw_part(Some(Animate::Draw), 5.0), 1.0);
        assert_eq!(draw_part(Some(Animate::Bounce), 0.1), 1.0);
        assert_eq!(draw_part(None, 0.0), 1.0);
    }

    #[test]
    fn loops_repeat_and_stay_small() {
        assert!((motion(Some(Animate::Spin), 1.0).angle - 180.0).abs() < 0.01);
        assert_eq!(motion(Some(Animate::Bounce), 0.3), motion(Some(Animate::Bounce), 0.9));
        for i in 0..200 {
            let t = i as f32 * 0.037;
            for kind in [Animate::Bounce, Animate::Pulse, Animate::Wiggle, Animate::Float] {
                let m = motion(Some(kind), t);
                assert!(m.dx.abs() <= 0.2 && m.dy.abs() <= 0.2 && (0.9..=1.2).contains(&m.scale) && m.angle.abs() <= 10.0, "{kind:?} {m:?}");
            }
        }
        assert_eq!(step(359.0), 0);
        assert_eq!(step(-10.0), 351);
    }
}
