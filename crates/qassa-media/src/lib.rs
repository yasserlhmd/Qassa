//! # qassa-media
//!
//! Reading media files with FFmpeg: [`probe`] describes a file, and
//! [`VideoDecoder`] returns the RGBA frame shown at any time, scaled for
//! preview. Sequential playback decodes forward; jumps seek to the nearest
//! keyframe first. [`AudioDecoder`] returns stereo samples the same way.

mod audio;
mod audio_out;
mod encode;
pub mod picture;

pub use audio::AudioDecoder;
pub use audio_out::AudioWriter;
pub use encode::{encoder_report, test_encode, EncoderReport, Mp4Writer, VideoEncoder, VideoQuality};
use ffmpeg_next as ff;
use qassa_timeline::{Asset, AssetKind, AudioSetup, Ears, Id, Rational, Time, TICKS_PER_SECOND};
use std::path::Path;
use std::sync::Once;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("ffmpeg: {0}")]
    Ffmpeg(#[from] ff::Error),
    #[error("{0} has no video or audio stream")]
    NoStreams(String),
    #[error("{0} has no video stream")]
    NoVideo(String),
    #[error("{0} has no audio stream")]
    NoAudio(String),
    #[error("could not decode any frame")]
    NoFrame,
}

pub type MediaResult<T> = Result<T, MediaError>;

pub(crate) fn init() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        ff::init().expect("FFmpeg initialises");
        ff::util::log::set_level(ff::util::log::Level::Error);
    });
}

/// What a media file contains.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaInfo {
    pub kind: AssetKind,
    pub duration: Time,
    pub width: u32,
    pub height: u32,
    pub fps: Option<Rational>,
    pub has_audio: bool,
    /// How many sound tracks the file has (OBS can record several).
    pub audio_tracks: u32,
    pub video_codec: Option<String>,
}

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif"];

pub fn probe(path: impl AsRef<Path>) -> MediaResult<MediaInfo> {
    init();
    let path = path.as_ref();
    let ictx = ff::format::input(path)?;
    let video = ictx.streams().best(ff::media::Type::Video);
    let audio = ictx.streams().best(ff::media::Type::Audio);
    let audio_tracks = ictx.streams().filter(|s| s.parameters().medium() == ff::media::Type::Audio).count() as u32;
    let is_image = path.extension().and_then(|e| e.to_str()).map(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())).unwrap_or(false);

    let (width, height, fps, video_codec) = match &video {
        Some(stream) => {
            let ctx = ff::codec::context::Context::from_parameters(stream.parameters())?;
            let dec = ctx.decoder().video()?;
            let rate = stream.avg_frame_rate();
            let fps = (rate.numerator() > 0 && rate.denominator() > 0).then(|| Rational::new(rate.numerator() as i64, rate.denominator() as i64));
            let codec = dec.codec().map(|c| c.name().to_owned());
            // Shown the way the phone was held.
            let (w, h) = match picture::rotation(stream) {
                90 | 270 => (dec.height(), dec.width()),
                _ => (dec.width(), dec.height()),
            };
            (w, h, fps, codec)
        }
        None => (0, 0, None, None),
    };

    let kind = match (&video, &audio, is_image) {
        (Some(_), _, true) => AssetKind::Image,
        (Some(_), _, false) => AssetKind::Video,
        (None, Some(_), _) => AssetKind::Audio,
        (None, None, _) => return Err(MediaError::NoStreams(path.display().to_string())),
    };
    let duration = if kind == AssetKind::Image || ictx.duration() <= 0 {
        Time::ZERO
    } else {
        Time((ictx.duration() as i128 * TICKS_PER_SECOND as i128 / ff::ffi::AV_TIME_BASE as i128) as i64)
    };
    Ok(MediaInfo { kind, duration, width, height, fps, has_audio: audio.is_some(), audio_tracks, video_codec })
}

/// Probes `path` and describes it as a timeline [`Asset`].
pub fn asset_from_file(id: impl Into<Id>, path: impl AsRef<Path>) -> MediaResult<Asset> {
    let info = probe(&path)?;
    Ok(Asset {
        id: id.into(),
        kind: info.kind,
        path: path.as_ref().to_string_lossy().into_owned(),
        duration: info.duration,
        width: info.width,
        height: info.height,
        has_audio: info.has_audio,
        audio: AudioSetup {
            tracks: if info.audio_tracks > 1 { info.audio_tracks } else { 0 },
            track: 0,
            ears: if info.has_audio { lonely_ear(&path).unwrap_or_default() } else { Ears::Both },
        },
    })
}

