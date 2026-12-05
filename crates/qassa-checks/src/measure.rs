//! Gathering the facts from real files and rendered frames. Both checks
//! work on their own copies (an asset, a cloned timeline), so the engine
//! stays free for editing while they run.

use crate::clip::{clip_issues, picture_stats, sound_stats, touches_edge, turned, ClipFacts, ClipReport};
use crate::post::{Frac, Seen, SeenKind};
use qassa_engine::faces::FaceFinder;
use qassa_engine::loudness::Meter;
use qassa_engine::steady::{moved_between, shakiness, SHAKE_RATE, SHAKE_SIZE};
use qassa_engine::{to_samples, AudioMixer, EngineError, EngineResult, Renderer};
use qassa_media::{AudioDecoder, RgbaFrame, VideoDecoder};
use qassa_timeline::{Asset, AssetKind, Id, Time, Timeline};

/// Frames looked at for light and faces.
const LOOKS: usize = 6;
/// Their size: plenty for light and for a face that matters.
const LOOK_SIZE: u32 = 360;
/// Stretches measured for shake, and how long each is.
const SHAKE_STRETCHES: usize = 3;
const SHAKE_SECONDS: f64 = 1.5;
/// Sound listened to: this many pieces of this many seconds.
const SOUND_PIECES: i64 = 4;
const SOUND_SECONDS: i64 = 6;
const SOUND_RATE: u32 = 48_000;

fn stopped() -> EngineError {
    EngineError::Cancelled
}

/// Looks at one clip's file quickly (a few frames, a few seconds of sound)
/// and says what is worth fixing. `project` is the video's frame size.
/// `progress` gets 0 to 1 and returns false to stop.
pub fn check_clip(asset: &Asset, project: (u32, u32), progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<ClipReport> {
    let name = std::path::Path::new(&asset.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut facts = ClipFacts { width: asset.width, height: asset.height, ..ClipFacts::default() };
    let length = asset.duration.as_seconds().max(0.0);
    let mut faces_seen_anywhere = false;
    if asset.kind == AssetKind::Video {
        let mut decoder = VideoDecoder::open(&asset.path)?;
        let mut finder = FaceFinder::new();
        // Light and faces, on frames spread over the clip.
        for i in 0..LOOKS {
            let t = Time::from_seconds(length * (i as f64 + 0.5) / LOOKS as f64);
            let frame = decoder.frame_at(t, LOOK_SIZE, LOOK_SIZE)?;
            facts.pictures.push(picture_stats(&frame));
            let faces = finder.face_boxes(&frame);
            if let Some(big) = faces.first() {
                facts.faces_upright += 1;
                faces_seen_anywhere = true;
                if touches_edge(*big) {
                    facts.faces_cut += 1;
                }
            } else {
                for quarter in [90u16, 270] {
                    if !finder.face_boxes(&turned(&frame, quarter)).is_empty() {
                        faces_seen_anywhere = true;
                        match facts.faces_turned.iter_mut().find(|t| t.0 == quarter) {
                            Some(t) => t.1 += 1,
                            None => facts.faces_turned.push((quarter, 1)),
                        }
                        break;
                    }
                }
            }
            if !progress(0.5 * (i + 1) as f32 / LOOKS as f32) {
                return Err(stopped());
            }
        }
        // Shake, on a few short stretches.
        if length >= 0.5 {
            let stretches = if length < SHAKE_SECONDS * 2.0 { 1 } else { SHAKE_STRETCHES };
            let span = SHAKE_SECONDS.min(length);
            let mut worst = 0.0f32;
            for s in 0..stretches {
                let from = (length - span) * (s as f64 + 0.5) / stretches as f64;
                let steps = (span * SHAKE_RATE) as usize;
                let (mut x, mut y) = (0.0f32, 0.0f32);
                let (mut px, mut py) = (Vec::with_capacity(steps), Vec::with_capacity(steps));
                let mut prev: Option<RgbaFrame> = None;
                for i in 0..steps {
                    let frame = decoder.frame_at(Time::from_seconds(from + i as f64 / SHAKE_RATE), SHAKE_SIZE, SHAKE_SIZE)?;
                    if let Some(p) = &prev {
                        if p.time != frame.time {
                            let (dx, dy) = moved_between(p, &frame);
                            x += dx;
                            y += dy;
                        }
                    }
                    px.push(x);
                    py.push(y);
                    prev = Some(frame);
                }
                worst = worst.max(shakiness(&px, &py));
                if !progress(0.5 + 0.3 * (s + 1) as f32 / stretches as f32) {
                    return Err(stopped());
                }
            }
            facts.shake = Some(worst);
        }
    }
    if asset.has_audio {
        let mut dec = AudioDecoder::for_asset(asset, SOUND_RATE)?;
        let total = (length as i64).max(1);
        let pieces = if total <= SOUND_PIECES * SOUND_SECONDS { 1 } else { SOUND_PIECES };
        let piece = SOUND_SECONDS.min(total) * SOUND_RATE as i64;
        let mut all = Vec::with_capacity((pieces * piece * 2) as usize);
        let mut buf = vec![0.0f32; (piece * 2) as usize];
        for p in 0..pieces {
            let start = if pieces == 1 { 0 } else { (total * SOUND_RATE as i64 - piece) * p / (pieces - 1) };
            dec.read(start, &mut buf)?;
            all.extend_from_slice(&buf);
        }
        facts.sound = Some(sound_stats(&all, SOUND_RATE));
    }
    progress(1.0);
    let issues = clip_issues(&facts, project);
    Ok(ClipReport { asset: asset.id.clone(), name, issues, no_faces: asset.kind == AssetKind::Video && !faces_seen_anywhere })
}

/// What the ready-to-post check measured on the video.
#[derive(Clone, Debug, Default)]
pub struct PostFacts {
    pub loudness: Option<f32>,
    pub seen: Vec<Seen>,
}

/// Frames are rendered this small to see where things are.
const SEE_SIZE: u32 = 360;
/// Caption moments looked at, spread over the video.
const CAPTION_LOOKS: usize = 6;
/// At most this many titles, stickers and library items each.
const MOST: usize = 12;
/// A pixel that changed this much is part of what was drawn.
const CHANGED: i32 = 24;
const LOUDNESS_RATE: u32 = 24_000;

/// The timeline with nothing drawn over the picture.
fn bare(tl: &Timeline) -> Timeline {
    let mut b = tl.clone();
    b.titles.clear();
    b.stickers.clear();
    b.overlays.clear();
    b.captions.enabled = false;
    b
}

/// WCAG's relative luminance of an sRGB colour.
fn luminance(p: &[u8]) -> f32 {
    let lin = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2])
}

