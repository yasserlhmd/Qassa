//! Drawn scenes made on this computer: SVG frames (charts) turned into a
//! short video, a picture turned into line art, and that line art drawn
//! stroke by stroke on a board, with a pen, as a short video. The videos go
//! on the timeline like any other clip.

use qassa_media::{MediaResult, Mp4Writer, RgbaFrame, VideoQuality};
use qassa_timeline::Time;
use resvg::{tiny_skia, usvg};
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// Frames a second in drawn videos.
pub const FPS: u32 = 30;

fn options() -> &'static usvg::Options<'static> {
    static OPTIONS: OnceLock<usvg::Options<'static>> = OnceLock::new();
    OPTIONS.get_or_init(|| usvg::Options { font_family: "Cairo".into(), fontdb: Arc::new(crate::overlays::font_db()), ..usvg::Options::default() })
}

/// An SVG drawn `w` by `h` (its words in Cairo), on black where it leaves
/// anything uncovered. None when it can't be read.
pub fn svg_frame(svg: &str, w: u32, h: u32) -> Option<RgbaFrame> {
    let tree = usvg::Tree::from_str(svg, options()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
    pixmap.fill(tiny_skia::Color::BLACK);
    let size = tree.size();
    let (kx, ky) = (w as f32 / size.width().max(1.0), h as f32 / size.height().max(1.0));
    resvg::render(&tree, tiny_skia::Transform::from_scale(kx, ky), &mut pixmap.as_mut());
    Some(RgbaFrame { width: w, height: h, data: pixmap.take(), time: Time::ZERO })
}

/// Even sizes (the video encoder needs them).
fn even(w: u32, h: u32) -> (u32, u32) {
    ((w.max(2) / 2) * 2, (h.max(2) / 2) * 2)
}

fn writer(path: &Path, w: u32, h: u32) -> MediaResult<Mp4Writer> {
    Mp4Writer::create(path, w, h, (FPS as i32, 1), 0, VideoQuality { crf: 18, hardware: false, ..VideoQuality::default() })
}

/// The number of frames in `seconds`.
pub fn frame_count(seconds: f64) -> i64 {
    (seconds.max(1.0 / FPS as f64) * FPS as f64).round() as i64
}

/// What a drawing in progress was stopped by.
pub const STOPPED: &str = "stopped";

/// How often (in frames) a drawing says how far along it is.
const TICK_EVERY: i64 = 15;

/// Runs `make` to write the video at `path`; on any failure (or a stop) the
/// half-written file is taken away, so nothing is left behind.
fn keep_only_whole<T>(path: &Path, make: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let made = make();
    if made.is_err() {
        let _ = std::fs::remove_file(path);
    }
    made
}

/// A silent video `seconds` long from SVG frames at [`FPS`]: each frame in
/// turn, then the last one held to the end. `tick` hears how far along it
/// is (0 to 1) and stops it by answering false. Gives how many frames were
/// drawn from the SVGs.
pub fn svg_video(path: &Path, frames: &[String], w: u32, h: u32, seconds: f64, mut tick: impl FnMut(f32) -> bool) -> Result<usize, String> {
    let (w, h) = even(w, h);
    if frames.is_empty() {
        return Err("nothing to draw".into());
    }
    keep_only_whole(path, || {
        let mut out = writer(path, w, h).map_err(|e| e.to_string())?;
        let total = frame_count(seconds);
        let mut last: Option<RgbaFrame> = None;
        for i in 0..total {
            if i % TICK_EVERY == 0 && !tick(i as f32 / total as f32) {
                return Err(STOPPED.into());
            }
            if let Some(svg) = frames.get(i as usize) {
                last = Some(svg_frame(svg, w, h).ok_or("a frame could not be drawn")?);
            }
            if let Some(f) = &last {
                out.write_video(f, i).map_err(|e| e.to_string())?;
            }
        }
        out.finish().map_err(|e| e.to_string())?;
        Ok(frames.len().min(total as usize))
    })
}

// ---- Line art ----

/// A line of a picture, in parts of the picture (0 to 1 across and down).
pub type Stroke = Vec<[f32; 2]>;

/// A picture with see-through parts laid on a plain ground that stands out
/// from what is there: white under a dark logo, black under a light one,
/// so its outline is found either way.
fn flatten(f: &RgbaFrame) -> std::borrow::Cow<'_, RgbaFrame> {
    let px = f.data.as_chunks::<4>().0;
    if px.iter().all(|p| p[3] == 255) {
        return std::borrow::Cow::Borrowed(f);
    }
    let grey = |p: &[u8; 4]| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0;
    let (sum, weight) = px.iter().fold((0.0f32, 0.0f32), |(s, n), p| {
        let a = p[3] as f32 / 255.0;
        (s + grey(p) * a, n + a)
    });
    let ground = if weight > 0.0 && sum / weight > 0.5 { 0.0 } else { 255.0 };
    let data = px
        .iter()
        .flat_map(|p| {
            let a = p[3] as f32 / 255.0;
            let mix = |c: u8| (c as f32 * a + ground * (1.0 - a)).round() as u8;
            [mix(p[0]), mix(p[1]), mix(p[2]), 255]
        })
        .collect();
    std::borrow::Cow::Owned(RgbaFrame { width: f.width, height: f.height, data, time: f.time })
}

