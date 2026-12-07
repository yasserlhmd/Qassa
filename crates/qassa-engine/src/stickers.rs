//! Emoji stickers and line icons drawn on the picture. The pictures are
//! Twemoji SVGs and Tabler line icons (MIT) built into the app, turned into
//! pixels once per size, colour and (for an icon drawing itself on) step.
use qassa_media::RgbaFrame;
use qassa_timeline::{Sticker, Time, TICKS_PER_SECOND};
use std::collections::HashMap;

#[path = "emoji_list.rs"]
mod emoji_list;
#[path = "icon_list.rs"]
mod icon_list;

/// The code points of every built-in sticker, in file order.
pub fn names() -> impl Iterator<Item = &'static str> {
    emoji_list::EMOJI.iter().map(|(n, _)| *n)
}

/// The names of every built-in line icon ("heart").
pub fn icon_names() -> impl Iterator<Item = &'static str> {
    icon_list::ICONS.iter().map(|(n, _)| *n)
}

/// A line icon's SVG, its lines in `colour`.
pub fn icon_svg(name: &str, colour: &str) -> Option<String> {
    let svg = icon_list::ICONS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)?;
    // Every line and dot takes the colour (some icons fill small dots too).
    Some(svg.replace("currentColor", colour))
}

/// An icon as a sticker: in its colour, over a soft outline of the opposite
/// lightness, so it reads on any video (white on snow, dark on night).
pub fn icon_sticker_svg(name: &str, colour: &str) -> Option<String> {
    let plain = icon_svg(name, colour)?;
    let open = plain.find('>')? + 1;
    let close = plain.rfind("</svg>")?;
    let body = &plain[open..close];
    let halo = if lightness(colour) > 0.55 { "#10131a" } else { "#ffffff" };
    let under = body.replace(colour, halo);
    Some(format!("{}<g stroke=\"{halo}\" stroke-width=\"4\" opacity=\"0.45\">{under}</g>{body}</svg>", &plain[..open]))
}

/// How light a "#rrggbb" colour looks (0 black to 1 white).
fn lightness(hex: &str) -> f32 {
    let n = hex.strip_prefix('#').and_then(|h| u32::from_str_radix(h, 16).ok()).filter(|_| hex.len() == 7).unwrap_or(0xffffff);
    let ch = |s: u32| ((n >> s) & 255) as f32 / 255.0;
    0.299 * ch(16) + 0.587 * ch(8) + 0.114 * ch(0)
}

/// The longest line in each icon (in its 24 by 24 drawing), measured once.
fn longest_line(name: &str) -> f32 {
    static LONGEST: std::sync::OnceLock<HashMap<&'static str, f32>> = std::sync::OnceLock::new();
    let all = LONGEST.get_or_init(|| icon_list::ICONS.iter().map(|(n, svg)| (*n, line_lengths(svg).into_iter().fold(1.0f32, f32::max))).collect());
    all.get(name).copied().unwrap_or(100.0)
}

/// An icon's SVG drawn `part` of the way (0 to 1): each line dashed so only
/// its first stretch shows (the longest line is just whole at 1).
pub fn icon_part(svg: &str, longest: f32, part: f32) -> String {
    if part >= 1.0 {
        return svg.to_owned();
    }
    let dash = (part.max(0.0) * longest).max(0.001);
    svg.replacen("<svg ", &format!("<svg stroke-dasharray=\"{dash:.3} {:.3}\" ", longest + 1.0), 1)
}

