//! No filming: scenes made from what someone has (words, photos, audio, a
//! product) put on the timeline as ordinary items, so every tool still
//! works on them. The plan comes from the interface (sceneMath.ts); this
//! side only draws the still backgrounds (a colour fade, a blurred photo, a
//! whole photo on a colour, a moving waveform strip), finds faces in
//! photos, times the words against the voice (the script-true captions'
//! matching, spread evenly when nothing can listen) and applies everything
//! as one undo step.
//!
//! A plan goes at the end of the main track (a new video), on a track on
//! top from a moment (B-roll that keeps the sound), or instead of a stretch
//! of the main track.

use crate::{snapshot, Shared, Snapshot};
use qassa_engine::Engine;
use qassa_media::{RgbaFrame, VideoDecoder};
use qassa_speech::align::{align, line_reports, normalize, script_true_words, script_words, split_take, LineStatus, Pair};
use qassa_timeline::{
    AiMade, Asset, AssetKind, CaptionStyle, Clip, Credit, FocusKey, Framing, Id, Layout, Motion, MotionKey, Op, Time, Title, TitleLook, TitleMotion, Track,
    TrackKind, Transcript, Transition, TransitionKind, Word,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use tauri::ipc::Response;
use tauri::AppHandle;

pub const SCENES_LABEL: &str = "Add scenes";
/// Seconds of sound a waveform strip shows across its box.
const WAVE_WINDOW: f64 = 6.0;
/// One still per this many seconds of waveform, so no picture is too wide.
const WAVE_CHUNK: f64 = 60.0;
const FADE_SECONDS: f64 = 0.4;
/// Loudness peaks read per second for a waveform.
const WAVE_PER_SECOND: u32 = 50;

fn code(c: &str) -> String {
    format!("scenes:{c}")
}

/// What is behind a scene's words.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Background {
    /// A top-to-bottom fade between two colours ("#rrggbb").
    Gradient { top: String, bottom: String },
    /// The photo filling the frame, looking at the scene's focus.
    Photo { path: String },
    /// The photo filling the frame, blurred and dimmed for words on top.
    Blur { path: String },
    /// The whole photo (never cropped) on a colour fade: a product shot.
    /// `size` is its largest side as a part of the frame, `y` its middle.
    Framed { path: String, top: String, bottom: String, size: f32, y: f32 },
    /// The whole photo on a blurred copy of itself: cover art.
    Art { path: String, size: f32, y: f32 },
}

/// A motion key, `at` seconds into the scene.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub at: f64,
    pub scale: f32,
    pub x: f32,
    pub y: f32,
    #[serde(default = "one")]
    pub opacity: f32,
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub seconds: f64,
    pub background: Background,
    /// Where a photo background looks (a face), as parts of the photo.
    #[serde(default)]
    pub focus: Option<[f32; 2]>,
    #[serde(default)]
    pub motion: Vec<Key>,
    /// Fades in from the scene before it.
    #[serde(default)]
    pub fade: bool,
    /// A framed photo's own background taken out (the existing background
    /// removal): the photo goes on top in its box, with the colour behind.
    #[serde(default)]
    pub cutout: bool,
    /// A video shown in the scene (a screen recording, a stock clip): over
    /// the whole frame, or in a box on the background.
    #[serde(default)]
    pub clip: Option<ClipSpec>,
    /// Where the scene's picture (or its video) came from, when it was found
    /// online: kept with the file for the ready-to-post check.
    #[serde(default)]
    pub credit: Option<Credit>,
    /// The AI mark of a picture or clip made with AI (made from words, or a
    /// photo moved in depth): kept with the file for the AI label.
    #[serde(default)]
    pub made: Option<AiMade>,
}

/// A video in a scene, from `from` seconds into the file.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipSpec {
    pub path: String,
    #[serde(default)]
    pub from: f64,
    /// In this box on the scene's background (None: the whole frame).
    #[serde(default, rename = "box")]
    pub area: Option<BoxSpec>,
    /// How round its corners are (0 to 1).
    #[serde(default)]
    pub round: f32,
    /// Its own sound: 1 as recorded, 0 silent (B-roll over a filmed video).
    #[serde(default = "one")]
    pub volume: f32,
}

/// Words on screen, `start` seconds after the plan's start.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleSpec {
    pub text: String,
    pub start: f64,
    pub seconds: f64,
    #[serde(default)]
    pub look: TitleLook,
    #[serde(default)]
    pub motion: TitleMotion,
}

/// A sound file `start` seconds after the plan's start.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSpec {
    pub path: String,
    pub start: f64,
    /// The words it says (a script, lyrics), line by line: they become its
    /// captions, timed to the sound.
    #[serde(default)]
    pub lines: Vec<String>,
    /// Listen to it (when speech recognition is ready) for word timing, or
    /// for its captions when there are no lines.
    #[serde(default)]
    pub hear: bool,
    #[serde(default)]
    pub language: String,
    /// Each line stays up until the next begins (lyrics, recitation).
    #[serde(default)]
    pub hold_lines: bool,
    /// The AI mark of a copied voice, as it came from reading.
    #[serde(default)]
    pub mark: Option<AiMade>,
    /// The audio track's name: "Voice-over" or "Audio".
    #[serde(default = "voice_track")]
    pub track: String,
}

fn voice_track() -> String {
    "Voice-over".into()
}

/// A box in parts of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoxSpec {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// A moving waveform of a sound file, in a box on a track on top.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveSpec {
    pub audio: String,
    pub start: f64,
    pub seconds: f64,
    #[serde(rename = "box")]
    pub area: BoxSpec,
    pub colour: String,
    pub back: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// After everything on the main track (a new video).
    #[default]
    End,
    /// On a track on top, from `at`: the sound below keeps playing.
    Overlay,
    /// Instead of `at`..`until` on the main track.
    Replace,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    #[serde(default)]
    pub mode: Mode,
    #[serde(default)]
    pub at: f64,
    #[serde(default)]
    pub until: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    #[serde(default)]
    pub place: Place,
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub titles: Vec<TitleSpec>,
    #[serde(default)]
    pub audio: Vec<AudioSpec>,
    #[serde(default)]
    pub waves: Vec<WaveSpec>,
    /// A caption style for the words (a new video only).
    #[serde(default)]
    pub captions: Option<CaptionStyle>,
    /// Moving icons on the scenes (they become ordinary stickers).
    #[serde(default)]
    pub stickers: Vec<StickerSpec>,
}

/// A built-in line icon on the scenes, `start` seconds after the plan's
/// start, in parts of the frame (its middle) and of the frame's shorter side.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StickerSpec {
    pub icon: String,
    #[serde(default)]
    pub colour: Option<String>,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub start: f64,
    pub seconds: f64,
    #[serde(default)]
    pub animate: Option<qassa_timeline::Animate>,
}

// ---- Pictures ----

pub fn hex(s: &str) -> [u8; 3] {
    let s = s.trim().trim_start_matches('#');
    let byte = |i: usize| s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0);
    if s.len() == 6 {
        [byte(0), byte(2), byte(4)]
    } else {
        [0, 0, 0]
    }
}

fn blank(w: u32, h: u32) -> RgbaFrame {
    RgbaFrame { width: w, height: h, data: vec![255; (w * h * 4) as usize], time: Time::ZERO }
}

/// A top-to-bottom fade from `top` to `bottom`, `w` by `h`.
pub fn fade(w: u32, h: u32, top: [u8; 3], bottom: [u8; 3]) -> RgbaFrame {
    let mut f = blank(w, h);
    for y in 0..h {
        let k = y as f32 / h.max(2).saturating_sub(1) as f32;
        let px = [0, 1, 2].map(|i| (top[i] as f32 + (bottom[i] as f32 - top[i] as f32) * k).round() as u8);
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            f.data[i..i + 3].copy_from_slice(&px);
        }
    }
    f
}

/// Bilinear resize to exactly `w` by `h`.
pub fn resize(src: &RgbaFrame, w: u32, h: u32) -> RgbaFrame {
    let mut out = blank(w, h);
    if src.width == 0 || src.height == 0 {
        return out;
    }
    let (sx, sy) = (src.width as f32 / w as f32, src.height as f32 / h as f32);
    for y in 0..h {
        let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (src.height - 1) as f32);
        let (y0, ty) = (fy.floor() as u32, fy.fract());
        let y1 = (y0 + 1).min(src.height - 1);
        for x in 0..w {
            let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (src.width - 1) as f32);
            let (x0, tx) = (fx.floor() as u32, fx.fract());
            let x1 = (x0 + 1).min(src.width - 1);
            let at = |xx: u32, yy: u32, c: usize| src.data[((yy * src.width + xx) * 4) as usize + c] as f32;
            let o = ((y * w + x) * 4) as usize;
            for c in 0..4 {
                let top = at(x0, y0, c) * (1.0 - tx) + at(x1, y0, c) * tx;
                let bottom = at(x0, y1, c) * (1.0 - tx) + at(x1, y1, c) * tx;
                out.data[o + c] = (top * (1.0 - ty) + bottom * ty).round() as u8;
            }
        }
    }
    out
}