/// Grey, `w` by `h`, from 0 (black) to 1 (white).
struct Grey {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

impl Grey {
    fn of(f: &RgbaFrame) -> Grey {
        let v = f.data.as_chunks::<4>().0.iter().map(|p| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0).collect();
        Grey { w: f.width as usize, h: f.height as usize, v }
    }

    fn at(&self, x: isize, y: isize) -> f32 {
        let x = x.clamp(0, self.w as isize - 1) as usize;
        let y = y.clamp(0, self.h as isize - 1) as usize;
        self.v[y * self.w + x]
    }

    /// A soft blur (a small Gaussian, across then down).
    fn soften(&self) -> Grey {
        const K: [f32; 5] = [0.0614, 0.2448, 0.3877, 0.2448, 0.0614];
        let mut a = vec![0.0; self.v.len()];
        for y in 0..self.h {
            for x in 0..self.w {
                a[y * self.w + x] = (0..5).map(|i| K[i] * self.at(x as isize + i as isize - 2, y as isize)).sum();
            }
        }
        let across = Grey { w: self.w, h: self.h, v: a };
        let mut b = vec![0.0; self.v.len()];
        for y in 0..self.h {
            for x in 0..self.w {
                b[y * self.w + x] = (0..5).map(|i| K[i] * across.at(x as isize, y as isize + i as isize - 2)).sum();
            }
        }
        Grey { w: self.w, h: self.h, v: b }
    }
}

/// The picture's edges as thin lines (Canny: soften, slopes, keep only the
/// ridge of each edge, then strong edges and the weak ones joined to them).
/// `detail` from 0 (only the main shapes) to 1 (fine lines too).
pub fn edges(f: &RgbaFrame, detail: f32) -> (usize, usize, Vec<bool>) {
    let g = Grey::of(&flatten(f)).soften();
    let (w, h) = (g.w, g.h);
    let mut mag = vec![0.0f32; w * h];
    let mut dir = vec![0u8; w * h];
    for y in 0..h as isize {
        for x in 0..w as isize {
            let gx = g.at(x + 1, y - 1) + 2.0 * g.at(x + 1, y) + g.at(x + 1, y + 1) - g.at(x - 1, y - 1) - 2.0 * g.at(x - 1, y) - g.at(x - 1, y + 1);
            let gy = g.at(x - 1, y + 1) + 2.0 * g.at(x, y + 1) + g.at(x + 1, y + 1) - g.at(x - 1, y - 1) - 2.0 * g.at(x, y - 1) - g.at(x + 1, y - 1);
            let i = y as usize * w + x as usize;
            mag[i] = gx.hypot(gy);
            // The slope's direction in four steps: across, one diagonal, down, the other.
            let a = gy.atan2(gx).to_degrees().rem_euclid(180.0);
            dir[i] = if !(22.5..157.5).contains(&a) {
                0
            } else if a < 67.5 {
                1
            } else if a < 112.5 {
                2
            } else {
                3
            };
        }
    }
    let m = |x: isize, y: isize| if x < 0 || y < 0 || x >= w as isize || y >= h as isize { 0.0 } else { mag[y as usize * w + x as usize] };
    let mut thin = vec![0.0f32; w * h];
    for y in 0..h as isize {
        for x in 0..w as isize {
            let i = y as usize * w + x as usize;
            let (dx, dy) = [(1, 0), (1, 1), (0, 1), (-1, 1)][dir[i] as usize];
            // Ties go one way, so a ridge two pixels wide keeps one of them.
            if mag[i] > m(x + dx, y + dy) && mag[i] >= m(x - dx, y - dy) {
                thin[i] = mag[i];
            }
        }
    }
    // Strong: the top few percent of edge strengths (fewer with less detail).
    let mut strong: Vec<f32> = thin.iter().copied().filter(|v| *v > 0.02).collect();
    let keep = 0.75 - 0.35 * detail.clamp(0.0, 1.0);
    let high = if strong.is_empty() {
        f32::INFINITY
    } else {
        let k = ((strong.len() as f32 * keep) as usize).min(strong.len() - 1);
        *strong.select_nth_unstable_by(k, f32::total_cmp).1
    }
    .max(0.12);
    let low = high * 0.45;
    let mut on = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h).filter(|&i| thin[i] >= high).collect();
    for &i in &stack {
        on[i] = true;
    }
    while let Some(i) = stack.pop() {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        for (dx, dy) in NEIGHBOURS {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                continue;
            }
            let j = ny as usize * w + nx as usize;
            if !on[j] && thin[j] >= low {
                on[j] = true;
                stack.push(j);
            }
        }
    }
    (w, h, on)
}

