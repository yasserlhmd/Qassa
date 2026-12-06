//! Is the face in a clip the person who gave consent? Each face found (by
//! the engine's face finder) is turned into a fingerprint, 128 numbers, by
//! SFace (OpenCV Zoo, Apache-2.0, 37 MB, run with tract); two pictures of
//! the same person give fingerprints that point the same way.
//!
//! SFace was trained on faces lined up by their eyes; here the face is cut
//! from the finder's box instead, which works but less sharply, so the
//! answer has three ways: the same person, someone else, or "not sure"
//! (refused too, with advice to film the consent take in the same place
//! and light as the clip).

use crate::{PresenterError, PresenterResult};
use qassa_media::{RgbaFrame, VideoDecoder};
use qassa_timeline::Time;
use std::path::Path;
use tract_onnx::prelude::*;

/// Fingerprints at least this alike (cosine) are the same person.
pub const SAME: f32 = 0.42;
/// Fingerprints less alike than this are someone else.
pub const DIFFERENT: f32 = 0.22;
/// SFace's input: a 112 × 112 colour picture.
const SIZE: usize = 112;

/// The face model file, downloaded with the presenter pack.
pub const SFACE: qassa_clone::models::ModelFile = qassa_clone::models::ModelFile {
    file: "sface.onnx",
    url: "https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models/face_recognition_sface/face_recognition_sface_2021dec.onnx",
    approx_bytes: 38_696_353,
    digest: qassa_clone::models::Digest::Sha256(SFACE_SHA256),
};
/// Its SHA-256, so a changed or damaged file is never used.
pub const SFACE_SHA256: &str = "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79";

/// Turns a face (a box in a picture) into a fingerprint.
pub trait Embedder {
    /// A short name kept with each person's fingerprints ("sface").
    fn name(&self) -> &'static str;
    /// `rect` is (left, top, width, height) as shares of the picture.
    fn embed(&mut self, frame: &RgbaFrame, rect: [f32; 4]) -> PresenterResult<Vec<f32>>;
}

/// How alike two fingerprints are: 1 the same, 0 unrelated.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na * nb)
    }
}

/// The face's square, grown by a tenth on each side, in pixels, inside the picture.
pub fn crop_box(rect: [f32; 4], width: u32, height: u32) -> (u32, u32, u32) {
    let (w, h) = (width as f32, height as f32);
    let side = (rect[2] * w).max(rect[3] * h) * 1.2;
    let cx = (rect[0] + rect[2] / 2.0) * w;
    let cy = (rect[1] + rect[3] / 2.0) * h;
    let side = side.min(w).min(h).max(1.0);
    let x = (cx - side / 2.0).clamp(0.0, w - side);
    let y = (cy - side / 2.0).clamp(0.0, h - side);
    (x.round() as u32, y.round() as u32, side.round() as u32)
}

/// The square at (x, y) of `side` pixels, scaled to `size` × `size`, as
/// planes of red, green and blue from 0 to 255 (nearest-sample average of a
/// 2 × 2 grid, enough for a fingerprint).
pub fn sample_square(frame: &RgbaFrame, (x, y, side): (u32, u32, u32), size: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; 3 * size * size];
    let step = side as f32 / size as f32;
    let at = |px: f32, py: f32, c: usize| {
        let xi = (px as u32).min(frame.width.saturating_sub(1));
        let yi = (py as u32).min(frame.height.saturating_sub(1));
        frame.data[((yi * frame.width + xi) * 4) as usize + c] as f32
    };
    for j in 0..size {
        for i in 0..size {
            let px = x as f32 + i as f32 * step;
            let py = y as f32 + j as f32 * step;
            for c in 0..3 {
                let q = step / 4.0;
                let v = (at(px + q, py + q, c) + at(px + 3.0 * q, py + q, c) + at(px + q, py + 3.0 * q, c) + at(px + 3.0 * q, py + 3.0 * q, c)) / 4.0;
                out[c * size * size + j * size + i] = v;
            }
        }
    }
    out
}

/// SFace through tract.
pub struct SFace {
    plan: std::sync::Arc<TypedRunnableModel>,
}

fn model_err(e: TractError) -> PresenterError {
    PresenterError::Model(format!("{e:#}"))
}