/// A box blur of radius `r`, across then down, three times (close to a Gaussian).
pub fn blur(f: &mut RgbaFrame, r: u32) {
    let (w, h) = (f.width as i64, f.height as i64);
    let r = r as i64;
    for _ in 0..3 {
        for pass in 0..2 {
            let src = f.data.clone();
            let (outer, inner) = if pass == 0 { (h, w) } else { (w, h) };
            for o in 0..outer {
                for i in 0..inner {
                    let mut sum = [0u32; 3];
                    let mut n = 0;
                    for d in -r..=r {
                        let j = (i + d).clamp(0, inner - 1);
                        let (x, y) = if pass == 0 { (j, o) } else { (o, j) };
                        let p = ((y * w + x) * 4) as usize;
                        for c in 0..3 {
                            sum[c] += src[p + c] as u32;
                        }
                        n += 1;
                    }
                    let (x, y) = if pass == 0 { (i, o) } else { (o, i) };
                    let p = ((y * w + x) * 4) as usize;
                    for c in 0..3 {
                        f.data[p + c] = (sum[c] / n) as u8;
                    }
                }
            }
        }
    }
}

fn dim(f: &mut RgbaFrame, by: f32) {
    for px in f.data.as_chunks_mut::<4>().0.iter_mut() {
        for c in px.iter_mut().take(3) {
            *c = (*c as f32 * by).round() as u8;
        }
    }
}

/// Lays `src` over `dst` with its top-left corner at (`x`, `y`).
fn paste(dst: &mut RgbaFrame, src: &RgbaFrame, x: i64, y: i64) {
    for sy in 0..src.height as i64 {
        let dy = y + sy;
        if dy < 0 || dy >= dst.height as i64 {
            continue;
        }
        for sx in 0..src.width as i64 {
            let dx = x + sx;
            if dx < 0 || dx >= dst.width as i64 {
                continue;
            }
            let s = ((sy * src.width as i64 + sx) * 4) as usize;
            let d = ((dy * dst.width as i64 + dx) * 4) as usize;
            let a = src.data[s + 3] as f32 / 255.0;
            for c in 0..3 {
                dst.data[d + c] = (dst.data[d + c] as f32 * (1.0 - a) + src.data[s + c] as f32 * a).round() as u8;
            }
        }
    }
}

/// The size a `pw` by `ph` picture takes when its larger side is `size` of
/// the frame's shorter side, kept inside the frame.
pub fn framed_size(pw: u32, ph: u32, w: u32, h: u32, size: f32) -> (u32, u32) {
    let most = (w.min(h) as f32 * size.clamp(0.1, 1.0)).max(2.0);
    let scale = (most / pw.max(ph).max(1) as f32).min(w as f32 / pw.max(1) as f32).min(h as f32 / ph.max(1) as f32);
    (((pw as f32 * scale).round() as u32).max(2), ((ph as f32 * scale).round() as u32).max(2))
}

fn open(path: &str) -> Result<VideoDecoder, String> {
    VideoDecoder::open(path).map_err(|_| code("photo"))
}

/// The photo at `path` filling `w` by `h`, looking at `focus`.
fn covered(path: &str, w: u32, h: u32, focus: (f32, f32)) -> Result<RgbaFrame, String> {
    let frame = open(path)?.frame_covering(Time::ZERO, w, h).map_err(|e| e.to_string())?;
    let (_, _, x, y) = qassa_timeline::cover_crop(frame.width, frame.height, w, h, focus);
    let mut out = blank(w, h);
    paste(&mut out, &frame, -(x as i64), -(y as i64));
    Ok(out)
}

/// The photo blurred over the whole frame (worked on small, then enlarged).
fn blurred(path: &str, w: u32, h: u32) -> Result<RgbaFrame, String> {
    let (sw, sh) = ((w / 12).max(8), (h / 12).max(8));
    let mut small = covered(path, sw, sh, (0.5, 0.5))?;
    blur(&mut small, 2);
    let mut out = resize(&small, w, h);
    dim(&mut out, 0.62);
    Ok(out)
}

/// The whole photo, `size` of the frame, its middle at `y`, over `back`.
fn whole_on(path: &str, mut back: RgbaFrame, size: f32, y: f32) -> Result<RgbaFrame, String> {
    let info = qassa_media::probe(path).map_err(|_| code("photo"))?;
    let (pw, ph) = (info.width.max(1), info.height.max(1));
    let (w, h) = (back.width, back.height);
    let (fw, fh) = framed_size(pw, ph, w, h, size);
    let photo = open(path)?.frame_covering(Time::ZERO, fw, fh).map_err(|e| e.to_string())?;
    let photo = if (photo.width, photo.height) == (fw, fh) { photo } else { resize(&photo, fw, fh) };
    let top = ((y.clamp(0.0, 1.0) * h as f32) - fh as f32 / 2.0).round().clamp(0.0, (h - fh.min(h)) as f32) as i64;
    paste(&mut back, &photo, (w as i64 - fw as i64) / 2, top);
    Ok(back)
}

/// A scene's background as a picture `w` by `h`.
pub fn draw(bg: &Background, focus: Option<[f32; 2]>, w: u32, h: u32) -> Result<RgbaFrame, String> {
    let (w, h) = (w.max(2), h.max(2));
    match bg {
        Background::Gradient { top, bottom } => Ok(fade(w, h, hex(top), hex(bottom))),
        Background::Photo { path } => covered(path, w, h, focus.map_or((0.5, 0.5), |f| (f[0], f[1]))),
        Background::Blur { path } => blurred(path, w, h),
        Background::Framed { path, top, bottom, size, y } => whole_on(path, fade(w, h, hex(top), hex(bottom)), *size, *y),
        Background::Art { path, size, y } => whole_on(path, blurred(path, w, h)?, *size, *y),
    }
}

/// The peaks (0 to 255, `per_second` a second) from `from` to `to` seconds
/// drawn as bars, `h` high, starting `pad` pixels in; `rate` pixels per second.
/// The padding shows the sound just before and after (silent only before
/// the file starts and after it ends), and the bars sit on a grid fixed in
/// time, so strips cut from one sound join without a jump.
pub fn wave_strip(peaks: &[u8], per_second: u32, (from, to): (f64, f64), h: u32, pad: u32, rate: f64, (colour, back): ([u8; 3], [u8; 3])) -> RgbaFrame {
    let w = (pad as f64 * 2.0 + rate * (to - from)).ceil().max(2.0) as u32;
    let mut f = fade(w, h, back, back);
    let (bar, gap) = (3u32, 2u32);
    if rate <= 0.0 || per_second == 0 {
        return f;
    }
    let step = (bar + gap) as f64 / rate;
    let length = peaks.len() as f64 / per_second as f64;
    let first = ((from - pad as f64 / rate) / step).floor().max(0.0) as i64;
    let last = ((to + pad as f64 / rate) / step).ceil() as i64;
    for k in first..=last {
        let t0 = k as f64 * step;
        if t0 >= length {
            break;
        }
        let x = (pad as f64 + (t0 - from) * rate).round() as i64;
        if x < 0 || x + bar as i64 > w as i64 {
            continue;
        }
        let i0 = (t0 * per_second as f64) as usize;
        let i1 = (((t0 + step) * per_second as f64).ceil() as usize).max(i0 + 1).min(peaks.len());
        let peak = peaks.get(i0..i1).and_then(|p| p.iter().max().copied()).unwrap_or(0) as f32 / 255.0;
        let tall = (((peak.sqrt() * 0.86 + 0.06) * h as f32).round() as u32).min(h);
        let top = (h - tall) / 2;
        for yy in top..top + tall {
            for xx in x as u32..x as u32 + bar {
                let i = ((yy * w + xx) * 4) as usize;
                f.data[i..i + 3].copy_from_slice(&colour);
            }
        }
    }
    f
}