/// Every line's length in an SVG (curves measured in small steps).
pub fn line_lengths(svg: &str) -> Vec<f32> {
    use resvg::tiny_skia::{PathSegment, Point};
    fn walk(g: &resvg::usvg::Group, out: &mut Vec<f32>) {
        for node in g.children() {
            match node {
                resvg::usvg::Node::Group(g) => walk(g, out),
                resvg::usvg::Node::Path(p) => {
                    let (mut len, mut at, mut start) = (0.0f32, Point::zero(), Point::zero());
                    let curve = |a: Point, f: &dyn Fn(f32) -> Point| {
                        (1..=32).fold((0.0, a), |(l, prev), i| {
                            let q = f(i as f32 / 32.0);
                            (l + prev.distance(q), q)
                        })
                    };
                    for seg in p.data().segments() {
                        match seg {
                            PathSegment::MoveTo(q) => (at, start) = (q, q),
                            PathSegment::LineTo(q) => (len, at) = (len + at.distance(q), q),
                            PathSegment::QuadTo(c, q) => {
                                let a = at;
                                let (l, _) = curve(a, &|t| {
                                    Point::from_xy(
                                        (1.0 - t).powi(2) * a.x + 2.0 * (1.0 - t) * t * c.x + t * t * q.x,
                                        (1.0 - t).powi(2) * a.y + 2.0 * (1.0 - t) * t * c.y + t * t * q.y,
                                    )
                                });
                                (len, at) = (len + l, q);
                            }
                            PathSegment::CubicTo(c1, c2, q) => {
                                let a = at;
                                let b = |t: f32, p0: f32, p1: f32, p2: f32, p3: f32| {
                                    (1.0 - t).powi(3) * p0 + 3.0 * (1.0 - t).powi(2) * t * p1 + 3.0 * (1.0 - t) * t * t * p2 + t.powi(3) * p3
                                };
                                let (l, _) = curve(a, &|t| Point::from_xy(b(t, a.x, c1.x, c2.x, q.x), b(t, a.y, c1.y, c2.y, q.y)));
                                (len, at) = (len + l, q);
                            }
                            PathSegment::Close => (len, at) = (len + at.distance(start), start),
                        }
                    }
                    out.push(len);
                }
                _ => {}
            }
        }
    }
    let Ok(tree) = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()) else { return Vec::new() };
    let mut out = Vec::new();
    walk(tree.root(), &mut out);
    out
}

fn svg(name: &str) -> Option<&'static str> {
    emoji_list::EMOJI.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

/// What a sticker shows: an emoji as drawn, or an icon in its colour, so
/// far drawn on.
fn source(s: &Sticker, part: f32) -> Option<String> {
    match s.icon() {
        Some(icon) => Some(icon_part(&icon_sticker_svg(icon, s.colour.as_deref().unwrap_or("#ffffff"))?, longest_line(icon), part)),
        None => svg(&s.emoji).map(str::to_owned),
    }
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
    /// Premultiplied RGBA squares by (picture, size in pixels, turn in degrees).
    cache: HashMap<(String, u32, i32), Option<(u32, Vec<u8>)>>,
}