impl SFace {
    pub fn load(path: &Path) -> PresenterResult<SFace> {
        let plan = tract_onnx::onnx()
            .model_for_path(path)
            .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, SIZE, SIZE]).into()))
            .and_then(|m| m.into_optimized())
            .and_then(|m| m.into_runnable())
            .map_err(model_err)?;
        Ok(SFace { plan })
    }
}

impl Embedder for SFace {
    fn name(&self) -> &'static str {
        "sface"
    }

    fn embed(&mut self, frame: &RgbaFrame, rect: [f32; 4]) -> PresenterResult<Vec<f32>> {
        let pixels = sample_square(frame, crop_box(rect, frame.width, frame.height), SIZE);
        let input = tract_ndarray::Array4::from_shape_vec((1, 3, SIZE, SIZE), pixels).map_err(|e| PresenterError::Model(e.to_string()))?;
        let out = self.plan.run(tvec![input.into_tensor().into()]).map_err(model_err)?;
        let v = out[0].cast_to::<f32>().map_err(model_err)?;
        Ok(v.to_plain_array_view::<f32>().map_err(model_err)?.iter().copied().collect())
    }
}

/// A stand-in for tests: the "fingerprint" is the average colour inside the
/// box, so a red clip matches a red consent take and not a blue one.
#[derive(Default)]
pub struct FakeEmbedder;

impl Embedder for FakeEmbedder {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn embed(&mut self, frame: &RgbaFrame, rect: [f32; 4]) -> PresenterResult<Vec<f32>> {
        let px = sample_square(frame, crop_box(rect, frame.width, frame.height), 8);
        let n = 64.0;
        Ok((0..3).map(|c| px[c * 64..(c + 1) * 64].iter().sum::<f32>() / n / 255.0 + 0.01).collect())
    }
}

/// What was seen in one sampled picture: how many faces, and the biggest
/// one's fingerprint.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub faces: usize,
    pub print: Option<Vec<f32>>,
    /// The biggest face's box.
    pub rect: Option<[f32; 4]>,
}

/// Looks at `count` pictures spread over `[from, to)` of a video (or the
/// one picture of a photo). `find` gives the faces in a picture, biggest first.
pub fn look(
    path: &Path,
    from: Time,
    to: Time,
    count: usize,
    find: &mut dyn FnMut(&RgbaFrame) -> Vec<[f32; 4]>,
    embedder: &mut dyn Embedder,
    progress: &mut dyn FnMut(f32) -> bool,
) -> PresenterResult<Vec<Seen>> {
    let mut dec = VideoDecoder::open(path)?;
    let count = count.max(1);
    let span = (to - from).as_seconds().max(0.0);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let t = from + Time::from_seconds(span * (i as f64 + 0.5) / count as f64);
        let frame = dec.frame_at(t, 640, 640)?;
        let boxes = find(&frame);
        let print = match boxes.first() {
            Some(r) => Some(embedder.embed(&frame, *r)?),
            None => None,
        };
        out.push(Seen { faces: boxes.len(), print, rect: boxes.first().copied() });
        if !progress((i + 1) as f32 / count as f32) {
            return Err(PresenterError::Cancelled);
        }
    }
    Ok(out)
}

/// Whether a consent take is good: what went wrong if not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeProblem {
    /// No face in most of it.
    NoFace,
    /// Someone else is in the picture too.
    Many,
    /// The face changes too much from picture to picture.
    Unsteady,
    /// The mouth hardly moves: a photo, or a face held still on a screen.
    Still,
    /// The mouth moves, but not with the voice: the person on camera is not
    /// the one speaking.
    NotInSync,
}

// ---- Is the face on camera the one speaking? ----
//
// A consent take must show a live person saying the sentence, not a photo
// or a face on a phone held up to the camera. Two plain measures, from the
// faces Qassa already finds and the take's own sound:
//
// - how open the mouth looks in each picture: the mouth (the lower middle
//   of the face) against the eyes' band above it; an open mouth is darker
//   inside, so the difference grows as it opens;
// - how loud the voice is at that moment.
//
// A face that is speaking opens its mouth when the voice is loud: the two
// rise and fall together (their correlation is clearly above zero). A photo's
// mouth never changes ([`TakeProblem::Still`]); a moved photo or someone
// else's face changes, but not with the voice ([`TakeProblem::NotInSync`]).