/// When a recording has sound on one side only (a microphone plugged into
/// one input), the side that has it, so it can play in both ears.
/// Listens to the first 30 seconds.
pub fn lonely_ear(path: impl AsRef<Path>) -> MediaResult<Ears> {
    const RATE: u32 = 8_000;
    let mut dec = AudioDecoder::open(path, RATE)?;
    let mut buf = vec![0.0f32; RATE as usize * 2];
    let (mut left, mut right, mut count) = (0.0f64, 0.0f64, 0usize);
    for second in 0..30 {
        if dec.at_end() {
            break;
        }
        dec.read(second * RATE as i64, &mut buf)?;
        for p in buf.chunks_exact(2) {
            left += (p[0] as f64).powi(2);
            right += (p[1] as f64).powi(2);
        }
        count += buf.len() / 2;
    }
    let (loud, quiet) = (left.max(right), left.min(right));
    // Some sound (above about -60 dB), and the other side 40 dB quieter.
    let heard = loud / count.max(1) as f64 > 1e-6;
    Ok(match () {
        _ if !heard || quiet > loud * 1e-4 => Ears::Both,
        _ if left > right => Ears::Left,
        _ => Ears::Right,
    })
}

/// A decoded picture, tightly packed RGBA (4 bytes per pixel, no padding).
#[derive(Clone, Debug)]
pub struct RgbaFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    /// When this frame starts, in source time.
    pub time: Time,
}

/// What a scaler was made for: source format and size, output size, and
/// the source's colours (matrix, full range, HDR curve).
type ScalerKey = (ff::format::Pixel, u32, u32, u32, u32, i32, bool, Option<picture::Hdr>);

struct Scaler {
    ctx: ff::software::scaling::Context,
    key: ScalerKey,
}

/// Decodes one video (or image) stream on demand.
pub struct VideoDecoder {
    input: ff::format::context::Input,
    decoder: ff::decoder::Video,
    stream_index: usize,
    time_base: ff::Rational,
    is_image: bool,
    /// Last frame shown, and a decoded frame that is still in the future.
    current: Option<(Time, ff::frame::Video)>,
    pending: Option<(Time, ff::frame::Video)>,
    eof: bool,
    /// The decoder has returned every frame after end of file.
    drained: bool,
    scaler: Option<Scaler>,
    /// Clockwise turn that shows the picture upright.
    rotation: u32,
}

// SAFETY: FFmpeg demuxer, decoder and swscale contexts are not tied to the
// thread that created them; they only must not be used from two threads at
// once, which `&mut self` on every method already guarantees.
unsafe impl Send for VideoDecoder {}

/// Seeking costs more than decoding forward up to about this far.
const FORWARD_DECODE_LIMIT: Time = Time(2 * TICKS_PER_SECOND);