impl StickerPainter {
    /// The emoji `px` pixels across, turned by `angle` degrees. A turned
    /// emoji sits in a bigger square so its corners fit.
    fn raster(&mut self, source: &str, px: u32, angle: i32) -> Option<&(u32, Vec<u8>)> {
        // Under about 128 MB of pictures.
        let bytes: usize = self.cache.values().flatten().map(|(_, px)| px.len()).sum();
        if self.cache.len() > 256 || bytes > 128 << 20 {
            self.cache.clear();
        }
        self.cache
            .entry((source.to_owned(), px, angle))
            .or_insert_with(|| {
                let tree = resvg::usvg::Tree::from_str(source, &resvg::usvg::Options::default()).ok()?;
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
        let part = crate::animate::draw_part(s.animate, (t - s.start).as_seconds() as f32);
        let Some(source) = source(s, part) else { return };
        let Some((side, data)) = self.raster(&source, px.min(2048), crate::animate::step(m.angle)) else { return };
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
            let (_, data) = p.raster(svg(n).unwrap(), 64, 0).unwrap_or_else(|| panic!("{n} does not draw"));
            assert!(data.as_chunks::<4>().0.iter().filter(|px| px[3] > 0).count() > 200, "{n} is empty");
        }
    }

    #[test]
    fn every_icon_draws_in_its_colour_and_draws_itself_on() {
        let mut p = StickerPainter::default();
        let names: Vec<_> = icon_names().collect();
        assert!(names.len() >= 150, "{}", names.len());
        for n in &names {
            let svg = icon_svg(n, "#ff0000").unwrap();
            let longest = longest_line(n);
            assert!(longest > 0.5 && longest < 100.0, "{n}: a line {longest} long");
            let (_, data) = p.raster(&svg, 64, 0).unwrap_or_else(|| panic!("{n} does not draw")).clone();
            let ink: Vec<_> = data.as_chunks::<4>().0.iter().filter(|px| px[3] > 0).copied().collect();
            assert!(ink.len() > 40, "{n} is empty");
            assert!(ink.iter().all(|px| px[1] == 0 && px[2] == 0), "{n} is drawn in red only");
            assert!(ink.iter().filter(|px| px[3] > 32).all(|px| px[0] > 0), "{n}: no part left black");
            let (_, half) = p.raster(&icon_part(&svg, longest, 0.3), 64, 0).unwrap().clone();
            let half = half.as_chunks::<4>().0.iter().filter(|px| px[3] > 0).count();
            assert!(half < ink.len(), "{n}: part way is less drawn ({half} of {})", ink.len());
        }
        assert!(icon_svg("no-such-icon", "#ffffff").is_none());
        // The dots in "discount" are filled in its colour too.
        assert!(!icon_svg("discount", "#ff0000").unwrap().contains("currentColor"));
    }

    #[test]
    fn an_icon_sticker_has_an_outline_that_reads_on_any_video() {
        let mut p = StickerPainter::default();
        for (colour, light_outline) in [("#ffffff", false), ("#1d2433", true)] {
            let svg = icon_sticker_svg("heart", colour).unwrap();
            let (_, data) = p.raster(&svg, 96, 0).unwrap().clone();
            let px = data.as_chunks::<4>().0;
            // Colour as drawn (the pixels are premultiplied).
            let light = |p: &[u8; 4]| p[0] as u32 * 255 / p[3].max(1) as u32 > 160;
            let main = px.iter().filter(|p| p[3] > 230 && light(p) != light_outline).count();
            let edge = px.iter().filter(|p| (60..=160).contains(&p[3]) && light(p) == light_outline).count();
            assert!(main > 100, "{colour}: the icon itself shows ({main})");
            assert!(edge > 20, "{colour}: an outline of the other lightness shows ({edge})");
        }
    }

    #[test]
    fn an_icon_sticker_draws_on_then_stays() {
        let s = Sticker {
            id: qassa_timeline::Id("i".into()),
            emoji: "icon-heart".into(),
            x: 0.5,
            y: 0.5,
            size: 0.6,
            start: Time::ZERO,
            duration: Time::from_seconds(4.0),
            animate: Some(qassa_timeline::Animate::Draw),
            colour: Some("#00ff00".into()),
            pin: Default::default(),
        };
        let ink = |secs: f64| {
            let mut c = RgbaFrame { width: 100, height: 100, data: vec![0; 100 * 100 * 4], time: Time::ZERO };
            StickerPainter::default().paint(&mut c, &s, Time::from_seconds(secs));
            // Green lines over a soft dark outline.
            assert!(c.data.as_chunks::<4>().0.iter().all(|p| p[0] <= 20 && p[2] <= 30), "green and its dark outline only");
            c.data.as_chunks::<4>().0.iter().filter(|p| p[1] > 128).count()
        };
        let (early, done, later) = (ink(0.2), ink(1.0), ink(3.0));
        assert!(early > 0 && early < done, "{early} then {done}");
        assert_eq!(done, later, "whole once drawn");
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
            colour: None,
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
            colour: None,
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