/// Side of the grey square a face is looked at in.
const LIVE_SIZE: usize = 32;
/// Pictures a second looked at for the mouth.
pub const LIVE_FPS: f64 = 10.0;
/// At most this many pictures (a long take is looked at more sparsely).
pub const LIVE_MAX: usize = 120;
/// The mouth's openness must change by at least this much over the take
/// (standard deviation, in grey levels of 255), or the face is still.
pub const MIN_MOUTH_CHANGE: f32 = 1.0;
/// The mouth's openness and the voice's loudness must go together at least
/// this much (Pearson correlation, -1..1).
pub const MIN_SYNC: f32 = 0.25;
/// Pictures with a face needed to judge at all.
const MIN_LIVE_FRAMES: usize = 8;

/// How open the mouth looks in a picture: the face cut as a grey square,
/// the mouth's band (rows 20-29 of 32, the middle half across) darker than
/// the eyes' band (rows 6-13) by this many grey levels.
pub fn openness(frame: &RgbaFrame, rect: [f32; 4]) -> f32 {
    let px = sample_square(frame, crop_box(rect, frame.width, frame.height), LIVE_SIZE);
    let n = LIVE_SIZE * LIVE_SIZE;
    let grey = |i: usize| 0.299 * px[i] + 0.587 * px[n + i] + 0.114 * px[2 * n + i];
    let band = |rows: std::ops::Range<usize>, cols: std::ops::Range<usize>| {
        let mut sum = 0.0;
        let mut count = 0.0;
        for r in rows {
            for c in cols.clone() {
                sum += grey(r * LIVE_SIZE + c);
                count += 1.0;
            }
        }
        sum / count
    };
    band(6..14, 4..28) - band(20..30, 8..24)
}

/// Loudness (dB) of `pcm` (at `rate`) in the 0.1 s around second `t`.
pub fn loudness_at(pcm: &[f32], rate: u32, t: f64) -> f32 {
    let a = (((t - 0.05).max(0.0)) * rate as f64) as usize;
    let b = (((t + 0.05) * rate as f64) as usize).min(pcm.len());
    if b <= a {
        return -80.0;
    }
    let rms = (pcm[a..b].iter().map(|s| s * s).sum::<f32>() / (b - a) as f32).sqrt();
    20.0 * (rms + 1e-4).log10()
}

/// Pearson correlation of two series, 0 when either does not change.
pub fn correlation(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    if n < 2 {
        return 0.0;
    }
    let (ma, mb) = (a[..n].iter().sum::<f32>() / n as f32, b[..n].iter().sum::<f32>() / n as f32);
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (x, y) = (a[i] - ma, b[i] - mb);
        sab += x * y;
        saa += x * x;
        sbb += y * y;
    }
    if saa <= 1e-9 || sbb <= 1e-9 {
        0.0
    } else {
        sab / (saa.sqrt() * sbb.sqrt())
    }
}

/// What was measured: how much the mouth moved and how well it went with the voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Live {
    /// Standard deviation of the mouth's openness over the take (grey levels).
    pub mouth_change: f32,
    /// Correlation of openness and loudness.
    pub sync: f32,
    /// Pictures with a face that were measured.
    pub frames: usize,
}

/// Measures a take from its mouth openness at times (None: no face then)
/// and its sound.
pub fn live(open: &[(f64, Option<f32>)], pcm: &[f32], rate: u32) -> Live {
    let seen: Vec<(f32, f32)> = open.iter().filter_map(|(t, o)| o.map(|o| (o, loudness_at(pcm, rate, *t)))).collect();
    let mouth: Vec<f32> = seen.iter().map(|s| s.0).collect();
    let loud: Vec<f32> = seen.iter().map(|s| s.1).collect();
    let n = mouth.len().max(1) as f32;
    let mean = mouth.iter().sum::<f32>() / n;
    let sd = (mouth.iter().map(|m| (m - mean).powi(2)).sum::<f32>() / n).sqrt();
    Live { mouth_change: sd, sync: correlation(&mouth, &loud), frames: seen.len() }
}

