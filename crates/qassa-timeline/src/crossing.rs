//! Where transitions happen: a clip with a transition and the clip that
//! ends right where it starts, on the same track. The transition is centred
//! on the cut and never longer than either clip.

use crate::graphics::TransitionKind;
use crate::model::{Clip, Track};
use crate::time::{Time, TICKS_PER_SECOND};

/// Clips closer than this count as touching (a millisecond).
const TOUCH: i64 = TICKS_PER_SECOND / 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing<'a> {
    pub out: &'a Clip,
    pub into: &'a Clip,
    pub kind: TransitionKind,
    pub start: Time,
    pub duration: Time,
}

impl Crossing<'_> {
    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    /// 0 at the start of the transition, 1 at its end.
    pub fn progress(&self, t: Time) -> f32 {
        ((t - self.start).0 as f64 / self.duration.0.max(1) as f64).clamp(0.0, 1.0) as f32
    }

    /// How loud/visible the outgoing and incoming clips are at progress `p`.
    /// A fade crosses over with equal power; a dip goes through silence and black.
    pub fn weights(&self, p: f32) -> (f32, f32) {
        match self.kind {
            TransitionKind::Fade => ((p * std::f32::consts::FRAC_PI_2).cos(), (p * std::f32::consts::FRAC_PI_2).sin()),
            TransitionKind::Dip => ((1.0 - 2.0 * p).max(0.0), (2.0 * p - 1.0).max(0.0)),
            // Effects cut in the middle: the sound crosses over quickly there.
            _ => {
                let q = ((p - 0.4) / 0.2).clamp(0.0, 1.0);
                ((q * std::f32::consts::FRAC_PI_2).cos(), (q * std::f32::consts::FRAC_PI_2).sin())
            }
        }
    }
}

/// Every transition on the track, in time order.
pub fn crossings(track: &Track) -> Vec<Crossing<'_>> {
    let mut clips: Vec<&Clip> = track.clips.iter().collect();
    clips.sort_by_key(|c| c.start);
    clips
        .windows(2)
        .filter_map(|w| {
            let (out, into) = (w[0], w[1]);
            let x = into.transition.as_ref()?;
            if (out.end() - into.start).0.abs() > TOUCH {
                return None;
            }
            let d = Time(x.duration.0.min(out.duration.0).min(into.duration.0));
            (d.0 > 0).then(|| Crossing { out, into, kind: x.kind, start: into.start - Time(d.0 / 2), duration: d })
        })
        .collect()
}

/// The transition happening at `t` on the track, if any.
pub fn crossing_at(track: &Track, t: Time) -> Option<Crossing<'_>> {
    crossings(track).into_iter().find(|x| x.start <= t && t < x.end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::Transition;
    use crate::model::{Track, TrackKind};

    fn s(x: f64) -> Time {
        Time::from_seconds(x)
    }

    #[test]
    fn a_transition_is_centred_on_the_cut_and_fits_both_clips() {
        let a = Clip::new("a", "x", s(0.0), s(0.0), s(2.0));
        let mut b = Clip::new("b", "x", s(2.0), s(5.0), s(0.4));
        b.transition = Some(Transition { kind: TransitionKind::Fade, duration: s(1.0) });
        let mut c = Clip::new("c", "x", s(3.0), s(0.0), s(1.0));
        c.transition = Some(Transition { kind: TransitionKind::Dip, duration: s(0.5) });
        let track = Track { clips: vec![a, b, c], ..Track::new("v", TrackKind::Video) };
        let xs = crossings(&track);
        assert_eq!(xs.len(), 1, "c does not touch b");
        assert_eq!(xs[0].duration, s(0.4), "no longer than the short clip");
        assert_eq!(xs[0].start, s(1.8));
        assert!(crossing_at(&track, s(1.9)).is_some());
        assert!(crossing_at(&track, s(2.21)).is_none());
        let (o, i) = xs[0].weights(0.5);
        assert!((o * o + i * i - 1.0).abs() < 1e-5, "equal power");
        let dip = Crossing { kind: TransitionKind::Dip, ..xs[0] };
        assert_eq!(dip.weights(0.5), (0.0, 0.0));
        assert_eq!(dip.weights(0.0), (1.0, 0.0));
        assert_eq!(dip.weights(1.0), (0.0, 1.0));
    }
}