/// Focus keys that slide a strip `strip_w` wide through a box `view` wide
/// over `seconds`, at `rate` pixels a second: the moment heard stays in the
/// middle of the box.
pub fn wave_focus(strip_w: u32, view: u32, rate: f64, seconds: f64) -> Framing {
    let s = strip_w.max(1) as f32;
    let a = view as f32 / 2.0 / s;
    let b = (view as f64 / 2.0 + rate * seconds) as f32 / s;
    Framing {
        keys: vec![FocusKey { at: Time::ZERO, x: a.clamp(0.0, 1.0), y: 0.5 }, FocusKey { at: Time::from_seconds(seconds), x: b.clamp(0.0, 1.0), y: 0.5 }],
    }
}

// ---- Words ----

/// A line's words as captions show them: a mark standing alone (a "؟",
/// a pause mark "ۚ", a "—") sticks to the word before, or to the word after
/// when it opens the line ("۞"). Counts as the script matching does.
pub fn line_words(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut opening = String::new();
    for w in line.split_whitespace() {
        if !normalize(w).is_empty() {
            out.push(if opening.is_empty() { w.to_owned() } else { format!("{} {w}", std::mem::take(&mut opening)) });
        } else if let Some(last) = out.last_mut() {
            last.push(' ');
            last.push_str(w);
        } else {
            if !opening.is_empty() {
                opening.push(' ');
            }
            opening.push_str(w);
        }
    }
    out
}

/// The last word of each line lasts until the next line's first word
/// starts (and a moment longer), so captions show one whole line at a time.
/// `lines` must give exactly `words`' words, else nothing changes.
pub fn hold_lines(words: &mut [Word], lines: &[String]) {
    let counts: Vec<usize> = lines.iter().map(|l| line_words(l).len()).filter(|n| *n > 0).collect();
    if counts.iter().sum::<usize>() != words.len() {
        return;
    }
    let mut at = 0;
    for n in counts.iter().take(counts.len().saturating_sub(1)) {
        at += n;
        let next = words[at].start;
        let last = &mut words[at - 1];
        last.end = last.end.max(next + Time(1));
    }
}

/// `texts` spread from `a` to `b` by length.
fn spread(texts: &[String], a: Time, b: Time) -> Vec<Word> {
    let b = b.max(a + Time(texts.len().max(1) as i64));
    let weights: Vec<i64> = texts.iter().map(|t| t.chars().count() as i64 + 1).collect();
    let total: i64 = weights.iter().sum::<i64>().max(1);
    let span = (b - a).0;
    let mut used = 0;
    texts
        .iter()
        .zip(&weights)
        .map(|(t, w)| {
            let start = a + Time((span as i128 * used as i128 / total as i128) as i64);
            used += w;
            Word::new(t.clone(), start, a + Time((span as i128 * used as i128 / total as i128) as i64))
        })
        .collect()
}

/// The words of a sound file: its lines (known exactly: typed, or read
/// aloud from them) on the timing heard when every line was heard clearly,
/// else spread over each line's part of the sound by length; or what was
/// heard when there are no lines. Marks stay as typed.
pub fn words_for(lines: &[String], heard: &[Word], length: Time, hold: bool) -> Vec<Word> {
    let lines: Vec<String> = lines.iter().map(|l| l.trim().to_owned()).filter(|l| !line_words(l).is_empty()).collect();
    if lines.is_empty() {
        return heard.to_vec();
    }
    let typed: Vec<String> = lines.iter().flat_map(|l| line_words(l)).collect();
    let (script_lines, script) = script_words(&lines.join("\n"));
    let pairs = align(&script, heard);
    let reports = line_reports(&script_lines, &script, heard, &pairs, length);
    let clear = !heard.is_empty() && reports.iter().all(|r| r.status == LineStatus::Good);
    let mut words = if clear {
        let mut words = script_true_words(&script, heard, &pairs);
        if typed.len() == script.len() {
            // Each script word as typed, an opening mark included.
            let mut i = 0;
            for p in &pairs {
                match *p {
                    Pair::Said { s, .. } => {
                        if words[i].text == script[s].text {
                            words[i].text = typed[s].clone();
                        }
                        i += 1;
                    }
                    Pair::Extra { .. } => i += 1,
                    Pair::Missed { .. } => {}
                }
            }
        }
        words
    } else {
        let parts = split_take(&lines, heard, length);
        lines.iter().zip(&parts).flat_map(|(text, (a, b))| spread(&line_words(text), *a, *b)).collect()
    };
    if hold {
        hold_lines(&mut words, &lines);
    }
    words
}

// ---- Placing ----

/// The main track: the bottom video track (tracks on top, waveforms and
/// cut-out photos are all above it).
fn main_track(tl: &qassa_timeline::Timeline) -> Option<&Track> {
    tl.tracks.iter().rev().find(|t| t.kind == TrackKind::Video)
}

/// A track of `kind` named `name…` free from `a` to `b`, or a new one (its
/// op pushed): on top of everything for video, below for audio.
fn free_track(
    engine: &mut Engine,
    tl: &qassa_timeline::Timeline,
    ops: &mut Vec<Op>,
    made: &mut Vec<Track>,
    (kind, name): (TrackKind, &str),
    (a, b): (Time, Time),
) -> Id {
    let free = |t: &Track| t.kind == kind && t.name.starts_with(name) && !t.locked && t.clips.iter().all(|c| c.end() <= a || c.start >= b);
    if let Some(t) = made.iter().find(|t| free(t)).or_else(|| tl.tracks.iter().find(|t| free(t))) {
        return t.id.clone();
    }
    let count = tl.tracks.iter().chain(made.iter()).filter(|t| t.name.starts_with(name)).count();
    let mut t = Track::new(engine.new_id("track"), kind);
    t.name = if count == 0 { name.into() } else { format!("{name} {}", count + 1) };
    let index = if kind == TrackKind::Video { 0 } else { tl.tracks.len() + made.len() };
    ops.push(Op::AddTrack { index, track: t.clone() });
    made.push(t.clone());
    t.id
}

/// Takes `a`..`b` out of a track's clips: ones inside go, ones across are
/// cut short or split. Later clips stay where they are.
pub fn clear_ops(engine: &mut Engine, track: &Track, a: Time, b: Time) -> Vec<Op> {
    let mut ops = Vec::new();
    for c in &track.clips {
        let (s, e) = (c.start, c.end());
        if e <= a || s >= b {
            continue;
        }
        let keep_left = s < a;
        let keep_right = e > b;
        match (keep_left, keep_right) {
            (false, false) => ops.push(Op::RemoveClip { clip: c.id.clone() }),
            (true, false) => ops.push(Op::SetClipRange { clip: c.id.clone(), start: s, source_in: c.source_in, duration: a - s }),
            (false, true) => ops.push(Op::SetClipRange { clip: c.id.clone(), start: b, source_in: c.source_at(b), duration: e - b }),
            (true, true) => {
                ops.push(Op::SetClipRange { clip: c.id.clone(), start: s, source_in: c.source_in, duration: a - s });
                let mut right = c.clone();
                right.id = engine.new_id("clip");
                right.start = b;
                right.source_in = c.source_at(b);
                right.duration = e - b;
                right.transition = None;
                ops.push(Op::InsertClip { track: track.id.clone(), clip: right });
            }
        }
    }
    ops
}

fn motion_of(keys: &[Key]) -> Option<Motion> {
    if keys.is_empty() {
        return None;
    }
    let keys = keys
        .iter()
        .map(|k| MotionKey {
            scale: k.scale.clamp(0.1, 8.0),
            x: k.x,
            y: k.y,
            opacity: k.opacity.clamp(0.0, 1.0),
            ..MotionKey::at(Time::from_seconds(k.at.max(0.0)))
        })
        .collect();
    Some(Motion { keys })
}

/// Everything a plan needs from files, already read: one picture per scene,
/// one sound (with its words) per audio, and the waveform stills (with
/// their start and length in seconds, and their scrolling) per wave.
#[derive(Default)]
pub struct Ready {
    pub pictures: Vec<Asset>,
    /// Per scene, a photo to cut out, its box and the colour behind it.
    pub cutouts: Vec<Option<(Asset, Layout, String)>>,
    pub audio: Vec<(Asset, Option<Transcript>)>,
    pub waves: Vec<Vec<(Asset, f64, f64, Framing)>>,
    /// Per scene, a video in a box over its background: the file, its box,
    /// where it starts in the file (seconds) and its volume.
    pub clips: Vec<Option<(Asset, Layout, f64, f32)>>,
    /// Per scene, where its picture (or video) came from.
    pub credits: Vec<Option<Credit>>,
    /// Per scene, the AI mark of what it shows, when AI made it.
    pub made: Vec<Option<AiMade>>,
}