/// Whether the measures show a live, speaking face.
pub fn judge_live(l: Live) -> Result<(), TakeProblem> {
    if l.frames < MIN_LIVE_FRAMES {
        return Err(TakeProblem::NoFace);
    }
    if l.mouth_change < MIN_MOUTH_CHANGE {
        return Err(TakeProblem::Still);
    }
    if l.sync < MIN_SYNC {
        return Err(TakeProblem::NotInSync);
    }
    Ok(())
}

/// The mouth's openness at times spread over `[from, to)` of a video, about
/// [`LIVE_FPS`] a second (at most [`LIVE_MAX`]); times are from `from`.
pub fn watch_mouth(
    path: &Path,
    from: Time,
    to: Time,
    find: &mut dyn FnMut(&RgbaFrame) -> Vec<[f32; 4]>,
    progress: &mut dyn FnMut(f32) -> bool,
) -> PresenterResult<Vec<(f64, Option<f32>)>> {
    let mut dec = VideoDecoder::open(path)?;
    let span = (to - from).as_seconds().max(0.0);
    let count = ((span * LIVE_FPS) as usize).clamp(1, LIVE_MAX);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let t = span * (i as f64 + 0.5) / count as f64;
        let frame = dec.frame_at(from + Time::from_seconds(t), 640, 640)?;
        out.push((t, find(&frame).first().map(|r| openness(&frame, *r))));
        if !progress((i + 1) as f32 / count as f32) {
            return Err(PresenterError::Cancelled);
        }
    }
    Ok(out)
}

/// The fingerprints to keep from a consent take (up to five), or why it
/// can't be used. One face must be seen in most pictures, alone, and look
/// like itself throughout.
pub fn take_prints(seen: &[Seen]) -> Result<Vec<Vec<f32>>, TakeProblem> {
    let n = seen.len().max(1) as f32;
    let one: Vec<&Vec<f32>> = seen.iter().filter(|s| s.faces == 1).filter_map(|s| s.print.as_ref()).collect();
    let many = seen.iter().filter(|s| s.faces > 1).count() as f32;
    if many / n > 0.3 {
        return Err(TakeProblem::Many);
    }
    if (one.len() as f32) / n < 0.6 {
        return Err(TakeProblem::NoFace);
    }
    let mut scores = Vec::new();
    for (i, a) in one.iter().enumerate() {
        for b in &one[i + 1..] {
            scores.push(cosine(a, b));
        }
    }
    if median(&mut scores).is_some_and(|m| m < SAME) {
        return Err(TakeProblem::Unsteady);
    }
    let step = (one.len() as f32 / 5.0).max(1.0);
    Ok((0..one.len().min(5)).map(|i| one[((i as f32 * step) as usize).min(one.len() - 1)].clone()).collect())
}

/// The answer for a clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceMatch {
    Same,
    /// Someone else's face: refused.
    Different,
    /// Too unlike to be sure: refused, with advice.
    Unsure,
    /// No face in most of the clip.
    NoFace,
}

fn median(v: &mut [f32]) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f32::total_cmp);
    Some(v[v.len() / 2])
}

/// Whether the face in `seen` (sampled from a clip) is the person with
/// fingerprints `person`: the middle score of the pictures with a face.
pub fn face_match(person: &[Vec<f32>], seen: &[Seen]) -> FaceMatch {
    let mut scores: Vec<f32> = seen.iter().filter_map(|s| s.print.as_ref()).map(|p| person.iter().map(|q| cosine(p, q)).fold(f32::MIN, f32::max)).collect();
    if person.is_empty() || (scores.len() as f32) < seen.len() as f32 * 0.5 {
        return FaceMatch::NoFace;
    }
    match median(&mut scores) {
        Some(m) if m >= SAME => FaceMatch::Same,
        Some(m) if m < DIFFERENT => FaceMatch::Different,
        _ => FaceMatch::Unsure,
    }
}

