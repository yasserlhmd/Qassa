//! Emoji stickers drawn on the picture. The pictures are Twemoji SVGs built
//! into the app, turned into pixels once per size.
use qassa_media::RgbaFrame;
use qassa_timeline::{Sticker, Time, TICKS_PER_SECOND};
use std::collections::HashMap;

#[path = "emoji_list.rs"]
mod emoji_list;

/// The code points of every built-in sticker, in file order.
pub fn names() -> impl Iterator<Item = &'static str> {
    emoji_list::EMOJI.iter().map(|(n, _)| *n)
}

fn svg(name: &str) -> Option<&'static str> {
    emoji_list::EMOJI.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

/// How long the pop-in takes. It ends at the sticker's start, so the sticker
/// is fully there on the frame it was placed on (the word it goes with).
pub const POP: f32 = 0.25;

/// Whether the sticker is on screen at `t`, counting its pop-in.
pub fn shows_at(s: &Sticker, t: Time) -> bool {
    s.shows_at(t) || (t < s.start && t >= s.start - Time::from_seconds(POP as f64))
}

/// Pops in (a quick overshoot) and fades out at the end.
pub fn scale_and_alpha(s: &Sticker, t: Time) -> (f32, f32) {
    let secs = |x: Time| x.0 as f32 / TICKS_PER_SECOND as f32;
    let pop = POP;
    let since = secs(t - s.start) + pop;
    let left = secs(s.end() - t);
    let scale = if since < pop {
        // Ease out with a small overshoot (back-out).
        let p = since / pop - 1.0;
        let c = 1.7f32;
        1.0 + (c + 1.0) * p * p * p + c * p * p
    } else {
        1.0
    };
    let alpha = (left / 0.18).clamp(0.0, 1.0) * (since / 0.06).clamp(0.0, 1.0);
    (scale.max(0.0), alpha)
}

#[derive(Default)]
pub(crate) struct StickerPainter {
    /// Premultiplied RGBA squares by (emoji, size in pixels, turn in degrees).
    cache: HashMap<(String, u32, i32), Option<(u32, Vec<u8>)>>,
}

impl StickerPainter {
    /// The emoji `px` pixels across, turned by `angle` degrees. A turned
    /// emoji sits in a bigger square so its corners fit.
    fn raster(&mut self, name: &str, px: u32, angle: i32) -> Option<&(u32, Vec<u8>)> {
        // Under about 128 MB of pictures.
        let bytes: usize = self.cache.values().flatten().map(|(_, px)| px.len()).sum();
        if self.cache.len() > 256 || bytes > 128 << 20 {
            self.cache.clear();
        }
        self.cache
            .entry((name.to_owned(), px, angle))
            .or_insert_with(|| {
                let tree = resvg::usvg::Tree::from_str(svg(name)?, &resvg::usvg::Options::default()).ok()?;
                let side = if angle == 0 { px } else { (px as f32 * std::f32::consts::SQRT_2).ceil() as u32 };
                let mut pixmap = resvg::tiny_skia::Pixmap::new(side, side)?;
                let size = tree.size();
                let k = px as f32 / size.width().max(size.height());
                let half = (side as f32 - px as f32) / 2.0;
                let at = side as f32 / 2.0;
                let turn = resvg::tiny_skia::Transform::from_scale(k, k).post_translate(half, half).post_rotate_at(angle as f32, at, at);
                resvg::render(&tree, turn, &mut pixmap.as_mut());
                Some((side, pixmap.take()))
            })
            .as_ref()
    }