/// The edits that put `plan` on the timeline. Asset ids must be set.
pub fn plan_ops(engine: &mut Engine, plan: &Plan, ready: &Ready) -> Result<Vec<Op>, String> {
    if plan.scenes.is_empty() || ready.pictures.len() != plan.scenes.len() {
        return Err(code("empty"));
    }
    let tl = engine.timeline().clone();
    let mut ops: Vec<Op> = Vec::new();
    let mut made: Vec<Track> = Vec::new();
    let total: f64 = plan.scenes.iter().map(|s| s.seconds.max(0.1)).sum();
    let place = plan.place;
    let mut replace_end: Option<Time> = None;
    let (origin, track) = match place.mode {
        Mode::End => {
            let track = match main_track(&tl) {
                Some(t) => t.id.clone(),
                None => {
                    let mut t = Track::new(engine.new_id("track"), TrackKind::Video);
                    t.name = "Video 1".into();
                    // Below any track on top, above every sound.
                    let index = tl.tracks.iter().take_while(|t| t.kind == TrackKind::Video).count();
                    ops.push(Op::AddTrack { index, track: t.clone() });
                    made.push(t.clone());
                    t.id
                }
            };
            (main_track(&tl).map_or(Time::ZERO, Track::end), track)
        }
        Mode::Overlay => {
            let at = Time::from_seconds(place.at.max(0.0));
            (at, free_track(engine, &tl, &mut ops, &mut made, (TrackKind::Video, "On top"), (at, at + Time::from_seconds(total))))
        }
        Mode::Replace => {
            let main = main_track(&tl).ok_or_else(|| code("noMain"))?.clone();
            let (a, b) = (Time::from_seconds(place.at.max(0.0)), Time::from_seconds(place.until.max(place.at)));
            if b <= a {
                return Err(code("noStretch"));
            }
            // Scenes longer than the stretch (read aloud) take the time they need.
            let needed: Time = plan.scenes.iter().fold(Time::ZERO, |t, s| t + Time::from_seconds(s.seconds.max(0.1)));
            let b = b.max(a + needed);
            replace_end = Some(b);
            ops.extend(clear_ops(engine, &main, a, b));
            (a, main.id.clone())
        }
    };
    let off = |s: f64| origin + Time::from_seconds(s.max(0.0));
    // Pictures, one after another; the last fills a replaced stretch exactly.
    let mut added: Vec<Id> = Vec::new();
    let mut at = origin;
    let end = replace_end;
    for (i, (scene, picture)) in plan.scenes.iter().zip(&ready.pictures).enumerate() {
        if !added.contains(&picture.id) {
            ops.push(Op::AddAsset { asset: picture.clone() });
            added.push(picture.id.clone());
        }
        let mut length = Time::from_seconds(scene.seconds.max(0.1));
        if let (Some(e), true) = (end, i + 1 == plan.scenes.len()) {
            length = (e - at).max(Time(1));
        }
        let from = match (&scene.clip, picture.kind) {
            (Some(c), AssetKind::Video) if c.area.is_none() => Time::from_seconds(c.from.max(0.0)),
            _ => Time::ZERO,
        };
        // A video never runs past its own end: shorter than its scene, it
        // plays again from the start, so every later scene stays on time.
        let first = if picture.kind == AssetKind::Video && picture.duration > from { length.min(picture.duration - from) } else { length };
        let mut clip = Clip::new(engine.new_id("clip"), picture.id.clone(), at, from, first);
        if let Some(c) = scene.clip.as_ref().filter(|c| c.area.is_none()) {
            clip.volume = c.volume.clamp(0.0, 4.0);
        }
        clip.framing = Some(match (&scene.background, scene.focus) {
            (Background::Photo { .. }, Some(f)) => Framing { keys: vec![FocusKey { at: Time::ZERO, x: f[0].clamp(0.0, 1.0), y: f[1].clamp(0.0, 1.0) }] },
            _ => Framing::centre(),
        });
        clip.motion = motion_of(&scene.motion);
        if scene.fade && i > 0 {
            clip.transition = Some(Transition { kind: TransitionKind::Fade, duration: Time::from_seconds(FADE_SECONDS.min(scene.seconds / 3.0)) });
        }
        let volume = clip.volume;
        ops.push(Op::InsertClip { track: track.clone(), clip });
        let mut filled = first;
        while filled < length && picture.kind == AssetKind::Video && picture.duration > Time::ZERO {
            let piece = (length - filled).min(picture.duration);
            let mut again = Clip::new(engine.new_id("clip"), picture.id.clone(), at + filled, Time::ZERO, piece);
            again.volume = volume;
            again.framing = Some(Framing::centre());
            ops.push(Op::InsertClip { track: track.clone(), clip: again });
            filled = filled + piece;
        }
        at = at + length;
    }
    // Photos cut out, in their box over their scene.
    let mut at = origin;
    for (scene, cut) in plan.scenes.iter().zip(&ready.cutouts) {
        let length = Time::from_seconds(scene.seconds.max(0.1));
        if let Some((asset, layout, colour)) = cut {
            let on = free_track(engine, &tl, &mut ops, &mut made, (TrackKind::Video, "Product"), (at, at + length));
            ops.push(Op::AddAsset { asset: asset.clone() });
            let mut clip = Clip::new(engine.new_id("clip"), asset.id.clone(), at, Time::ZERO, length);
            clip.layout = Some(*layout);
            clip.backdrop = Some(qassa_timeline::Backdrop::Color { color: colour.clone() });
            ops.push(Op::InsertClip { track: on, clip });
        }
        at = at + length;
    }
    // Videos in their box over their scene (a framed screen recording).
    let mut at = origin;
    for (scene, inset) in plan.scenes.iter().zip(&ready.clips) {
        let length = Time::from_seconds(scene.seconds.max(0.1));
        if let Some((asset, layout, from, volume)) = inset {
            let on = free_track(engine, &tl, &mut ops, &mut made, (TrackKind::Video, "Screen"), (at, at + length));
            if !added.contains(&asset.id) {
                ops.push(Op::AddAsset { asset: asset.clone() });
                added.push(asset.id.clone());
            }
            let from = Time::from_seconds(from.max(0.0));
            // Never past the recording's own end (its length as heard can be a hair longer).
            let shown = if asset.duration > from { length.min(asset.duration - from) } else { length };
            let mut clip = Clip::new(engine.new_id("clip"), asset.id.clone(), at, from, shown);
            clip.layout = Some(*layout);
            clip.volume = volume.clamp(0.0, 4.0);
            ops.push(Op::InsertClip { track: on, clip });
        }
        at = at + length;
    }
    // Credits for what was found online, on the file that shows it.
    let mut credited: Vec<Id> = Vec::new();
    for (i, credit) in ready.credits.iter().enumerate() {
        let Some(credit) = credit else { continue };
        let asset = ready.clips.get(i).and_then(|c| c.as_ref().map(|c| c.0.id.clone())).or_else(|| ready.pictures.get(i).map(|p| p.id.clone()));
        if let Some(asset) = asset.filter(|a| !credited.contains(a)) {
            ops.push(Op::SetCredit { asset: asset.clone(), credit: Some(credit.clone()) });
            credited.push(asset);
        }
    }
    // AI marks on what AI made (a picture from words, a moved photo).
    let mut marked: Vec<Id> = Vec::new();
    for (i, mark) in ready.made.iter().enumerate() {
        let Some(mark) = mark else { continue };
        let asset = ready.clips.get(i).and_then(|c| c.as_ref().map(|c| c.0.id.clone())).or_else(|| ready.pictures.get(i).map(|p| p.id.clone()));
        if let Some(asset) = asset.filter(|a| !marked.contains(a)) {
            ops.push(Op::SetAiMade { asset: asset.clone(), mark: Some(mark.clone()) });
            marked.push(asset);
        }
    }
    // Waveforms, in their box on a track on top of the pictures.
    for (wave, strips) in plan.waves.iter().zip(&ready.waves) {
        let area = wave.area;
        for (asset, start, seconds, framing) in strips {
            let (a, b) = (off(*start), off(*start) + Time::from_seconds(*seconds));
            let on = free_track(engine, &tl, &mut ops, &mut made, (TrackKind::Video, "Waveform"), (a, b));
            ops.push(Op::AddAsset { asset: asset.clone() });
            let mut clip = Clip::new(engine.new_id("clip"), asset.id.clone(), a, Time::ZERO, b - a);
            clip.framing = Some(framing.clone());
            clip.layout = Some(Layout { x: area.x, y: area.y, w: area.w, h: area.h, round: 0.25, border: false });
            ops.push(Op::InsertClip { track: on, clip });
        }
    }
    // Sounds, each on a free track of its kind, with their words and marks.
    for (spec, (asset, words)) in plan.audio.iter().zip(&ready.audio) {
        let a = off(spec.start);
        let name = if spec.track == "Audio" { "Audio" } else { "Voice-over" };
        let on = free_track(engine, &tl, &mut ops, &mut made, (TrackKind::Audio, name), (a, a + asset.duration));
        ops.push(Op::AddAsset { asset: asset.clone() });
        ops.push(Op::InsertClip { track: on, clip: Clip::new(engine.new_id("clip"), asset.id.clone(), a, Time::ZERO, asset.duration) });
        if let Some(t) = words.as_ref().filter(|t| !t.words.is_empty()) {
            ops.push(Op::SetTranscript { asset: asset.id.clone(), transcript: Some(t.clone()) });
        }
        if let Some(mark) = &spec.mark {
            ops.push(Op::SetAiMade { asset: asset.id.clone(), mark: Some(mark.clone()) });
        }
    }
    if !plan.titles.is_empty() {
        let mut titles = tl.titles.clone();
        for t in &plan.titles {
            let text: String = t.text.trim().chars().take(200).collect();
            if text.is_empty() {
                continue;
            }
            titles.push(Title {
                id: engine.new_id("title"),
                text,
                start: off(t.start),
                duration: Time::from_seconds(t.seconds.max(0.3)),
                look: t.look,
                motion: t.motion,
                pin: Default::default(),
            });
        }
        titles.sort_by_key(|t| t.start);
        ops.push(Op::SetTitles { titles });
    }
    if !plan.stickers.is_empty() {
        let mut stickers = tl.stickers.clone();
        for spec in &plan.stickers {
            if !qassa_engine::stickers::icon_names().any(|n| n == spec.icon) {
                return Err(code("icon"));
            }
            let sticker = qassa_timeline::Sticker {
                id: engine.new_id("sticker"),
                emoji: format!("icon-{}", spec.icon),
                x: spec.x.clamp(0.0, 1.0),
                y: spec.y.clamp(0.0, 1.0),
                size: spec.size.clamp(0.05, 0.9),
                start: off(spec.start),
                duration: Time::from_seconds(spec.seconds.max(0.5)),
                animate: spec.animate,
                colour: spec.colour.clone(),
                pin: Default::default(),
            };
            sticker.validate().map_err(|_| code("icon"))?;
            stickers.push(sticker);
        }
        ops.push(Op::SetStickers { stickers });
    }
    if let Some(style) = &plan.captions {
        ops.push(Op::SetCaptionStyle { style: style.clone() });
    }
    Ok(ops)
}