fn ratio(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Where `with` differs from `without` (same size), and how much the drawn
/// part stands out from the picture behind it: the better of its darkest
/// and its lightest parts (an outline counts) against the average behind.
pub fn drawn(without: &RgbaFrame, with: &RgbaFrame) -> Option<(Frac, f32)> {
    let (w, h) = (with.width as usize, with.height as usize);
    if without.width != with.width || without.height != with.height || w == 0 || h == 0 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    let mut ink: Vec<f32> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let d = (0..3).map(|c| (with.data[i + c] as i32 - without.data[i + c] as i32).abs()).max().unwrap_or(0);
            if d > CHANGED {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
                ink.push(luminance(&with.data[i..i + 3]));
            }
        }
    }
    if ink.len() < 4 {
        return None;
    }
    let mut behind = 0.0;
    let mut n = 0.0;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let i = (y * w + x) * 4;
            behind += luminance(&without.data[i..i + 3]);
            n += 1.0;
        }
    }
    let behind = behind / n;
    ink.sort_by(f32::total_cmp);
    let (dark, light) = (ink[ink.len() / 10], ink[ink.len() * 9 / 10]);
    let contrast = ratio(dark, behind).max(ratio(light, behind));
    let rect = [x0 as f32 / w as f32, y0 as f32 / h as f32, (x1 + 1 - x0) as f32 / w as f32, (y1 + 1 - y0) as f32 / h as f32];
    Some((rect, contrast))
}

/// Spread `n` picks over `items`.
fn spread<T: Clone>(items: &[T], n: usize) -> Vec<T> {
    if items.len() <= n {
        return items.to_vec();
    }
    (0..n).map(|i| items[i * items.len() / n].clone()).collect()
}

