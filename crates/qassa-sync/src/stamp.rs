//! Hybrid logical clock stamps: wall-clock milliseconds, a counter for
//! changes made in the same millisecond (or after seeing a stamp from a
//! device whose clock runs ahead), and the device that made the change, so
//! two stamps are never equal unless they name the same change.

use serde::{Deserialize, Serialize};

/// When a change was made and by which device. Ordered by time, then
/// counter, then device, so every device sorts concurrent changes alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Stamp {
    pub ms: u64,
    pub n: u32,
    pub dev: u64,
}

impl Stamp {
    pub const ZERO: Stamp = Stamp { ms: 0, n: 0, dev: 0 };
}

/// Hands out stamps that always move forward, even when the wall clock
/// steps back or another device's clock is ahead of ours.
#[derive(Clone, Debug)]
pub struct Clock {
    dev: u64,
    last: Stamp,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Clock {
    pub fn new(dev: u64) -> Clock {
        Clock { dev, last: Stamp { ms: 0, n: 0, dev } }
    }

    /// A new stamp for a change made now.
    pub fn tick(&mut self) -> Stamp {
        self.tick_at(now_ms())
    }

    pub fn tick_at(&mut self, wall: u64) -> Stamp {
        let next = if wall > self.last.ms { Stamp { ms: wall, n: 0, dev: self.dev } } else { Stamp { ms: self.last.ms, n: self.last.n + 1, dev: self.dev } };
        self.last = next;
        next
    }

    /// Moves the clock past a stamp seen from another device, so our next
    /// change sorts after everything we have already seen.
    pub fn observe(&mut self, seen: Stamp) {
        if (seen.ms, seen.n) > (self.last.ms, self.last.n) {
            self.last = Stamp { ms: seen.ms, n: seen.n, dev: self.dev };
        }
    }
}

/// A short number for a device id, used to break ties between stamps.
pub fn device_tag(id: &str) -> u64 {
    let h = blake3::hash(id.as_bytes());
    u64::from_le_bytes(h.as_bytes()[..8].try_into().unwrap_or([0; 8]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_move_forward_even_when_the_clock_steps_back() {
        let mut c = Clock::new(7);
        let a = c.tick_at(1000);
        let b = c.tick_at(1000);
        let d = c.tick_at(500);
        assert!(a < b && b < d);
        assert_eq!(d.ms, 1000);
    }

    #[test]
    fn seeing_a_later_stamp_pushes_our_clock_past_it() {
        let mut c = Clock::new(1);
        c.observe(Stamp { ms: 9_000, n: 4, dev: 2 });
        let s = c.tick_at(10);
        assert!(s > Stamp { ms: 9_000, n: 4, dev: 2 });
    }

    #[test]
    fn same_time_changes_from_two_devices_still_order() {
        let a = Stamp { ms: 5, n: 0, dev: 1 };
        let b = Stamp { ms: 5, n: 0, dev: 2 };
        assert!(a < b);
        assert_ne!(device_tag("one"), device_tag("two"));
    }
}