// ---- Commands ----

/// A photo's shape and where its biggest face is, if any.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoFace {
    pub width: u32,
    pub height: u32,
    pub face: Option<[f32; 2]>,
}

/// Each photo's shape and biggest face, found on this computer (the face
/// model is built in; nothing is downloaded).
#[tauri::command(async)]
pub fn scene_faces(paths: Vec<String>) -> Vec<Option<PhotoFace>> {
    let mut finder = qassa_engine::faces::FaceFinder::new();
    paths
        .iter()
        .map(|p| {
            let frame = VideoDecoder::open(p).ok()?.frame_at(Time::ZERO, 480, 480).ok()?;
            let face = finder.biggest_face(&frame).map(|(x, y)| [x, y]);
            Some(PhotoFace { width: frame.width, height: frame.height, face })
        })
        .collect()
}

/// A small picture of a scene's background (width, height as u32 LE, then
/// RGBA), for the looks offered before anything is made.
#[tauri::command(async)]
pub fn scene_preview(background: Background, focus: Option<[f32; 2]>, width: u32, height: u32) -> Result<Response, String> {
    let f = draw(&background, focus, width.clamp(2, 640), height.clamp(2, 640))?;
    let mut out = Vec::with_capacity(8 + f.data.len());
    out.extend_from_slice(&f.width.to_le_bytes());
    out.extend_from_slice(&f.height.to_le_bytes());
    out.extend_from_slice(&f.data);
    Ok(Response::new(out))
}

fn still(dir: &Path, stamp: &str, n: usize, frame: &RgbaFrame) -> Result<PathBuf, String> {
    let path = dir.join(format!("scene-{stamp}-{n}.png"));
    std::fs::write(&path, qassa_engine::export_png(frame).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(path)
}

fn asset(path: &Path) -> Result<Asset, String> {
    qassa_media::asset_from_file("scene", path).map_err(|e| e.to_string())
}

/// A video's length and real size, read from the file (not its sound, which
/// a screen recording may not have).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VideoInfo {
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
}

fn video_info(path: &Path) -> Result<VideoInfo, String> {
    let info = qassa_media::probe(path).map_err(|_| code("video"))?;
    if info.kind != AssetKind::Video || info.width == 0 || info.height == 0 {
        return Err(code("video"));
    }
    Ok(VideoInfo { seconds: info.duration.as_seconds(), width: info.width, height: info.height })
}

/// A recording's length and size, for the screen scene.
#[tauri::command(async)]
pub fn scene_video(path: String) -> Result<VideoInfo, String> {
    video_info(Path::new(&path))
}

/// A new video to make the scenes in: its shape and name.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewVideo {
    pub format: String,
    pub name: String,
}

/// Gives each read file its id in `engine` and puts the plan on its
/// timeline, one undo step.
fn apply_plan(
    engine: &mut Engine,
    plan: &Plan,
    mut pictures: Vec<Asset>,
    mut cutouts: Vec<Option<(Asset, Layout, String)>>,
    mut audio: Vec<(Asset, Option<Transcript>)>,
    mut waves: Vec<Vec<(Asset, f64, f64, Framing)>>,
    mut clips: Vec<Option<(Asset, Layout, f64, f32)>>,
) -> Result<(), String> {
    let mut ids: Vec<(String, Id)> = Vec::new();
    for p in pictures.iter_mut() {
        // A still used by several scenes is one asset.
        p.id = match ids.iter().find(|(path, _)| *path == p.path) {
            Some((_, id)) => id.clone(),
            None => {
                let id = engine.new_id("asset");
                ids.push((p.path.clone(), id.clone()));
                id
            }
        };
    }
    for (a, ..) in cutouts.iter_mut().flatten() {
        a.id = engine.new_id("asset");
    }
    for (a, _) in audio.iter_mut() {
        a.id = engine.new_id("asset");
    }
    for (a, ..) in waves.iter_mut().flatten() {
        a.id = engine.new_id("asset");
    }
    for (a, ..) in clips.iter_mut().flatten() {
        // The same recording in several scenes is one asset.
        a.id = match ids.iter().find(|(path, _)| *path == a.path) {
            Some((_, id)) => id.clone(),
            None => {
                let id = engine.new_id("asset");
                ids.push((a.path.clone(), id.clone()));
                id
            }
        };
    }
    let credits = plan.scenes.iter().map(|s| s.credit.clone()).collect();
    let made = plan.scenes.iter().map(|s| s.made.clone()).collect();
    let ready = Ready { pictures, cutouts, audio, waves, clips, credits, made };
    let ops = plan_ops(engine, plan, &ready)?;
    // Anything the timeline refuses (an overlap) is said in plain words.
    engine.apply_ops(SCENES_LABEL, ops).map_err(|_| code("place"))?;
    Ok(())
}

