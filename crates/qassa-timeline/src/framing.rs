//! Framing: which part of a clip's picture to show when it fills a frame of
//! another shape (a wide video made vertical). Focus points are in source
//! time, so cuts and splits keep them in place.

use crate::time::Time;
use serde::{Deserialize, Serialize};

/// The centre of interest at a moment of the source, as fractions of the
/// picture's width and height (0.5, 0.5 is the middle).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusKey {
    pub at: Time,
    pub x: f32,
    pub y: f32,
}

/// A clip with framing fills the whole frame (cropping what doesn't fit)
/// and follows its focus points; without, it is shown whole.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Framing {
    /// Sorted by time. Empty means the middle.
    #[serde(default)]
    pub keys: Vec<FocusKey>,
}

impl Framing {
    /// Fill the frame, looking at the middle.
    pub fn centre() -> Framing {
        Framing::default()
    }

    pub fn is_valid(&self) -> bool {
        let in_range = |v: f32| (0.0..=1.0).contains(&v);
        self.keys.iter().all(|k| in_range(k.x) && in_range(k.y))
            && self.keys.windows(2).all(|w| w[0].at <= w[1].at)
    }

    /// Where to look at source time `t`, moving in straight lines between keys.
    pub fn focus_at(&self, t: Time) -> (f32, f32) {
        let k = &self.keys;
        match k.iter().position(|key| key.at > t) {
            None => k.last().map_or((0.5, 0.5), |l| (l.x, l.y)),
            Some(0) => (k[0].x, k[0].y),
            Some(i) => {
                let (a, b) = (k[i - 1], k[i]);
                let span = (b.at - a.at).0 as f64;
                let f = if span <= 0.0 { 1.0 } else { ((t - a.at).0 as f64 / span) as f32 };
                (a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f)
            }
        }
    }
}

/// How far the subject may drift from where the frame looks before the
/// frame follows. Keeps the picture calm instead of chasing every nod.
pub const DEAD_ZONE: f32 = 0.08;

/// Turns face positions sampled over time (None where no face was seen)
/// into calm framing: it holds still while the face stays near the centre of
/// view and pans to it, between two samples, when it moves away.
pub fn steady_framing(samples: &[(Time, Option<(f32, f32)>)]) -> Framing {
    let Some(first) = samples.iter().find_map(|(_, p)| *p) else { return Framing::centre() };
    let mut keys = Vec::new();
    let mut look = first;
    let mut prev_t: Option<Time> = None;
    for &(t, seen) in samples {
        if keys.is_empty() {
            keys.push(FocusKey { at: t, x: look.0, y: look.1 });
        }
        if let Some((x, y)) = seen {
            if (x - look.0).abs() > DEAD_ZONE || (y - look.1).abs() > DEAD_ZONE {
                // Hold the old view until the previous sample, then pan.
                if let Some(p) = prev_t {
                    if keys.last().map(|k| k.at) != Some(p) {
                        keys.push(FocusKey { at: p, x: look.0, y: look.1 });
                    }
                }
                look = (x, y);
                keys.push(FocusKey { at: t, x, y });
            }
        }
        prev_t = Some(t);
    }
    Framing { keys }
}

/// The part of a `src_w` x `src_h` picture, scaled to cover `dst_w` x
/// `dst_h`, that is shown: scaled size and the crop's top-left corner.
pub fn cover_crop(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32, focus: (f32, f32)) -> (u32, u32, u32, u32) {
    if src_w == 0 || src_h == 0 {
        return (dst_w, dst_h, 0, 0);
    }
    let scale = (dst_w as f64 / src_w as f64).max(dst_h as f64 / src_h as f64);
    let sw = ((src_w as f64 * scale).ceil() as u32).max(dst_w);
    let sh = ((src_h as f64 * scale).ceil() as u32).max(dst_h);
    let place = |size: u32, view: u32, f: f32| -> u32 {
        let centre = f as f64 * size as f64;
        (centre - view as f64 / 2.0).clamp(0.0, (size - view) as f64).round() as u32
    };
    (sw, sh, place(sw, dst_w, focus.0), place(sh, dst_h, focus.1))
}
