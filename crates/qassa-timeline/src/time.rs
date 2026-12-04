//! Time on the timeline.
//!
//! All positions and durations are integer [`Time`] values counted in *flicks*:
//! 705,600,000 per second. Every common frame rate (23.976 needs the 1001
//! factor, handled by [`Rational`]) and audio sample rate divides a second
//! into a whole number of flicks, so frame and sample boundaries never drift
//! the way floating-point seconds do.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Add, Sub};

/// Flicks per second.
pub const TICKS_PER_SECOND: i64 = 705_600_000;

/// A point or a duration on the timeline, in flicks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Time(pub i64);

impl Time {
    pub const ZERO: Time = Time(0);

    pub fn from_seconds(seconds: f64) -> Time {
        Time((seconds * TICKS_PER_SECOND as f64).round() as i64)
    }

    pub fn from_millis(ms: i64) -> Time {
        Time(ms * (TICKS_PER_SECOND / 1000))
    }

    pub fn as_seconds(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND as f64
    }

    /// Duration of one frame at `fps`.
    pub fn frame(fps: Rational) -> Time {
        Time(TICKS_PER_SECOND * fps.den / fps.num)
    }

    /// The frame index this time falls in at `fps` (floor).
    pub fn to_frame(self, fps: Rational) -> i64 {
        (self.0 as i128 * fps.num as i128 / (TICKS_PER_SECOND as i128 * fps.den as i128)) as i64
    }

    /// The start time of frame `index` at `fps`.
    pub fn from_frame(index: i64, fps: Rational) -> Time {
        Time((index as i128 * TICKS_PER_SECOND as i128 * fps.den as i128 / fps.num as i128) as i64)
    }

    pub fn is_negative(self) -> bool {
        self.0 < 0
    }
}

impl Add for Time {
    type Output = Time;
    fn add(self, rhs: Time) -> Time {
        Time(self.0 + rhs.0)
    }
}

impl Sub for Time {
    type Output = Time;
    fn sub(self, rhs: Time) -> Time {
        Time(self.0 - rhs.0)
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.3}s", self.as_seconds())
    }
}

/// A rational number, used for frame rates (e.g. 30000/1001).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rational {
    pub num: i64,
    pub den: i64,
}

impl Rational {
    pub const fn new(num: i64, den: i64) -> Rational {
        Rational { num, den }
    }

    pub fn as_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_rates_divide_a_second_exactly() {
        for fps in [24, 25, 30, 48, 50, 60, 90, 100, 120] {
            assert_eq!(TICKS_PER_SECOND % fps, 0, "{fps} fps");
        }
        for rate in [8_000, 16_000, 22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 192_000] {
            assert_eq!(TICKS_PER_SECOND % rate, 0, "{rate} Hz");
        }
    }

    #[test]
    fn frame_round_trip_ntsc() {
        let fps = Rational::new(30000, 1001);
        for i in [0, 1, 29, 30, 1799, 1800, 107_892] {
            assert_eq!(Time::from_frame(i, fps).to_frame(fps), i);
        }
    }
}