/// Renders what is on screen, piece by piece, and measures the sound.
/// `progress` gets 0 to 1 and returns false to stop.
pub fn measure_post(tl: &Timeline, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<PostFacts> {
    let base = bare(tl);
    // What to look at: each piece alone, at a moment it shows.
    let mut looks: Vec<(SeenKind, Option<Id>, Time, Timeline)> = Vec::new();
    let mid = |start: Time, duration: Time| start + Time(duration.0 / 2);
    for t in spread(&tl.titles, MOST) {
        let mut only = base.clone();
        let at = mid(t.start, t.duration);
        only.titles = vec![t.clone()];
        looks.push((SeenKind::Title, Some(t.id.clone()), at, only));
    }
    for s in spread(&tl.stickers, MOST) {
        let mut only = base.clone();
        let at = mid(s.start, s.duration);
        only.stickers = vec![s.clone()];
        looks.push((SeenKind::Sticker, Some(s.id.clone()), at, only));
    }
    for o in spread(&tl.overlays.iter().filter(|o| !o.full).cloned().collect::<Vec<_>>(), MOST) {
        let mut only = base.clone();
        let at = mid(o.start, o.duration);
        only.overlays = vec![o.clone()];
        looks.push((SeenKind::Overlay, Some(o.id.clone()), at, only));
    }
    if tl.captions.enabled {
        let mut only = base.clone();
        only.captions.enabled = true;
        for page in spread(&tl.shown_caption_pages(), CAPTION_LOOKS) {
            looks.push((SeenKind::Captions, None, mid(page.start, page.end - page.start), only.clone()));
        }
    }

    let mut renderer = Renderer::default();
    let mut finder = FaceFinder::new();
    let mut plain: Vec<(Time, RgbaFrame, Vec<Frac>)> = Vec::new();
    let mut seen = Vec::new();
    let steps = looks.len() as f32 + 1.0;
    for (i, (kind, id, at, only)) in looks.into_iter().enumerate() {
        let k = match plain.iter().position(|p| p.0 == at) {
            Some(k) => k,
            None => {
                let frame = renderer.render(&base, at, SEE_SIZE, SEE_SIZE)?;
                let faces = finder.face_boxes(&frame);
                plain.push((at, frame, faces));
                plain.len() - 1
            }
        };
        let with = renderer.render(&only, at, SEE_SIZE, SEE_SIZE)?;
        if let Some((rect, contrast)) = drawn(&plain[k].1, &with) {
            seen.push(Seen { kind, id, at, rect, contrast, faces: plain[k].2.clone() });
        }
        if !progress((i + 1) as f32 / steps * 0.7) {
            return Err(stopped());
        }
    }

    // The loudness of the whole mix, as the export measures it.
    let mut mixer = AudioMixer::new(tl.clone(), LOUDNESS_RATE);
    let mut meter = Meter::new(LOUDNESS_RATE);
    let total = to_samples(tl.duration(), LOUDNESS_RATE);
    let mut buf = Vec::new();
    let mut at = 0;
    while at < total {
        let n = (LOUDNESS_RATE as i64 * 2).min(total - at);
        buf.resize(n as usize * 2, 0.0);
        mixer.mix(at, &mut buf);
        meter.add(&buf);
        at += n;
        if !progress(0.7 + 0.3 * at as f32 / total.max(1) as f32) {
            return Err(stopped());
        }
    }
    Ok(PostFacts { loudness: meter.lufs(), seen })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: u32, h: u32, v: u8) -> RgbaFrame {
        RgbaFrame { width: w, height: h, data: (0..w * h).flat_map(|_| [v, v, v, 255]).collect(), time: Time::ZERO }
    }

    fn paint(f: &mut RgbaFrame, x0: u32, y0: u32, x1: u32, y1: u32, v: u8) {
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * f.width + x) * 4) as usize;
                f.data[i..i + 3].copy_from_slice(&[v, v, v]);
            }
        }
    }

    #[test]
    fn finds_what_was_drawn_and_how_it_stands_out() {
        let back = flat(100, 200, 230);
        // Light grey words on a light picture: hard to read.
        let mut faint = back.clone();
        paint(&mut faint, 10, 150, 90, 170, 190);
        let (rect, contrast) = drawn(&back, &faint).unwrap();
        assert!((rect[0] - 0.1).abs() < 1e-6 && (rect[1] - 0.75).abs() < 1e-6 && (rect[2] - 0.8).abs() < 1e-6 && (rect[3] - 0.1).abs() < 1e-6);
        assert!(contrast < crate::post::MIN_CONTRAST, "{contrast}");
        // The same words with a dark outline read fine.
        let mut outlined = back.clone();
        paint(&mut outlined, 10, 150, 90, 170, 20);
        paint(&mut outlined, 14, 154, 86, 166, 190);
        let (_, contrast) = drawn(&back, &outlined).unwrap();
        assert!(contrast > 4.5, "{contrast}");
        // Nothing drawn.
        assert!(drawn(&back, &back.clone()).is_none());
    }

    #[test]
    fn spreads_picks() {
        assert_eq!(spread(&[1, 2, 3], 5), vec![1, 2, 3]);
        assert_eq!(spread(&(0..10).collect::<Vec<_>>(), 3), vec![0, 3, 6]);
    }
}