impl VideoDecoder {
    pub fn open(path: impl AsRef<Path>) -> MediaResult<VideoDecoder> {
        init();
        let path = path.as_ref();
        let input = ff::format::input(path)?;
        let stream = input.streams().best(ff::media::Type::Video).ok_or_else(|| MediaError::NoVideo(path.display().to_string()))?;
        let stream_index = stream.index();
        let time_base = stream.time_base();
        let rotation = picture::rotation(&stream);
        let mut ctx = ff::codec::context::Context::from_parameters(stream.parameters())?;
        ctx.set_threading(ff::threading::Config { kind: ff::threading::Type::Frame, count: 0 });
        let decoder = ctx.decoder().video()?;
        let is_image = path.extension().and_then(|e| e.to_str()).map(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())).unwrap_or(false);
        Ok(VideoDecoder { input, decoder, stream_index, time_base, is_image, current: None, pending: None, eof: false, drained: false, scaler: None, rotation })
    }

    /// The picture's size as shown (turned upright).
    pub fn source_size(&self) -> (u32, u32) {
        self.upright(self.decoder.width(), self.decoder.height())
    }

    fn upright(&self, w: u32, h: u32) -> (u32, u32) {
        if self.rotation % 180 == 90 {
            (h, w)
        } else {
            (w, h)
        }
    }

    /// The frame visible at source time `t`, scaled to fit inside
    /// `max_w` x `max_h` with its aspect ratio kept.
    pub fn frame_at(&mut self, t: Time, max_w: u32, max_h: u32) -> MediaResult<RgbaFrame> {
        self.frame_sized(t, |fw, fh| fit(fw, fh, max_w, max_h))
    }

    /// The frame visible at source time `t`, scaled (up if needed) so it
    /// covers `w` x `h` with its aspect ratio kept; the caller crops it.
    pub fn frame_covering(&mut self, t: Time, w: u32, h: u32) -> MediaResult<RgbaFrame> {
        self.frame_sized(t, |fw, fh| cover(fw, fh, w, h))
    }

    /// The frame at `t`, scaled to the size `size` picks from the source size.
    pub fn frame_sized(&mut self, t: Time, size: impl Fn(u32, u32) -> (u32, u32)) -> MediaResult<RgbaFrame> {
        self.advance_to(t)?;
        let (time, frame) = self.current.as_ref().ok_or(MediaError::NoFrame)?;
        let time = *time;
        let (dw, dh) = self.upright(frame.width(), frame.height());
        let (w, h) = size(dw, dh);
        // Scaled as stored, turned upright after.
        let (sw, sh) = self.upright(w, h);
        let hdr = picture::hdr_of(frame.color_transfer_characteristic());
        let colorspace = picture::sws_colorspace(frame.color_space(), frame.height(), hdr.is_some());
        let full_range = frame.color_range() == ff::color::Range::JPEG;
        let key = (frame.format(), frame.width(), frame.height(), sw, sh, colorspace, full_range, hdr);
        if self.scaler.as_ref().map(|s| s.key) != Some(key) {
            // HDR keeps 16 bits a colour until it is brought down to SDR.
            let out = if hdr.is_some() { ff::format::Pixel::RGBA64LE } else { ff::format::Pixel::RGBA };
            let mut ctx =
                ff::software::scaling::Context::get(frame.format(), frame.width(), frame.height(), out, sw, sh, ff::software::scaling::Flags::BILINEAR)?;
            picture::set_colour(&mut ctx, colorspace, full_range);
            self.scaler = Some(Scaler { ctx, key });
        }
        let mut scaled = ff::frame::Video::empty();
        let frame = &self.current.as_ref().unwrap().1;
        self.scaler.as_mut().unwrap().ctx.run(frame, &mut scaled)?;
        let data = match hdr {
            Some(curve) => picture::tone_map(scaled.data(0), scaled.stride(0), sw, sh, curve),
            None => pack(&scaled, sw, sh),
        };
        let (data, w, h) = if self.rotation == 0 { (data, sw, sh) } else { picture::rotate(&data, sw, sh, self.rotation) };
        Ok(RgbaFrame { width: w, height: h, data, time })
    }

    fn advance_to(&mut self, t: Time) -> MediaResult<()> {
        if self.is_image {
            if self.current.is_none() {
                self.decode_next()?;
                self.current = self.pending.take();
            }
            return Ok(());
        }
        let can_go_forward = match &self.current {
            Some((ct, _)) => t >= *ct && t - *ct <= FORWARD_DECODE_LIMIT,
            None => false,
        };
        if !can_go_forward {
            self.seek(t)?;
        }
        loop {
            if self.pending.is_none() && !self.drained {
                self.decode_next()?;
            }
            match self.pending.take() {
                Some((pt, f)) if pt <= t || self.current.is_none() => self.current = Some((pt, f)),
                Some(p) => {
                    self.pending = Some(p);
                    return Ok(());
                }
                None => return Ok(()), // end of stream: keep showing the last frame
            }
        }
    }

    fn seek(&mut self, t: Time) -> MediaResult<()> {
        let us = (t.0 as i128 * ff::ffi::AV_TIME_BASE as i128 / TICKS_PER_SECOND as i128) as i64;
        // Seeking to a keyframe at or before `t`, then decoding forward.
        self.input.seek(us, ..us + 1)?;
        self.decoder.flush();
        self.current = None;
        self.pending = None;
        self.eof = false;
        self.drained = false;
        Ok(())
    }

    /// Decodes the next frame into `pending`, or sets `eof`.
    fn decode_next(&mut self) -> MediaResult<()> {
        loop {
            let mut frame = ff::frame::Video::empty();
            if self.decoder.receive_frame(&mut frame).is_ok() {
                let pts = frame.timestamp().or(frame.pts()).unwrap_or(0);
                let time = Time((pts as i128 * TICKS_PER_SECOND as i128 * self.time_base.numerator() as i128 / self.time_base.denominator() as i128) as i64);
                self.pending = Some((time, frame));
                return Ok(());
            }
            if self.eof {
                self.drained = true;
                return Ok(());
            }
            let mut packet = ff::Packet::empty();
            match packet.read(&mut self.input) {
                Ok(()) => {
                    if packet.stream() == self.stream_index {
                        self.decoder.send_packet(&packet)?;
                    }
                }
                Err(ff::Error::Eof) => {
                    self.decoder.send_eof()?;
                    self.eof = true;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
}

/// Largest size with the same aspect ratio as `w` x `h` that fits in the
/// box, rounded to even numbers.
/// The smallest even size with `w`:`h`'s shape that covers `min_w` x `min_h`.
pub fn cover(w: u32, h: u32, min_w: u32, min_h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (min_w.max(2), min_h.max(2));
    }
    let scale = (min_w as f64 / w as f64).max(min_h as f64 / h as f64);
    let even_up = |v: f64| (v.ceil() as u32).div_ceil(2) * 2;
    (even_up(w as f64 * scale).max(min_w), even_up(h as f64 * scale).max(min_h))
}

pub fn fit(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (2, 2);
    }
    let scale = (max_w as f64 / w as f64).min(max_h as f64 / h as f64).min(1.0);
    let even = |v: f64| ((v.round() as u32) / 2 * 2).max(2);
    (even(w as f64 * scale), even(h as f64 * scale))
}

fn pack(frame: &ff::frame::Video, w: u32, h: u32) -> Vec<u8> {
    let stride = frame.stride(0);
    let row = w as usize * 4;
    let src = frame.data(0);
    let mut out = Vec::with_capacity(row * h as usize);
    for y in 0..h as usize {
        out.extend_from_slice(&src[y * stride..y * stride + row]);
    }
    out
}

/// Small pictures of a video at the given source times (sorted ascending
/// works fastest), each `height` pixels tall. For an image, one picture.
pub fn thumbnails(path: impl AsRef<Path>, times: &[Time], height: u32) -> MediaResult<Vec<RgbaFrame>> {
    let mut dec = VideoDecoder::open(path)?;
    let (w, h) = dec.source_size();
    let width = ((w as f64 / h.max(1) as f64) * height as f64).round().max(2.0) as u32;
    if dec.is_image {
        return Ok(vec![dec.frame_at(Time::ZERO, width, height)?]);
    }
    times.iter().map(|&t| dec.frame_at(t, width, height)).collect()
}

/// Loudness outline of a file's audio: the peak level (0–255) of each
/// 1/`per_second` of a second, from the start of the file.
pub fn waveform(path: impl AsRef<Path>, per_second: u32) -> MediaResult<Vec<u8>> {
    waveform_with(path, AudioSetup::default(), per_second)
}

/// As [`waveform`], of the sound track `setup` picks.
pub fn waveform_with(path: impl AsRef<Path>, setup: AudioSetup, per_second: u32) -> MediaResult<Vec<u8>> {
    const RATE: u32 = 8_000;
    let mut dec = AudioDecoder::open_with(path, RATE, setup)?;
    let bucket = (RATE / per_second.max(1)) as usize;
    let mut buf = vec![0.0f32; bucket * 2 * 100];
    let mut out = Vec::new();
    let mut pos = 0i64;
    let mut silent_chunks = 0;
    // Read until the decoder only returns silence past the end of the file.
    loop {
        dec.read(pos, &mut buf)?;
        pos += (buf.len() / 2) as i64;
        let mut any = false;
        for chunk in buf.chunks(bucket * 2) {
            let peak = chunk.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            any |= peak > 0.0;
            out.push((peak.min(1.0) * 255.0).round() as u8);
        }
        if dec.at_end() {
            break;
        }
        silent_chunks = if any { 0 } else { silent_chunks + 1 };
        if silent_chunks > 600 {
            break; // ten minutes of nothing: give up rather than loop forever
        }
    }
    // Drop the silence read past the end.
    while out.last() == Some(&0) {
        out.pop();
    }
    Ok(out)
}