/// SHA-256 of a file, as lower-case hex.
pub fn sha256_file(path: &Path) -> PresenterResult<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(print: Option<Vec<f32>>, faces: usize) -> Seen {
        Seen { faces, rect: print.as_ref().map(|_| [0.3, 0.2, 0.4, 0.5]), print }
    }

    fn solid(w: u32, h: u32, rgb: [u8; 3]) -> RgbaFrame {
        RgbaFrame { width: w, height: h, data: (0..w * h).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect(), time: Time::ZERO }
    }

    #[test]
    fn cosine_says_how_alike_two_prints_are() {
        assert!((cosine(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert!((cosine(&[1.0, 0.0], &[-1.0, 0.0]) + 1.0).abs() < 1e-6);
        assert_eq!(cosine(&[1.0], &[1.0, 2.0]), 0.0, "different lengths never match");
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 1.0]), 0.0);
    }

    #[test]
    fn the_face_is_cut_as_a_square_inside_the_picture() {
        assert_eq!(crop_box([0.4, 0.3, 0.2, 0.2], 1000, 500), (380, 80, 240));
        // Near an edge it moves in rather than leave the picture.
        let (x, y, side) = crop_box([0.9, 0.0, 0.2, 0.3], 1000, 500);
        assert!(x + side <= 1000 && y == 0 && side == 240, "{x} {y} {side}");
        let px = sample_square(&solid(64, 64, [10, 20, 30]), (0, 0, 64), 4);
        assert_eq!(px.len(), 48);
        assert_eq!((px[0], px[16], px[32]), (10.0, 20.0, 30.0), "planes of red, green, blue");
    }

    #[test]
    fn the_stand_in_print_is_the_colour_of_the_face() {
        let mut e = FakeEmbedder;
        let red = e.embed(&solid(100, 100, [250, 0, 0]), [0.25, 0.25, 0.5, 0.5]).unwrap();
        let red2 = e.embed(&solid(80, 120, [240, 10, 0]), [0.25, 0.25, 0.5, 0.5]).unwrap();
        let blue = e.embed(&solid(100, 100, [0, 0, 250]), [0.25, 0.25, 0.5, 0.5]).unwrap();
        assert!(cosine(&red, &red2) > SAME);
        assert!(cosine(&red, &blue) < DIFFERENT);
    }

    #[test]
    fn a_consent_take_needs_one_steady_face() {
        let a = vec![1.0, 0.1, 0.0];
        let b = vec![0.0, 0.1, 1.0];
        let good: Vec<Seen> = (0..8).map(|i| seen(Some(vec![1.0, 0.1 + i as f32 * 0.01, 0.0]), 1)).collect();
        assert_eq!(take_prints(&good).unwrap().len(), 5);
        let mut empty = good.clone();
        for s in empty.iter_mut().take(4) {
            *s = seen(None, 0);
        }
        assert_eq!(take_prints(&empty), Err(TakeProblem::NoFace));
        let crowd: Vec<Seen> = (0..8).map(|i| seen(Some(a.clone()), if i < 3 { 2 } else { 1 })).collect();
        assert_eq!(take_prints(&crowd), Err(TakeProblem::Many));
        let swapped: Vec<Seen> = (0..8).map(|i| seen(Some(if i % 2 == 0 { a.clone() } else { b.clone() }), 1)).collect();
        assert_eq!(take_prints(&swapped), Err(TakeProblem::Unsteady), "two people taking turns");
        // A short take keeps what it has.
        assert_eq!(take_prints(&good[..2]).unwrap().len(), 2);
    }

    /// A take's mouth openness and sound: a face whose drawn mouth opens by
    /// `mouth(t)` while the voice's loudness follows `voice(t)` (0..1).
    fn take(mouth: impl Fn(f64) -> f32, voice: impl Fn(f64) -> f32) -> (Vec<(f64, Option<f32>)>, Vec<f32>) {
        let rate = 16_000u32;
        let pcm: Vec<f32> = (0..rate as usize * 4)
            .map(|i| {
                let t = i as f64 / rate as f64;
                0.3 * voice(t) * (t as f32 * 220.0 * std::f32::consts::TAU).sin()
            })
            .collect();
        let face = [0.25, 0.2, 0.5, 0.5];
        let open = (0..40)
            .map(|i| {
                let t = i as f64 * 0.1 + 0.05;
                let mut f = solid(240, 320, [200, 150, 130]);
                crate::backend::draw_mouth(&mut f, face, mouth(t));
                (t, Some(openness(&f, face)))
            })
            .collect();
        (open, pcm)
    }

    fn syllables(t: f64) -> f32 {
        // About three syllables a second, with short pauses.
        (0.5 + 0.5 * (t * 3.0 * std::f64::consts::TAU).sin()).powi(2) as f32
    }

    #[test]
    fn a_speaking_face_opens_its_mouth_with_the_voice() {
        let (open, pcm) = take(syllables, syllables);
        let l = live(&open, &pcm, 16_000);
        assert!(l.mouth_change > MIN_MOUTH_CHANGE && l.sync > 0.8, "{l:?}");
        assert_eq!(judge_live(l), Ok(()));
    }

    #[test]
    fn a_photo_or_a_still_face_is_refused() {
        // The voice speaks, the mouth never moves: a photo held up.
        let (open, pcm) = take(|_| 0.2, syllables);
        let l = live(&open, &pcm, 16_000);
        assert!(l.mouth_change < MIN_MOUTH_CHANGE, "{l:?}");
        assert_eq!(judge_live(l), Err(TakeProblem::Still));
    }

    #[test]
    fn a_mouth_that_moves_out_of_step_with_the_voice_is_refused() {
        // The mouth opens in the pauses: someone else is speaking.
        let (open, pcm) = take(|t| 1.0 - syllables(t), syllables);
        let l = live(&open, &pcm, 16_000);
        assert!(l.mouth_change > MIN_MOUTH_CHANGE && l.sync < MIN_SYNC, "{l:?}");
        assert_eq!(judge_live(l), Err(TakeProblem::NotInSync));
        // Moving at its own pace, not the voice's.
        let (open, pcm) = take(|t| (0.5 + 0.5 * (t * 1.1 * std::f64::consts::TAU).cos()) as f32, syllables);
        assert_eq!(judge_live(live(&open, &pcm, 16_000)), Err(TakeProblem::NotInSync));
        // Too few pictures with a face to judge.
        assert_eq!(judge_live(Live { mouth_change: 5.0, sync: 0.9, frames: 3 }), Err(TakeProblem::NoFace));
    }

    #[test]
    fn correlation_and_loudness_are_plain_measures() {
        assert!((correlation(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]) - 1.0).abs() < 1e-5);
        assert!((correlation(&[1.0, 2.0, 3.0], &[3.0, 2.0, 1.0]) + 1.0).abs() < 1e-5);
        assert_eq!(correlation(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]), 0.0, "nothing changes: no correlation");
        assert!(loudness_at(&[0.5; 16_000], 16_000, 0.5) > loudness_at(&[0.05; 16_000], 16_000, 0.5) + 15.0);
        assert_eq!(loudness_at(&[], 16_000, 1.0), -80.0);
    }

    #[test]
    fn a_clip_matches_only_the_person_who_agreed() {
        let me = vec![vec![1.0, 0.2, 0.0], vec![0.9, 0.25, 0.05]];
        let clip = |p: Vec<f32>| -> Vec<Seen> { (0..6).map(|_| seen(Some(p.clone()), 1)).collect() };
        assert_eq!(face_match(&me, &clip(vec![1.0, 0.22, 0.02])), FaceMatch::Same);
        assert_eq!(face_match(&me, &clip(vec![0.0, 0.1, 1.0])), FaceMatch::Different);
        assert_eq!(face_match(&me, &clip(vec![0.3, 0.0, 0.95])), FaceMatch::Unsure);
        let faceless: Vec<Seen> = (0..6).map(|i| seen(if i == 0 { Some(vec![1.0, 0.2, 0.0]) } else { None }, usize::from(i == 0))).collect();
        assert_eq!(face_match(&me, &faceless), FaceMatch::NoFace);
        assert_eq!(face_match(&[], &clip(vec![1.0, 0.2, 0.0])), FaceMatch::NoFace, "no prints kept: never a match");
    }

    #[test]
    fn files_are_checked_by_their_sha256() {
        let p = std::env::temp_dir().join(format!("qassa-presenter-sha-{}", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(sha256_file(&p).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let _ = std::fs::remove_file(p);
    }
}