/// Puts a plan on the open project's timeline, one undo step; or, given
/// `new_video`, makes that video with the plan in it and opens it. The
/// video is made only once everything is drawn and placed, so a failure
/// leaves no empty project behind.
#[tauri::command(async)]
pub fn scene_place(
    app: AppHandle,
    engine: Shared,
    player: tauri::State<crate::player::AudioPlayer>,
    plan: Plan,
    new_video: Option<NewVideo>,
) -> Result<Snapshot, String> {
    if plan.scenes.is_empty() {
        return Err(code("empty"));
    }
    let (w, h) = match &new_video {
        Some(v) => {
            let s = crate::projects::settings_for(&v.format)?;
            (s.width, s.height)
        }
        None => {
            let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
            let s = &engine.timeline().settings;
            (s.width, s.height)
        }
    };
    let dir = crate::basics::made_dir(&app, "stills")?;
    let stamp = crate::basics::stamp().to_string();
    let mut n = 0;
    // The slow part (drawing, listening) before the project is locked.
    let mut pictures: Vec<Asset> = Vec::new();
    let mut drawn: Vec<(Background, Option<[f32; 2]>, usize)> = Vec::new();
    let mut cutouts = Vec::new();
    for s in &plan.scenes {
        let cut = match (&s.background, s.cutout) {
            (Background::Framed { path, top, bottom, size, y }, true) => {
                let info = qassa_media::probe(path).map_err(|_| code("photo"))?;
                let (fw, fh) = framed_size(info.width.max(1), info.height.max(1), w, h, *size);
                let (bw, bh) = (fw as f32 / w as f32, fh as f32 / h as f32);
                let layout = Layout { x: (1.0 - bw) / 2.0, y: (y - bh / 2.0).clamp(0.0, 1.0 - bh), w: bw, h: bh, round: 0.0, border: false };
                cutouts.push(Some((asset(Path::new(path)).map_err(|_| code("photo"))?, layout, bottom.clone())));
                Some(Background::Gradient { top: top.clone(), bottom: bottom.clone() })
            }
            _ => {
                cutouts.push(None);
                None
            }
        };
        let full = s.clip.as_ref().filter(|c| c.area.is_none());
        let a = match (full, cut.as_ref().unwrap_or(&s.background)) {
            (Some(c), _) => {
                let a = asset(Path::new(&c.path)).map_err(|_| code("video"))?;
                if a.kind != AssetKind::Video {
                    return Err(code("video"));
                }
                a
            }
            (None, Background::Photo { path }) => asset(Path::new(path)).map_err(|_| code("photo"))?,
            (None, bg) => match drawn.iter().find(|(b, f, _)| b == bg && *f == s.focus) {
                Some((_, _, i)) => pictures[*i].clone(),
                None => {
                    n += 1;
                    let a = asset(&still(&dir, &stamp, n, &draw(bg, s.focus, w, h)?)?)?;
                    drawn.push((bg.clone(), s.focus, pictures.len()));
                    a
                }
            },
        };
        if a.kind == AssetKind::Audio {
            return Err(code("photo"));
        }
        pictures.push(a);
    }
    let mut clips = Vec::new();
    for s in &plan.scenes {
        clips.push(match s.clip.as_ref().and_then(|c| c.area.map(|b| (c, b))) {
            Some((c, b)) => {
                let a = asset(Path::new(&c.path)).map_err(|_| code("video"))?;
                if a.kind != AssetKind::Video {
                    return Err(code("video"));
                }
                let layout = Layout { x: b.x, y: b.y, w: b.w, h: b.h, round: c.round.clamp(0.0, 1.0), border: false };
                Some((a, layout, c.from, c.volume))
            }
            None => None,
        });
    }
    let mut audio = Vec::new();
    for spec in &plan.audio {
        let a = asset(Path::new(&spec.path)).map_err(|_| code("audio"))?;
        if !a.has_audio {
            return Err(code("audio"));
        }
        let heard = if spec.hear { crate::script::hear(&app, &spec.path, (!spec.language.is_empty()).then_some(spec.language.as_str())) } else { Vec::new() };
        let words = words_for(&spec.lines, &heard, a.duration, spec.hold_lines);
        let language = if spec.language.is_empty() { "en".to_owned() } else { spec.language.clone() };
        audio.push((a, (!words.is_empty()).then_some(Transcript { language, words })));
    }
    let mut waves = Vec::new();
    for wave in &plan.waves {
        let peaks = qassa_media::waveform_with(&wave.audio, Default::default(), WAVE_PER_SECOND).map_err(|_| code("audio"))?;
        let (bw, bh) = (((wave.area.w * w as f32).round() as u32).max(8), ((wave.area.h * h as f32).round() as u32).max(8));
        let rate = bw as f64 / WAVE_WINDOW;
        let mut strips = Vec::new();
        let mut from = 0.0;
        while from < wave.seconds - 0.05 {
            let to = (from + WAVE_CHUNK).min(wave.seconds);
            let strip = wave_strip(&peaks, WAVE_PER_SECOND, (from, to), bh, bw / 2, rate, (hex(&wave.colour), hex(&wave.back)));
            let framing = wave_focus(strip.width, bw, rate, to - from);
            n += 1;
            strips.push((asset(&still(&dir, &stamp, n, &strip)?)?, wave.start + from, to - from, framing));
            from = to;
        }
        waves.push(strips);
    }
    if let Some(v) = new_video {
        let mut made = crate::projects::create(&app, &v.format, &v.name, None)?;
        let path = made.path().map(Path::to_path_buf);
        let placed = apply_plan(&mut made, &plan, pictures, cutouts, audio, waves, clips).and_then(|_| match &path {
            Some(p) => made.save_as(p.clone()).map_err(|e| e.to_string()),
            None => Ok(()),
        });
        if let Err(e) = placed {
            if let Some(p) = path {
                let _ = std::fs::remove_file(p);
            }
            return Err(e);
        }
        player.stop();
        let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        *engine = made;
        return Ok(snapshot(&engine));
    }
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    apply_plan(&mut engine, &plan, pictures, cutouts, audio, waves, clips)?;
    Ok(snapshot(&engine))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(id: &str) -> Asset {
        Asset {
            id: Id::new(id),
            kind: AssetKind::Image,
            path: format!("/s/{id}.png"),
            duration: Time::ZERO,
            width: 1080,
            height: 1920,
            has_audio: false,
            audio: Default::default(),
        }
    }

    fn sound(id: &str, seconds: f64) -> Asset {
        Asset {
            id: Id::new(id),
            kind: AssetKind::Audio,
            path: format!("/v/{id}.wav"),
            duration: Time::from_seconds(seconds),
            width: 0,
            height: 0,
            has_audio: true,
            audio: Default::default(),
        }
    }

    fn scene(seconds: f64) -> Scene {
        Scene {
            seconds,
            background: Background::Gradient { top: "#000000".into(), bottom: "#ffffff".into() },
            focus: None,
            motion: vec![],
            fade: true,
            cutout: false,
            clip: None,
            credit: None,
            made: None,
        }
    }

    fn secs(t: Time) -> f64 {
        (t.as_seconds() * 1000.0).round() / 1000.0
    }

    #[test]
    fn colours_read_from_hex() {
        assert_eq!(hex("#ff7a45"), [255, 122, 69]);
        assert_eq!(hex("nonsense"), [0, 0, 0]);
        let f = fade(2, 5, [0, 0, 0], [200, 100, 0]);
        assert_eq!(&f.data[..4], &[0, 0, 0, 255]);
        assert_eq!(&f.data[f.data.len() - 4..], &[200, 100, 0, 255]);
    }

    #[test]
    fn a_framed_photo_keeps_its_shape_inside_the_frame() {
        assert_eq!(framed_size(1000, 1000, 1080, 1920, 0.8), (864, 864));
        // A wide photo in a tall frame never spills out sideways.
        let (w, h) = framed_size(4000, 1000, 1080, 1920, 1.0);
        assert!(w <= 1080 && (w as f32 / h as f32 - 4.0).abs() < 0.05);
    }

    #[test]
    fn blur_and_resize_keep_flat_colour_flat() {
        let mut f = fade(6, 6, [40, 80, 120], [40, 80, 120]);
        blur(&mut f, 2);
        assert_eq!(&f.data[..3], &[40, 80, 120]);
        let big = resize(&f, 13, 9);
        assert_eq!((big.width, big.height), (13, 9));
        assert_eq!(&big.data[..3], &[40, 80, 120]);
    }

    #[test]
    fn the_waveform_strip_scrolls_the_heard_moment_through_the_middle() {
        let peaks = vec![255u8; 50 * 10];
        let strip = wave_strip(&peaks, 50, (0.0, 10.0), 40, 60, 20.0, ([255, 255, 255], [0, 0, 0]));
        assert_eq!(strip.width, 120 + 200);
        // Padding is silent; the middle has bars.
        assert_eq!(&strip.data[(20 * strip.width as usize + 5) * 4..][..3], &[0, 0, 0]);
        assert_eq!(&strip.data[(20 * strip.width as usize + 61) * 4..][..3], &[255, 255, 255]);
        let f = wave_focus(strip.width, 120, 20.0, 10.0);
        let at = |t: f64| f.focus_at(Time::from_seconds(t)).0 * strip.width as f32;
        assert!((at(0.0) - 60.0).abs() < 0.5);
        assert!((at(10.0) - 260.0).abs() < 0.5);
        assert!((at(5.0) - 160.0).abs() < 0.5, "moves at an even pace");
    }

    #[test]
    fn held_lines_overlap_the_next_so_each_line_is_its_own_caption() {
        let mut words = vec![
            Word::new("بِسْمِ", Time::from_seconds(0.0), Time::from_seconds(0.5)),
            Word::new("اللَّهِ", Time::from_seconds(0.5), Time::from_seconds(1.0)),
            Word::new("الرَّحْمَٰنِ", Time::from_seconds(1.6), Time::from_seconds(2.4)),
        ];
        hold_lines(&mut words, &["بِسْمِ اللَّهِ".into(), "الرَّحْمَٰنِ".into()]);
        assert!(words[1].end > words[2].start);
        assert_eq!(words[0].text, "بِسْمِ", "marks kept");
        let pages = qassa_timeline::group_pages(
            words
                .iter()
                .enumerate()
                .map(|(i, w)| qassa_timeline::TimedWord { text: w.text.clone(), start: w.start, end: w.end, asset: Id::new("a"), index: i })
                .collect(),
            14,
        );
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].words.len(), 2);
    }

    #[test]
    fn lines_with_nothing_heard_are_spread_over_the_sound() {
        let words = words_for(&["one two".into(), "three".into()], &[], Time::from_seconds(3.0), false);
        assert_eq!(words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), vec!["one", "two", "three"]);
        assert!(words.windows(2).all(|p| p[0].start <= p[1].start));
        assert!(words.last().unwrap().end <= Time::from_seconds(3.0));
    }

    #[test]
    fn known_lines_keep_their_own_words_when_the_hearing_is_unsure() {
        let heard = vec![Word::new("word1", Time::ZERO, Time::from_seconds(0.5)), Word::new("word2", Time::from_seconds(0.5), Time::from_seconds(1.0))];
        let words = words_for(&["صوِّر قرب النافذة.".into()], &heard, Time::from_seconds(2.0), false);
        assert_eq!(words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), vec!["صوِّر", "قرب", "النافذة."]);
    }

    #[test]
    fn marks_standing_alone_stay_with_their_words_and_lines_still_hold() {
        assert_eq!(line_words("۞ بِسْمِ اللَّهِ ۚ الرَّحْمَٰنِ"), vec!["۞ بِسْمِ", "اللَّهِ ۚ", "الرَّحْمَٰنِ"]);
        assert_eq!(line_words("من ذا — ؟"), vec!["من", "ذا — ؟"]);
        let lines = vec!["۞ بِسْمِ اللَّهِ ۚ الرَّحْمَٰنِ".to_owned(), "من ذا ؟".to_owned()];
        let words = words_for(&lines, &[], Time::from_seconds(4.0), true);
        assert_eq!(words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), vec!["۞ بِسْمِ", "اللَّهِ ۚ", "الرَّحْمَٰنِ", "من", "ذا ؟"]);
        assert!(words[2].end > words[3].start, "the first line is held until the second starts");
        // Heard clearly: the heard timing, the typed words (the opening mark too).
        let heard: Vec<Word> = ["بسم", "الله", "الرحمن", "من", "ذا"]
            .iter()
            .enumerate()
            .map(|(i, w)| Word::new(*w, Time::from_seconds(i as f64 * 0.6), Time::from_seconds(i as f64 * 0.6 + 0.5)))
            .collect();
        let words = words_for(&lines, &heard, Time::from_seconds(4.0), true);
        assert_eq!(words[0].text, "۞ بِسْمِ");
        assert_eq!(words.len(), 5);
        assert!(words[2].end > words[3].start);
    }

    #[test]
    fn waveform_strips_join_without_a_jump() {
        let peaks: Vec<u8> = (0..50 * 130).map(|i| ((i * 37) % 251) as u8).collect();
        let (pad, rate, h) = (100u32, 200.0 / 6.0, 20u32);
        let colours = ([255, 255, 255], [0, 0, 0]);
        let a = wave_strip(&peaks, 50, (0.0, 60.0), h, pad, rate, colours);
        let b = wave_strip(&peaks, 50, (60.0, 120.0), h, pad, rate, colours);
        // The box at the end of one strip shows what the next shows at its start.
        let end = (rate * 60.0).round() as u32;
        let column = |f: &RgbaFrame, x: u32| (0..h).map(|y| f.data[((y * f.width + x) * 4) as usize]).collect::<Vec<_>>();
        for x in 0..pad * 2 {
            assert_eq!(column(&a, end + x), column(&b, x), "column {x}");
        }
        assert!((pad..pad * 2).any(|x| column(&b, x - pad).contains(&255)), "the padding shows sound before");
        // Before the file starts there is nothing.
        assert!((0..pad - 3).all(|x| !column(&a, x).contains(&255)));
    }

    #[test]
    fn a_new_video_gets_pictures_voice_words_and_titles_in_order() {
        let mut engine = Engine::default();
        let plan = Plan {
            scenes: vec![scene(2.0), scene(3.0)],
            titles: vec![TitleSpec { text: "Hello".into(), start: 2.0, seconds: 3.0, look: TitleLook::Banner, motion: TitleMotion::Pop }],
            audio: vec![AudioSpec {
                path: "/v/a.wav".into(),
                start: 0.0,
                lines: vec![],
                hear: false,
                language: "en".into(),
                hold_lines: false,
                mark: None,
                track: "Voice-over".into(),
            }],
            ..Default::default()
        };
        let words = Transcript { language: "en".into(), words: vec![Word::new("hi", Time::ZERO, Time::from_seconds(0.4))] };
        let ready = Ready {
            pictures: vec![image("p1"), image("p1")],
            cutouts: vec![None, None],
            audio: vec![(sound("v1", 4.0), Some(words))],
            waves: vec![],
            ..Default::default()
        };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks[0].name, "Video 1");
        assert_eq!(tl.tracks[0].clips.iter().map(|c| secs(c.start)).collect::<Vec<_>>(), vec![0.0, 2.0]);
        assert!(tl.tracks[0].clips[1].transition.is_some());
        assert_eq!(tl.assets.values().filter(|a| a.kind == AssetKind::Image).count(), 1, "one still for both");
        assert_eq!(tl.tracks[1].name, "Voice-over");
        assert_eq!(tl.transcripts.len(), 1);
        assert_eq!(secs(tl.titles[0].start), 2.0);
        assert!(engine.undo());
        assert!(engine.timeline().tracks.is_empty());
    }

    fn filmed() -> Engine {
        let mut engine = Engine::default();
        let mut t = Track::new("main", TrackKind::Video);
        t.name = "Video 1".into();
        let mut video = image("film");
        video.kind = AssetKind::Video;
        video.duration = Time::from_seconds(20.0);
        let ops = vec![
            Op::AddAsset { asset: video },
            Op::AddTrack { index: 0, track: t },
            Op::InsertClip { track: Id::new("main"), clip: Clip::new("c1", "film", Time::ZERO, Time::ZERO, Time::from_seconds(10.0)) },
        ];
        engine.apply_ops("Add", ops).unwrap();
        engine
    }

    #[test]
    fn b_roll_on_top_leaves_the_filmed_video_as_it_was() {
        let mut engine = filmed();
        let plan = Plan { place: Place { mode: Mode::Overlay, at: 3.0, until: 0.0 }, scenes: vec![scene(1.0), scene(1.5)], ..Default::default() };
        let ready = Ready { pictures: vec![image("a"), image("b")], cutouts: vec![None, None], audio: vec![], waves: vec![], ..Default::default() };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks[0].name, "On top");
        assert_eq!(tl.tracks[0].clips.iter().map(|c| secs(c.start)).collect::<Vec<_>>(), vec![3.0, 4.0]);
        assert_eq!(tl.tracks[1].clips.len(), 1);
        assert_eq!(secs(tl.tracks[1].clips[0].duration), 10.0);
    }

    #[test]
    fn b_roll_instead_takes_the_time_its_voice_needs() {
        let mut engine = filmed();
        // Read aloud, the scenes last 3 s; the stretch picked is 1 s.
        let plan = Plan { place: Place { mode: Mode::Replace, at: 2.0, until: 3.0 }, scenes: vec![scene(1.0), scene(2.0)], ..Default::default() };
        let ready = Ready { pictures: vec![image("a"), image("b")], cutouts: vec![None, None], audio: vec![], waves: vec![], ..Default::default() };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let spans: Vec<(f64, f64)> = engine.timeline().tracks[0].clips.iter().map(|c| (secs(c.start), secs(c.duration))).collect();
        assert_eq!(spans, vec![(0.0, 2.0), (2.0, 1.0), (3.0, 2.0), (5.0, 5.0)]);
    }

    #[test]
    fn the_main_track_is_the_bottom_one_whatever_is_on_top() {
        let mut engine = filmed();
        let mut wave = Track::new("wave", TrackKind::Video);
        wave.name = "Waveform".into();
        engine.apply_ops("Add", vec![Op::AddTrack { index: 0, track: wave }]).unwrap();
        let plan = Plan { place: Place { mode: Mode::Replace, at: 2.0, until: 4.0 }, scenes: vec![scene(2.0)], ..Default::default() };
        let ready = Ready { pictures: vec![image("a")], cutouts: vec![None], audio: vec![], waves: vec![], ..Default::default() };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert!(tl.tracks[0].clips.is_empty(), "nothing lands on the waveform track");
        assert_eq!(tl.tracks[1].clips.len(), 3);
        // At the end, too: after the filmed video, on its track.
        let plan = Plan { scenes: vec![scene(1.0)], ..Default::default() };
        let ready = Ready { pictures: vec![image("c")], cutouts: vec![None], audio: vec![], waves: vec![], ..Default::default() };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let main = &engine.timeline().tracks[1];
        assert_eq!(main.clips.len(), 4);
        assert_eq!(secs(main.clips[3].start), 10.0);
    }

    #[test]
    fn b_roll_instead_of_a_stretch_splits_the_clip_around_it() {
        let mut engine = filmed();
        let plan = Plan { place: Place { mode: Mode::Replace, at: 2.0, until: 5.0 }, scenes: vec![scene(1.0), scene(1.0)], ..Default::default() };
        let ready = Ready { pictures: vec![image("a"), image("b")], cutouts: vec![None, None], audio: vec![], waves: vec![], ..Default::default() };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let tl = engine.timeline();
        let spans: Vec<(f64, f64, f64)> = tl.tracks[0].clips.iter().map(|c| (secs(c.start), secs(c.duration), secs(c.source_in))).collect();
        assert_eq!(spans, vec![(0.0, 2.0, 0.0), (2.0, 1.0, 0.0), (3.0, 2.0, 0.0), (5.0, 5.0, 5.0)]);
    }

    fn video(id: &str, seconds: f64) -> Asset {
        Asset {
            kind: AssetKind::Video,
            path: format!("/r/{id}.webm"),
            duration: Time::from_seconds(seconds),
            width: 1920,
            height: 1080,
            has_audio: true,
            ..image(id)
        }
    }

    fn credit() -> Credit {
        Credit {
            source_url: "https://openverse.org/image/1".into(),
            author: "Maker".into(),
            licence: "CC BY 4.0".into(),
            site: "Openverse".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_screen_recording_goes_in_its_box_on_the_background_or_fills_the_frame() {
        let mut engine = Engine::new(qassa_timeline::Timeline::default());
        let framed = Scene {
            clip: Some(ClipSpec { path: "/r/rec.webm".into(), from: 0.0, area: Some(BoxSpec { x: 0.05, y: 0.3, w: 0.9, h: 0.3 }), round: 0.05, volume: 1.0 }),
            ..scene(8.02)
        };
        let full = Scene { clip: Some(ClipSpec { path: "/r/rec.webm".into(), from: 2.0, area: None, round: 0.0, volume: 0.0 }), ..scene(9.0) };
        let plan = Plan { scenes: vec![framed, full], ..Default::default() };
        let rec = video("rec", 8.0);
        let ready = Ready {
            pictures: vec![image("bg"), rec.clone()],
            cutouts: vec![None, None],
            clips: vec![Some((rec, Layout { x: 0.05, y: 0.3, w: 0.9, h: 0.3, round: 0.05, border: false }, 0.0, 1.0)), None],
            ..Default::default()
        };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let tl = engine.timeline();
        let screen = tl.tracks.iter().find(|t| t.name == "Screen").expect("a track for the framed recording");
        assert_eq!(screen.clips.len(), 1);
        assert!(screen.clips[0].layout.is_some());
        assert_eq!(secs(screen.clips[0].duration), 8.0, "a recording heard a hair longer than it is stops at its end");
        let main = tl.tracks.iter().rev().find(|t| t.kind == TrackKind::Video).unwrap();
        assert_eq!(main.clips.len(), 3);
        // The full one starts 2 s in, is silent, stops at the file's end, and
        // plays again from the start for the rest of its 9 s scene.
        assert_eq!(secs(main.clips[1].source_in), 2.0);
        assert_eq!(main.clips[1].volume, 0.0);
        assert_eq!(secs(main.clips[1].duration), 6.0);
        assert_eq!((secs(main.clips[2].start), secs(main.clips[2].source_in), secs(main.clips[2].duration)), (14.02, 0.0, 3.0));
        assert_eq!(main.clips[2].volume, 0.0);
        assert_eq!(tl.assets.len(), 2, "one recording, one background");
    }

    #[test]
    fn a_clip_shorter_than_its_scene_keeps_every_later_scene_on_time() {
        let mut engine = Engine::new(qassa_timeline::Timeline::default());
        let short = Scene { clip: Some(ClipSpec { path: "/s/wave.mp4".into(), from: 0.0, area: None, round: 0.0, volume: 0.0 }), ..scene(4.0) };
        let plan = Plan { scenes: vec![scene(3.0), short, scene(2.0)], ..Default::default() };
        let ready = Ready { pictures: vec![image("a"), video("wave", 1.5), image("c")], cutouts: vec![None, None, None], ..Default::default() };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let main = engine.timeline().tracks.iter().rev().find(|t| t.kind == TrackKind::Video).unwrap().clone();
        let spans: Vec<(String, f64, f64)> = main.clips.iter().map(|c| (c.asset.to_string(), secs(c.start), secs(c.duration))).collect();
        assert_eq!(
            spans,
            vec![("a".into(), 0.0, 3.0), ("wave".into(), 3.0, 1.5), ("wave".into(), 4.5, 1.5), ("wave".into(), 6.0, 1.0), ("c".into(), 7.0, 2.0),],
            "the 1.5 s clip fills its 4 s scene; the last scene starts at 7 s as planned"
        );
    }

    #[test]
    fn icons_on_scenes_become_stickers_in_one_undo_step() {
        let mut engine = Engine::new(qassa_timeline::Timeline::default());
        let icon = |name: &str| StickerSpec {
            icon: name.into(),
            colour: Some("#ff7a45".into()),
            x: 0.8,
            y: 0.15,
            size: 0.2,
            start: 1.0,
            seconds: 3.0,
            animate: Some(qassa_timeline::Animate::Draw),
        };
        let plan = Plan { scenes: vec![scene(2.0), scene(2.0)], stickers: vec![icon("heart")], ..Default::default() };
        let ready = Ready { pictures: vec![image("a"), image("b")], cutouts: vec![None, None], credits: vec![None, None], ..Default::default() };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let s = &engine.timeline().stickers;
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].emoji.as_str(), s[0].icon(), secs(s[0].start), secs(s[0].duration)), ("icon-heart", Some("heart"), 1.0, 3.0));
        assert_eq!(s[0].colour.as_deref(), Some("#ff7a45"));
        assert!(engine.undo());
        assert!(engine.timeline().stickers.is_empty(), "the icon undoes with its scenes");
        let bad = Plan { stickers: vec![icon("not-an-icon")], ..plan };
        assert_eq!(plan_ops(&mut engine, &bad, &ready).err().as_deref(), Some("scenes:icon"));
    }

    #[test]
    fn a_picture_found_online_keeps_its_credit() {
        let mut engine = Engine::new(qassa_timeline::Timeline::default());
        let plan = Plan { scenes: vec![Scene { credit: Some(credit()), ..scene(2.0) }, scene(2.0)], ..Default::default() };
        let ready =
            Ready { pictures: vec![image("stock"), image("plain")], cutouts: vec![None, None], credits: vec![Some(credit()), None], ..Default::default() };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.credits.len(), 1);
        assert_eq!(tl.credits[&Id::new("stock")].licence, "CC BY 4.0");
        assert!(engine.undo());
        assert!(engine.timeline().credits.is_empty(), "the credit undoes with its scene");
    }

    #[test]
    fn a_picture_made_with_ai_keeps_its_mark_and_model() {
        let mut engine = Engine::new(qassa_timeline::Timeline::default());
        let mark = qassa_make::record::mark(qassa_make::Kind::Picture);
        let credit = qassa_make::record::credit(qassa_make::Kind::Picture);
        let plan = Plan { scenes: vec![Scene { credit: Some(credit.clone()), made: Some(mark.clone()), ..scene(2.0) }, scene(2.0)], ..Default::default() };
        let ready = Ready {
            pictures: vec![image("made"), image("plain")],
            cutouts: vec![None, None],
            credits: vec![Some(credit), None],
            made: vec![Some(mark.clone()), None],
            ..Default::default()
        };
        let ops = plan_ops(&mut engine, &plan, &ready).unwrap();
        engine.apply_ops(SCENES_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.ai_made.get(&Id::new("made")), Some(&mark));
        assert!(tl.credits[&Id::new("made")].title.contains("Z-Image-Turbo"));
        assert!(!tl.ai_made.contains_key(&Id::new("plain")));
        assert!(engine.undo());
        assert!(engine.timeline().ai_made.is_empty(), "the mark undoes with its scene");
    }
}