    pub(crate) fn paint(&mut self, canvas: &mut RgbaFrame, s: &Sticker, t: Time) {
        let (scale, alpha) = scale_and_alpha(s, t);
        let m = crate::animate::motion(s.animate, (t - s.start).as_seconds() as f32);
        let short = canvas.width.min(canvas.height) as f32;
        let px = (s.size * short * scale * m.scale).round() as u32;
        if px < 2 || alpha <= 0.0 {
            return;
        }
        let item = s.size * short;
        let (cx, cy) = (s.x * canvas.width as f32 + m.dx * item, s.y * canvas.height as f32 + m.dy * item);
        let Some((side, data)) = self.raster(&s.emoji, px.min(2048), crate::animate::step(m.angle)) else { return };
        let side = *side as i64;
        let (x0, y0) = ((cx - side as f32 / 2.0).round() as i64, (cy - side as f32 / 2.0).round() as i64);
        let (w, h) = (canvas.width as i64, canvas.height as i64);
        for row in 0..side {
            let y = y0 + row;
            if y < 0 || y >= h {
                continue;
            }
            for col in 0..side {
                let x = x0 + col;
                if x < 0 || x >= w {
                    continue;
                }
                let p = &data[((row * side + col) * 4) as usize..][..4];
                if p[3] == 0 {
                    continue;
                }
                let a = p[3] as f32 / 255.0 * alpha;
                let o = &mut canvas.data[((y * w + x) * 4) as usize..][..3];
                // The raster is premultiplied: out = src * alpha + dst * (1 - a).
                for c in 0..3 {
                    o[c] = (p[c] as f32 * alpha + o[c] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_sticker_draws() {
        let mut p = StickerPainter::default();
        let names: Vec<_> = names().collect();
        assert!(names.len() >= 40);
        for n in names {
            let (_, data) = p.raster(n, 64, 0).unwrap_or_else(|| panic!("{n} does not draw"));
            assert!(data.as_chunks::<4>().0.iter().filter(|px| px[3] > 0).count() > 200, "{n} is empty");
        }
    }

    #[test]
    fn it_pops_in_and_fades_out() {
        let s = Sticker {
            id: qassa_timeline::Id("s".into()),
            emoji: "1f525".into(),
            x: 0.5,
            y: 0.5,
            size: 0.3,
            start: Time::from_seconds(1.0),
            duration: Time::from_seconds(2.0),
            animate: None,
            pin: Default::default(),
        };
        assert!(!shows_at(&s, Time::from_seconds(0.7)) && shows_at(&s, Time::from_seconds(0.8)));
        let (s0, a0) = scale_and_alpha(&s, Time::from_seconds(0.75));
        assert!(s0 < 0.05 && a0 == 0.0);
        let (s1, _) = scale_and_alpha(&s, Time::from_seconds(0.95));
        assert!(s1 > 1.0, "overshoots a little: {s1}");
        assert_eq!(scale_and_alpha(&s, Time::from_seconds(1.0)), (1.0, 1.0), "whole on the frame it was placed on");
        assert_eq!(scale_and_alpha(&s, Time::from_seconds(2.0)), (1.0, 1.0));
        let (_, end) = scale_and_alpha(&s, Time::from_seconds(2.95));
        assert!(end < 0.5);
    }

    #[test]
    fn an_animated_sticker_moves_and_turns() {
        let s = Sticker {
            id: qassa_timeline::Id("s".into()),
            emoji: "1f525".into(),
            x: 0.5,
            y: 0.5,
            size: 0.3,
            start: Time::ZERO,
            duration: Time::from_seconds(5.0),
            animate: Some(qassa_timeline::Animate::Spin),
            pin: Default::default(),
        };
        let draw = |s: &Sticker, secs: f64| {
            let mut c = RgbaFrame { width: 120, height: 120, data: vec![0; 120 * 120 * 4], time: Time::ZERO };
            StickerPainter::default().paint(&mut c, s, Time::from_seconds(secs));
            c.data
        };
        assert_ne!(draw(&s, 0.5), draw(&s, 1.0), "it turns");
        let still = Sticker { animate: None, ..s.clone() };
        assert_eq!(draw(&s, 0.0), draw(&still, 0.0), "where it was placed on its first frame");
        let up = Sticker { animate: Some(qassa_timeline::Animate::Bounce), ..s.clone() };
        assert_ne!(draw(&up, 0.3), draw(&still, 0.3), "it hops");
        // Turned a quarter, the drawn part is still about the same amount.
        let ink = |d: &[u8]| d.as_chunks::<4>().0.iter().filter(|p| p.iter().take(3).any(|&c| c > 0)).count() as f32;
        let (a, b) = (ink(&draw(&still, 0.5)), ink(&draw(&s, 0.5)));
        assert!((a - b).abs() / a < 0.1, "{a} vs {b}");
    }
}