const NEIGHBOURS: [(isize, isize); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

/// Edge pixels followed into lines: from each loose end first (so lines
/// are drawn end to end), then round what is left (closed shapes).
pub fn trace(w: usize, h: usize, on: &[bool]) -> Vec<Vec<(usize, usize)>> {
    let mut left = on.to_vec();
    fn around(left: &[bool], (w, h): (usize, usize), x: usize, y: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        NEIGHBOURS.iter().filter_map(move |(dx, dy)| {
            let (nx, ny) = (x as isize + dx, y as isize + dy);
            (nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h && left[ny as usize * w + nx as usize]).then_some((nx as usize, ny as usize))
        })
    }
    let mut lines = Vec::new();
    let follow = |left: &mut Vec<bool>, x: usize, y: usize| {
        let mut line = vec![(x, y)];
        left[y * w + x] = false;
        let (mut cx, mut cy) = (x, y);
        loop {
            let Some((nx, ny)) = around(left, (w, h), cx, cy).next() else { break };
            left[ny * w + nx] = false;
            line.push((nx, ny));
            (cx, cy) = (nx, ny);
        }
        line
    };
    for pass in 0..2 {
        for y in 0..h {
            for x in 0..w {
                if !left[y * w + x] {
                    continue;
                }
                // First pass: only loose ends (one neighbour or none).
                if pass == 0 && around(&left, (w, h), x, y).count() > 1 {
                    continue;
                }
                lines.push(follow(&mut left, x, y));
            }
        }
    }
    lines
}

/// A line with the points that add nothing taken out (Ramer–Douglas–Peucker).
pub fn simplify(points: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let (a, b) = (points[0], points[points.len() - 1]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dy);
    let (mut far, mut at) = (0.0f32, 0);
    for (i, p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
        let d = if len < 1e-6 { (p[0] - a[0]).hypot(p[1] - a[1]) } else { ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / len };
        if d > far {
            (far, at) = (d, i);
        }
    }
    if far <= tolerance {
        return vec![a, b];
    }
    let mut left = simplify(&points[..=at], tolerance);
    left.pop();
    left.extend(simplify(&points[at..], tolerance));
    left
}

/// The most lines a drawing keeps (the longest ones), so it stays quick to draw.
pub const MOST_STROKES: usize = 700;

/// A picture as line art: its edges, followed into lines, simplified, the
/// tiny specks left out; in parts of the picture.
pub fn line_art(picture: &RgbaFrame, detail: f32) -> Vec<Stroke> {
    let (w, h, on) = edges(picture, detail);
    let shortest = (w.max(h) as f32 * 0.02).max(4.0);
    let mut lines: Vec<(f32, Stroke)> = trace(w, h, &on)
        .into_iter()
        .filter_map(|line| {
            let pts: Vec<[f32; 2]> = line.iter().map(|&(x, y)| [x as f32, y as f32]).collect();
            let length: f32 = pts.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum();
            (length >= shortest).then(|| (length, simplify(&pts, 0.9).into_iter().map(|[x, y]| [(x + 0.5) / w as f32, (y + 0.5) / h as f32]).collect()))
        })
        .collect();
    lines.sort_by(|a, b| b.0.total_cmp(&a.0));
    lines.truncate(MOST_STROKES);
    lines.into_iter().map(|(_, s)| s).collect()
}

/// How big a picture is worked on for line art: its longer side, by detail.
pub fn line_art_size(detail: f32) -> u32 {
    (320.0 + 280.0 * detail.clamp(0.0, 1.0)).round() as u32
}

// ---- The board ----

/// A line and when it is drawn (seconds into the scene).
#[derive(Clone, Debug, PartialEq)]
pub struct TimedStroke {
    pub points: Stroke,
    pub start: f64,
    pub end: f64,
}

/// How long the picture takes to come in, in colour, at the end of a board.
pub const REVEAL_SECONDS: f64 = 1.0;
/// The picture starts coming in no later than this long before the end.
const REVEAL_START: f64 = 1.6;

/// A drawing on a board: what is drawn, where, in what colours.
pub struct Board<'a> {
    pub strokes: &'a [TimedStroke],
    pub seconds: f64,
    pub back: [u8; 3],
    pub ink: [u8; 3],
    /// The line's width, as a part of the frame's shorter side.
    pub width: f32,
    /// The picture's box on the board (x, y, w, h in parts of the frame).
    pub area: [f32; 4],
    pub pen: bool,
    /// The picture itself, in colour, fading in under the lines at the end
    /// (already the size of its box in pixels).
    pub reveal: Option<&'a RgbaFrame>,
}

/// The pen, drawn for this app: a marker leaning right, its tip at (0, 0)
/// and 200 units long; the tip in the ink's colour.
fn pen_svg(ink: [u8; 3]) -> String {
    let [r, g, b] = ink;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="200" viewBox="-20 -200 160 200"><g transform="rotate(32)"><path d="M-3 0 L3 0 L11 -34 L-11 -34 Z" fill="#{r:02x}{g:02x}{b:02x}"/><rect x="-15" y="-46" width="30" height="14" rx="3" fill="#c9ced8"/><rect x="-16" y="-196" width="32" height="152" rx="10" fill="#3a3f4b"/><rect x="-16" y="-150" width="32" height="40" fill="#{r:02x}{g:02x}{b:02x}"/><rect x="-10" y="-190" width="6" height="140" rx="3" fill="#ffffff" opacity="0.18"/></g></svg>"##
    )
}

fn sub_path(points: &[[f32; 2]], from: f32, to: f32, map: impl Fn([f32; 2]) -> (f32, f32)) -> Option<tiny_skia::Path> {
    // Lengths along the line, then the part between `from` and `to` (0 to 1).
    let pts: Vec<(f32, f32)> = points.iter().map(|p| map(*p)).collect();
    let mut acc = vec![0.0f32];
    for w in pts.windows(2) {
        acc.push(acc.last().unwrap() + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
    }
    let total = *acc.last()?;
    let (a, b) = (from.clamp(0.0, 1.0) * total, to.clamp(0.0, 1.0) * total);
    if b <= a && total > 0.0 {
        return None;
    }
    let at = |d: f32| {
        let i = acc.partition_point(|&x| x < d).clamp(1, pts.len().max(2) - 1).min(pts.len() - 1);
        let (p, q) = (pts[i - 1], pts[i]);
        let seg = acc[i] - acc[i - 1];
        let k = if seg > 0.0 { ((d - acc[i - 1]) / seg).clamp(0.0, 1.0) } else { 0.0 };
        (p.0 + (q.0 - p.0) * k, p.1 + (q.1 - p.1) * k)
    };
    if pts.len() < 2 {
        return None;
    }
    let mut pb = tiny_skia::PathBuilder::new();
    let s = at(a);
    pb.move_to(s.0, s.1);
    for (i, &d) in acc.iter().enumerate() {
        if d > a && d < b {
            pb.line_to(pts[i].0, pts[i].1);
        }
    }
    let e = at(b);
    // A dot still shows when the part is a single point.
    pb.line_to(e.0 + if (e.0 - s.0).abs() + (e.1 - s.1).abs() < 0.01 { 0.01 } else { 0.0 }, e.1);
    pb.finish()
}

fn progress(s: &TimedStroke, t: f64) -> f32 {
    if t <= s.start {
        0.0
    } else if t >= s.end {
        1.0
    } else {
        ((t - s.start) / (s.end - s.start).max(1e-6)) as f32
    }
}

/// Where the pen is at `t` (in pixels), or None when nothing is being drawn.
fn pen_at(strokes: &[TimedStroke], t: f64, map: &impl Fn([f32; 2]) -> (f32, f32)) -> Option<(f32, f32)> {
    for (i, s) in strokes.iter().enumerate() {
        if t < s.start {
            let prev = i.checked_sub(1).map(|j| &strokes[j]);
            let next = map(*s.points.first()?);
            return match prev {
                None => (t >= s.start - 0.3).then_some(next),
                Some(p) => {
                    let a = map(*p.points.last()?);
                    let k = ((t - p.end) / (s.start - p.end).max(1e-6)).clamp(0.0, 1.0) as f32;
                    Some((a.0 + (next.0 - a.0) * k, a.1 + (next.1 - a.1) * k))
                }
            };
        }
        if t <= s.end {
            let p = progress(s, t);
            let path = sub_path(&s.points, 0.0, p, map)?;
            let b = path.points().last()?;
            return Some((b.x, b.y));
        }
    }
    None
}

/// Every frame of the drawing, `w` by `h`, handed to `each` in turn: the
/// lines grow on a layer of their own (only the new bit is drawn each
/// frame), the board and the picture fading in go under, the pen on top.
pub fn board_frames(board: &Board, w: u32, h: u32, mut each: impl FnMut(&RgbaFrame, i64) -> Result<(), String>) -> Result<(), String> {
    let (w, h) = even(w, h);
    let mut ink = tiny_skia::Pixmap::new(w, h).ok_or("empty frame")?;
    let short = w.min(h) as f32;
    let [ax, ay, aw, ah] = board.area;
    let map = |p: [f32; 2]| ((ax + p[0] * aw) * w as f32, (ay + p[1] * ah) * h as f32);
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(board.ink[0], board.ink[1], board.ink[2], 255);
    paint.anti_alias = true;
    let stroke = tiny_skia::Stroke {
        width: (board.width * short).max(1.0),
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    let pen = if board.pen {
        let tree = usvg::Tree::from_str(&pen_svg(board.ink), &usvg::Options::default()).map_err(|e| e.to_string())?;
        let k = short * 0.0016;
        let (pw, ph) = ((160.0 * k).ceil() as u32, (200.0 * k).ceil() as u32);
        let mut p = tiny_skia::Pixmap::new(pw.max(1), ph.max(1)).ok_or("empty pen")?;
        resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut p.as_mut());
        // The tip is at (20, 200) in the pen's own units.
        Some((p, 20.0 * k, 200.0 * k))
    } else {
        None
    };
    let photo = match board.reveal {
        Some(f) => {
            let size = tiny_skia::IntSize::from_wh(f.width, f.height).ok_or("empty picture")?;
            // Kept see-through where the picture is (a logo on nothing comes
            // in as the logo alone), its colours weighed by that.
            let mut data = f.data.clone();
            for px in data.as_chunks_mut::<4>().0.iter_mut() {
                let a = px[3] as u16;
                for c in &mut px[..3] {
                    *c = ((*c as u16 * a + 127) / 255) as u8;
                }
            }
            Some(tiny_skia::Pixmap::from_vec(data, size).ok_or("bad picture")?)
        }
        None => None,
    };
    let drawn_by = board.strokes.iter().map(|s| s.end).fold(0.0f64, f64::max);
    let total = frame_count(board.seconds);
    let mut before = -1.0f64;
    let mut canvas = tiny_skia::Pixmap::new(w, h).ok_or("empty frame")?;
    for i in 0..total {
        let t = i as f64 / FPS as f64;
        for s in board.strokes {
            if s.end <= before || s.start > t {
                continue;
            }
            if let Some(path) = sub_path(&s.points, progress(s, before), progress(s, t), map) {
                ink.stroke_path(&path, &paint, &stroke, tiny_skia::Transform::identity(), None);
            }
        }
        before = t;
        let [r, g, b] = board.back;
        canvas.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
        if let Some(p) = &photo {
            // The picture comes in over a second once everything is drawn,
            // and always in time to be whole before the scene ends.
            let from = drawn_by.max(board.seconds - REVEAL_START).min(board.seconds - REVEAL_SECONDS - 0.2).max(0.0);
            let fade = ((t - from) / REVEAL_SECONDS).clamp(0.0, 1.0) as f32;
            if fade > 0.0 {
                let pp = tiny_skia::PixmapPaint { opacity: fade, ..Default::default() };
                canvas.draw_pixmap((ax * w as f32).round() as i32, (ay * h as f32).round() as i32, p.as_ref(), &pp, tiny_skia::Transform::identity(), None);
            }
        }
        canvas.draw_pixmap(0, 0, ink.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        if let (Some((p, tx, ty)), Some((x, y))) = (&pen, pen_at(board.strokes, t, &map)) {
            canvas.draw_pixmap(
                (x - tx).round() as i32,
                (y - ty).round() as i32,
                p.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                tiny_skia::Transform::identity(),
                None,
            );
        }
        let frame = RgbaFrame { width: w, height: h, data: canvas.data().to_vec(), time: Time::ZERO };
        each(&frame, i)?;
    }
    Ok(())
}

/// The drawing as a silent video at `path`; `tick` as for [`svg_video`].
pub fn board_video(path: &Path, board: &Board, w: u32, h: u32, mut tick: impl FnMut(f32) -> bool) -> Result<(), String> {
    let (w, h) = even(w, h);
    let total = frame_count(board.seconds);
    keep_only_whole(path, || {
        let mut out = writer(path, w, h).map_err(|e| e.to_string())?;
        board_frames(board, w, h, |f, i| {
            if i % TICK_EVERY == 0 && !tick(i as f32 / total as f32) {
                return Err(STOPPED.into());
            }
            out.write_video(f, i).map_err(|e| e.to_string())
        })?;
        out.finish().map_err(|e| e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square_picture(size: u32, inset: u32) -> RgbaFrame {
        let mut data = vec![255u8; (size * size * 4) as usize];
        for y in inset..size - inset {
            for x in inset..size - inset {
                let i = ((y * size + x) * 4) as usize;
                data[i..i + 3].copy_from_slice(&[0, 0, 0]);
            }
        }
        RgbaFrame { width: size, height: size, data, time: Time::ZERO }
    }

    fn length(s: &Stroke) -> f32 {
        s.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum()
    }

    #[test]
    fn a_dark_square_becomes_its_outline() {
        let strokes = line_art(&square_picture(200, 50), 0.5);
        assert!(!strokes.is_empty());
        let total: f32 = strokes.iter().map(length).sum();
        // The square is half the picture across: its outline is about 2 long.
        assert!((1.6..2.6).contains(&total), "outline {total} long in {} lines", strokes.len());
        for s in &strokes {
            for p in s {
                let on_edge = (p[0] - 0.25).abs() < 0.04 || (p[0] - 0.75).abs() < 0.04 || (p[1] - 0.25).abs() < 0.04 || (p[1] - 0.75).abs() < 0.04;
                assert!(on_edge, "{p:?} is off the outline");
            }
        }
        // Straight sides need few points.
        assert!(strokes.iter().map(Vec::len).sum::<usize>() < 40, "{}", strokes.iter().map(Vec::len).sum::<usize>());
    }

    #[test]
    fn a_plain_picture_has_no_lines() {
        let plain = RgbaFrame { width: 64, height: 64, data: vec![200; 64 * 64 * 4], time: Time::ZERO };
        assert!(line_art(&plain, 1.0).is_empty());
    }

    #[test]
    fn simplify_keeps_corners_and_drops_straight_runs() {
        let pts: Vec<[f32; 2]> = (0..=10).map(|i| [i as f32, 0.0]).chain((1..=10).map(|i| [10.0, i as f32])).collect();
        assert_eq!(simplify(&pts, 0.5), vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]);
    }

    #[test]
    fn trace_follows_a_line_from_its_end() {
        let (w, h) = (10, 3);
        let mut on = vec![false; w * h];
        for x in 2..8 {
            on[w + x] = true;
        }
        let lines = trace(w, h, &on);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].first(), Some(&(2, 1)));
        assert_eq!(lines[0].last(), Some(&(7, 1)));
    }

    #[test]
    fn the_board_draws_line_by_line_then_holds() {
        let strokes = vec![
            TimedStroke { points: vec![[0.0, 0.5], [1.0, 0.5]], start: 0.0, end: 0.5 },
            TimedStroke { points: vec![[0.5, 0.0], [0.5, 1.0]], start: 0.6, end: 1.0 },
        ];
        let board =
            Board { strokes: &strokes, seconds: 1.5, back: [255, 255, 255], ink: [0, 0, 0], width: 0.04, area: [0.1, 0.1, 0.8, 0.8], pen: true, reveal: None };
        let mut ink = Vec::new();
        let mut pen_frames = 0;
        board_frames(&board, 64, 64, |f, i| {
            let dark = f.data.as_chunks::<4>().0.iter().filter(|p| p[0] < 128).count();
            ink.push(dark);
            // The pen is a bluish grey; the lines black (their edges plain grey).
            if f.data.as_chunks::<4>().0.iter().any(|p| p[2] as i32 > p[0] as i32 + 10) {
                pen_frames += 1;
            }
            assert_eq!(f.width, 64);
            let _ = i;
            Ok(())
        })
        .unwrap();
        assert_eq!(ink.len(), 45, "1.5 s at 30 frames a second");
        assert!(ink[0] < ink[10] && ink[10] < ink[25], "{:?}", &ink[..30]);
        assert_eq!(ink[40], ink[44], "holds once drawn");
        assert!(pen_frames > 10 && pen_frames < 40, "the pen shows while drawing only ({pen_frames})");
    }

    /// A square of `colour` on nothing (see-through all around).
    fn logo(size: u32, inset: u32, colour: u8) -> RgbaFrame {
        let mut f = square_picture(size, inset);
        for (i, px) in f.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i as u32 % size, i as u32 / size);
            let inside = (inset..size - inset).contains(&x) && (inset..size - inset).contains(&y);
            *px = if inside { [colour, colour, colour, 255] } else { [0, 0, 0, 0] };
        }
        f
    }

    #[test]
    fn a_logo_on_nothing_still_becomes_its_outline() {
        for colour in [20u8, 240] {
            let strokes = line_art(&logo(200, 50, colour), 0.5);
            let total: f32 = strokes.iter().map(length).sum();
            assert!((1.6..2.6).contains(&total), "colour {colour}: outline {total} long");
        }
    }

    fn short_board<'a>(strokes: &'a [TimedStroke], reveal: Option<&'a RgbaFrame>) -> Board<'a> {
        Board { strokes, seconds: 3.0, back: [250, 250, 250], ink: [0, 0, 0], width: 0.02, area: [0.0, 0.0, 1.0, 1.0], pen: false, reveal }
    }

    #[test]
    fn the_picture_is_whole_by_the_end_even_in_a_short_scene() {
        // Drawn until the very end of a 3 second scene.
        let strokes = vec![TimedStroke { points: vec![[0.1, 0.1], [0.2, 0.1]], start: 0.0, end: 2.95 }];
        let mut photo = RgbaFrame { width: 64, height: 64, data: [200u8, 30, 30, 255].repeat(64 * 64), time: Time::ZERO };
        // Its left half is see-through: the board shows there, never black.
        for (i, px) in photo.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if i % 64 < 32 {
                px[3] = 0;
            }
        }
        let mut last = None;
        board_frames(&short_board(&strokes, Some(&photo)), 64, 64, |f, _| {
            last = Some(f.clone());
            Ok(())
        })
        .unwrap();
        let last = last.unwrap();
        let at = |x: usize, y: usize| &last.data[(y * 64 + x) * 4..(y * 64 + x) * 4 + 3];
        assert_eq!(at(48, 40), [200, 30, 30], "the picture has fully come in");
        assert_eq!(at(16, 40), [250, 250, 250], "the board shows where the picture is see-through");
    }

    #[test]
    fn a_stopped_or_failed_drawing_leaves_no_file() {
        let dir = std::env::temp_dir().join(format!("qassa-draw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let strokes = vec![TimedStroke { points: vec![[0.1, 0.1], [0.9, 0.9]], start: 0.0, end: 1.0 }];
        let path = dir.join("stopped.mp4");
        let mut ticks = 0;
        let made = board_video(&path, &short_board(&strokes, None), 64, 64, |_| {
            ticks += 1;
            ticks < 3
        });
        assert_eq!(made, Err(STOPPED.to_string()));
        assert!(!path.exists(), "the half-written video is gone");
        let path = dir.join("bad.mp4");
        assert!(svg_video(&path, &["not an svg".into()], 64, 64, 1.0, |_| true).is_err());
        assert!(!path.exists());
        let path = dir.join("whole.mp4");
        let mut seen = Vec::new();
        board_video(&path, &short_board(&strokes, None), 64, 64, |p| {
            seen.push(p);
            true
        })
        .unwrap();
        assert!(path.exists());
        assert!(seen.len() >= 5 && seen.windows(2).all(|w| w[0] < w[1]) && *seen.last().unwrap() < 1.0, "{seen:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn svg_frames_draw_words() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect width="200" height="100" fill="#ffffff"/><text x="100" y="60" font-size="40" text-anchor="middle" fill="#000000">١٢٣ abc</text></svg>"##;
        let f = svg_frame(svg, 200, 100).unwrap();
        let dark = f.data.as_chunks::<4>().0.iter().filter(|p| p[0] < 100).count();
        assert!(dark > 200, "the words show ({dark})");
    }
}
