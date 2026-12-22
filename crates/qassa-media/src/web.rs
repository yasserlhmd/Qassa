//! The browser's side of `qassa-media`, with the same names as the FFmpeg
//! side, so the engine compiles for WebAssembly unchanged. The browser has no FFmpeg: the page
//! decodes files with its own video and audio tools and hands the results
//! over here:
//!
//! - [`register`] describes a file (what a probe would have found);
//! - [`push_frame`] gives the picture of a file at a source time;
//! - [`push_audio`] gives a file's whole sound, decoded, as stereo samples.
//!
//! A frame asked for but not given yet is drawn black and noted in
//! [`take_wanted`], so the page fetches it and draws again. Writing files
//! (MP4, sound) is done by the page with WebCodecs, so the writers here
//! only say so.

use qassa_timeline::{Asset, AssetKind, AudioSetup, Ears, Id, Rational, Time, TICKS_PER_SECOND};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("browser: {0}")]
    Browser(String),
    #[error("{0} has no video or audio stream")]
    NoStreams(String),
    #[error("{0} has no video stream")]
    NoVideo(String),
    #[error("{0} has no audio stream")]
    NoAudio(String),
    #[error("could not decode any frame")]
    NoFrame,
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
}

pub type MediaResult<T> = Result<T, MediaError>;

/// What a media file contains.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaInfo {
    pub kind: AssetKind,
    pub duration: Time,
    pub width: u32,
    pub height: u32,
    pub fps: Option<Rational>,
    pub has_audio: bool,
    pub audio_tracks: u32,
    pub video_codec: Option<String>,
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

/// Pictures kept per file; the oldest given goes first.
const FRAMES_PER_FILE: usize = 24;

#[derive(Default)]
struct File {
    info: Option<MediaInfo>,
    frames: Vec<RgbaFrame>,
    /// Stereo samples and their rate.
    audio: Option<(u32, std::rc::Rc<Vec<f32>>)>,
    /// How close a given frame must be to count (half a frame).
    tolerance: i64,
    /// Keeps every picture given (a copy made to be checked).
    keeps_all: bool,
}

#[derive(Default)]
struct Store {
    files: HashMap<String, File>,
    wanted: Vec<(String, Time)>,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store::default());
}

fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Describes a file the page has opened (the page probed it).
pub fn register(path: &str, info: MediaInfo) {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        let file = s.files.entry(path.to_owned()).or_default();
        let fps = info.fps.map_or(30.0, |r| r.as_f64()).max(1.0);
        file.tolerance = (TICKS_PER_SECOND as f64 / fps / 2.0) as i64;
        file.info = Some(info);
    });
}

/// Forgets a file and everything given for it.
pub fn unregister(path: &str) {
    STORE.with(|s| s.borrow_mut().files.remove(path));
}

/// Where the copy of `path` made by [`open_copy`] is found.
pub fn copy_path(path: &str) -> String {
    format!("/check{path}")
}

/// Opens a second copy of a file, with its own pictures, all kept until
/// [`unregister`]. A check looks at far more pictures than a file normally
/// keeps, and must not push out the ones being shown.
pub fn open_copy(path: &str) -> bool {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(f) = s.files.get(path).filter(|f| f.info.is_some()) else { return false };
        let copy = File { info: f.info.clone(), frames: Vec::new(), audio: f.audio.clone(), tolerance: f.tolerance, keeps_all: true };
        s.files.insert(copy_path(path), copy);
        true
    })
}

/// Gives the picture of `path` at source time `time`.
pub fn push_frame(path: &str, time: Time, width: u32, height: u32, data: Vec<u8>) {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        let file = s.files.entry(path.to_owned()).or_default();
        file.frames.retain(|f| f.time != time);
        if !file.keeps_all && file.frames.len() >= FRAMES_PER_FILE {
            file.frames.remove(0);
        }
        file.frames.push(RgbaFrame { width, height, data, time });
    });
}

/// Gives a file's whole sound: interleaved stereo at `rate`.
pub fn push_audio(path: &str, rate: u32, samples: Vec<f32>) {
    STORE.with(|s| s.borrow_mut().files.entry(path.to_owned()).or_default().audio = Some((rate, std::rc::Rc::new(samples))));
}

/// Whether the page has opened `path` (the browser's "file exists").
pub fn is_registered(path: &str) -> bool {
    STORE.with(|s| s.borrow().files.get(path).is_some_and(|f| f.info.is_some()))
}

/// Whether the sound of `path` has been given.
pub fn has_audio_data(path: &str) -> bool {
    STORE.with(|s| s.borrow().files.get(path).is_some_and(|f| f.audio.is_some()))
}

/// The pictures asked for since the last call that were not there.
pub fn take_wanted() -> Vec<(String, Time)> {
    STORE.with(|s| std::mem::take(&mut s.borrow_mut().wanted))
}

fn info_of(path: &Path) -> MediaResult<MediaInfo> {
    STORE
        .with(|s| s.borrow().files.get(&key(path)).and_then(|f| f.info.clone()))
        .ok_or_else(|| MediaError::Browser(format!("{} is not open in this page", path.display())))
}

pub fn probe(path: impl AsRef<Path>) -> MediaResult<MediaInfo> {
    info_of(path.as_ref())
}

/// Describes `path` as a timeline [`Asset`].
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
        audio: AudioSetup { tracks: 0, track: 0, ears: Ears::Both },
    })
}

/// The browser mixes tracks itself: always both ears.
pub fn lonely_ear(_path: impl AsRef<Path>) -> MediaResult<Ears> {
    Ok(Ears::Both)
}

/// Pictures of a file, as given by the page.
pub struct VideoDecoder {
    path: String,
    width: u32,
    height: u32,
    is_image: bool,
}

impl VideoDecoder {
    pub fn open(path: impl AsRef<Path>) -> MediaResult<VideoDecoder> {
        let info = info_of(path.as_ref())?;
        if info.width == 0 {
            return Err(MediaError::NoVideo(path.as_ref().display().to_string()));
        }
        Ok(VideoDecoder { path: key(path.as_ref()), width: info.width, height: info.height, is_image: info.kind == AssetKind::Image })
    }

    pub fn open_with(path: impl AsRef<Path>, _hardware: bool) -> MediaResult<VideoDecoder> {
        VideoDecoder::open(path)
    }

    pub fn source_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn frame_at(&mut self, t: Time, max_w: u32, max_h: u32) -> MediaResult<RgbaFrame> {
        self.frame_sized(t, |fw, fh| fit(fw, fh, max_w, max_h))
    }

    pub fn frame_covering(&mut self, t: Time, w: u32, h: u32) -> MediaResult<RgbaFrame> {
        self.frame_sized(t, |fw, fh| cover(fw, fh, w, h))
    }

    /// The given picture nearest `t`, scaled. Black (and asked for) when
    /// none is close enough yet.
    pub fn frame_sized(&mut self, t: Time, size: impl Fn(u32, u32) -> (u32, u32)) -> MediaResult<RgbaFrame> {
        let t = if self.is_image { Time::ZERO } else { t };
        let (w, h) = size(self.width, self.height);
        let found = STORE.with(|s| {
            let mut s = s.borrow_mut();
            let file = s.files.get(&self.path)?;
            let tol = if self.is_image { i64::MAX } else { file.tolerance.max(1) };
            let best = file.frames.iter().min_by_key(|f| (f.time.0 - t.0).abs())?;
            let close = (best.time.0 - t.0).abs() <= tol;
            let out = scale(best, w, h);
            if !close {
                s.wanted.push((self.path.clone(), t));
            }
            Some(out)
        });
        match found {
            Some(mut f) => {
                f.time = t;
                Ok(f)
            }
            None => {
                STORE.with(|s| s.borrow_mut().wanted.push((self.path.clone(), t)));
                let mut data = vec![0u8; (w * h * 4) as usize];
                for px in data.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
                Ok(RgbaFrame { width: w, height: h, data, time: t })
            }
        }
    }
}

/// Bilinear scale of `f` to `w` x `h`.
fn scale(f: &RgbaFrame, w: u32, h: u32) -> RgbaFrame {
    if f.width == w && f.height == h {
        return f.clone();
    }
    let (sw, sh) = (f.width.max(1) as usize, f.height.max(1) as usize);
    let mut data = vec![0u8; (w * h * 4) as usize];
    let fx = sw as f32 / w.max(1) as f32;
    let fy = sh as f32 / h.max(1) as f32;
    for y in 0..h as usize {
        let sy = ((y as f32 + 0.5) * fy - 0.5).max(0.0);
        let y0 = (sy as usize).min(sh - 1);
        let y1 = (y0 + 1).min(sh - 1);
        let ty = sy - y0 as f32;
        for x in 0..w as usize {
            let sx = ((x as f32 + 0.5) * fx - 0.5).max(0.0);
            let x0 = (sx as usize).min(sw - 1);
            let x1 = (x0 + 1).min(sw - 1);
            let tx = sx - x0 as f32;
            let o = (y * w as usize + x) * 4;
            for c in 0..4 {
                let p = |xx: usize, yy: usize| f.data.get((yy * sw + xx) * 4 + c).copied().unwrap_or(0) as f32;
                let top = p(x0, y0) * (1.0 - tx) + p(x1, y0) * tx;
                let bot = p(x0, y1) * (1.0 - tx) + p(x1, y1) * tx;
                data[o + c] = (top * (1.0 - ty) + bot * ty).round() as u8;
            }
        }
    }
    RgbaFrame { width: w, height: h, data, time: f.time }
}

/// The smallest even size with `w`:`h`'s shape that covers `min_w` x `min_h`.
pub fn cover(w: u32, h: u32, min_w: u32, min_h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (min_w.max(2), min_h.max(2));
    }
    let scale = (min_w as f64 / w as f64).max(min_h as f64 / h as f64);
    let even_up = |v: f64| (v.ceil() as u32).div_ceil(2) * 2;
    (even_up(w as f64 * scale).max(min_w), even_up(h as f64 * scale).max(min_h))
}

/// Largest even size with `w`:`h`'s shape that fits in the box.
pub fn fit(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (2, 2);
    }
    let scale = (max_w as f64 / w as f64).min(max_h as f64 / h as f64).min(1.0);
    let even = |v: f64| ((v.round() as u32) / 2 * 2).max(2);
    (even(w as f64 * scale), even(h as f64 * scale))
}

/// A file's sound, as given by the page, resampled to the rate asked for.
pub struct AudioDecoder {
    rate: u32,
    source: Option<(u32, std::rc::Rc<Vec<f32>>)>,
    end: bool,
}

impl AudioDecoder {
    pub fn open(path: impl AsRef<Path>, rate: u32) -> MediaResult<AudioDecoder> {
        AudioDecoder::open_with(path, rate, AudioSetup::default())
    }

    pub fn for_asset(asset: &Asset, rate: u32) -> MediaResult<AudioDecoder> {
        AudioDecoder::open_with(&asset.path, rate, asset.audio)
    }

    /// Silence when the page has not given the sound (yet).
    pub fn open_with(path: impl AsRef<Path>, rate: u32, _setup: AudioSetup) -> MediaResult<AudioDecoder> {
        let source = STORE.with(|s| s.borrow().files.get(&key(path.as_ref())).and_then(|f| f.audio.clone()));
        Ok(AudioDecoder { rate, source, end: false })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn at_end(&self) -> bool {
        self.end
    }

    /// Fills `out` (interleaved stereo) from sample position `start`.
    pub fn read(&mut self, start: i64, out: &mut [f32]) -> MediaResult<()> {
        out.fill(0.0);
        let Some((src_rate, samples)) = &self.source else {
            self.end = true;
            return Ok(());
        };
        let frames = samples.len() / 2;
        let ratio = *src_rate as f64 / self.rate.max(1) as f64;
        for (i, o) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let pos = (start + i as i64) as f64 * ratio;
            if pos < 0.0 {
                continue;
            }
            let i0 = pos as usize;
            if i0 >= frames {
                self.end = true;
                break;
            }
            let i1 = (i0 + 1).min(frames - 1);
            let t = (pos - i0 as f64) as f32;
            o[0] = samples[i0 * 2] * (1.0 - t) + samples[i1 * 2] * t;
            o[1] = samples[i0 * 2 + 1] * (1.0 - t) + samples[i1 * 2 + 1] * t;
        }
        let end_pos = ((start + (out.len() / 2) as i64) as f64 * ratio) as usize;
        self.end |= end_pos >= frames;
        Ok(())
    }
}

/// Small pictures of a file at the given source times.
pub fn thumbnails(path: impl AsRef<Path>, times: &[Time], height: u32) -> MediaResult<Vec<RgbaFrame>> {
    let mut dec = VideoDecoder::open(path)?;
    let (w, h) = dec.source_size();
    let width = ((w as f64 / h.max(1) as f64) * height as f64).round().max(2.0) as u32;
    if dec.is_image {
        return Ok(vec![dec.frame_at(Time::ZERO, width, height)?]);
    }
    times.iter().map(|&t| dec.frame_at(t, width, height)).collect()
}

pub fn waveform(path: impl AsRef<Path>, per_second: u32) -> MediaResult<Vec<u8>> {
    waveform_with(path, AudioSetup::default(), per_second)
}

/// Peak level (0-255) of each 1/`per_second` of a second.
pub fn waveform_with(path: impl AsRef<Path>, _setup: AudioSetup, per_second: u32) -> MediaResult<Vec<u8>> {
    let source = STORE.with(|s| s.borrow().files.get(&key(path.as_ref())).and_then(|f| f.audio.clone()));
    let Some((rate, samples)) = source else { return Ok(Vec::new()) };
    let bucket = (rate / per_second.max(1)).max(1) as usize * 2;
    Ok(samples.chunks(bucket).map(|c| (c.iter().fold(0.0f32, |m, s| m.max(s.abs())).min(1.0) * 255.0).round() as u8).collect())
}

pub fn hw_decode_allowed() -> bool {
    false
}
pub fn disable_hw_decode() {}
pub fn enable_hw_decode() {}

/// Graphics card decoding: the browser chooses by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HwDecode {
    Browser,
}
impl HwDecode {
    pub fn name(self) -> &'static str {
        "browser"
    }
    pub fn candidates() -> &'static [HwDecode] {
        &[]
    }
}

/// Quality and speed of the encode (the page's WebCodecs encoder reads
/// the bit rate).
#[derive(Clone, Copy, Debug)]
pub struct VideoQuality {
    pub crf: u8,
    pub preset: &'static str,
    pub bitrate: Option<u64>,
    pub hardware: bool,
    pub keyframe_every: Option<u32>,
    pub audio_bitrate: Option<u32>,
}

impl Default for VideoQuality {
    fn default() -> VideoQuality {
        VideoQuality { crf: 20, preset: "veryfast", bitrate: None, hardware: true, keyframe_every: None, audio_bitrate: None }
    }
}

impl VideoQuality {
    pub fn bits_per_second(&self, width: u32, height: u32, fps: f64) -> u64 {
        self.bitrate.unwrap_or_else(|| {
            let bpp = 0.13 * 2f64.powf((20.0 - self.crf as f64) / 6.0);
            (bpp * width as f64 * height as f64 * fps).round().max(200_000.0) as u64
        })
    }
}

/// Which encoder writes the picture: in the browser, always the browser's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoEncoder {
    X264,
    Nvenc,
    Qsv,
    Amf,
    Vaapi,
    VideoToolbox,
    MediaFoundation,
}

impl VideoEncoder {
    pub const ALL: [VideoEncoder; 7] = [
        VideoEncoder::X264,
        VideoEncoder::Nvenc,
        VideoEncoder::Qsv,
        VideoEncoder::Amf,
        VideoEncoder::Vaapi,
        VideoEncoder::VideoToolbox,
        VideoEncoder::MediaFoundation,
    ];
    pub fn ffmpeg_name(self) -> &'static str {
        "webcodecs"
    }
    pub fn id(self) -> &'static str {
        match self {
            VideoEncoder::X264 => "x264",
            VideoEncoder::Nvenc => "nvenc",
            VideoEncoder::Qsv => "qsv",
            VideoEncoder::Amf => "amf",
            VideoEncoder::Vaapi => "vaapi",
            VideoEncoder::VideoToolbox => "videotoolbox",
            VideoEncoder::MediaFoundation => "mf",
        }
    }
    pub fn from_id(id: &str) -> Option<VideoEncoder> {
        let id = id.trim().to_ascii_lowercase();
        VideoEncoder::ALL.into_iter().find(|e| e.id() == id)
    }
    pub fn is_hardware(self) -> bool {
        self != VideoEncoder::X264
    }
    pub fn candidates() -> &'static [VideoEncoder] {
        &[]
    }
}

#[derive(Clone, Debug)]
pub struct EncoderReport {
    pub chosen: VideoEncoder,
    pub tried: Vec<(VideoEncoder, bool)>,
}

pub fn encoder_report() -> &'static EncoderReport {
    static REPORT: std::sync::OnceLock<EncoderReport> = std::sync::OnceLock::new();
    REPORT.get_or_init(|| EncoderReport { chosen: VideoEncoder::X264, tried: Vec::new() })
}

pub fn test_encode(_e: VideoEncoder) -> bool {
    false
}

fn in_page() -> MediaError {
    MediaError::Browser("files are written by the page (WebCodecs)".into())
}

/// MP4 files are written by the page; see the web app's export.
pub struct Mp4Writer {
    _p: (),
}

impl Mp4Writer {
    pub fn create(_path: impl AsRef<Path>, _width: u32, _height: u32, _fps: (i32, i32), _sample_rate: u32, _quality: VideoQuality) -> MediaResult<Mp4Writer> {
        Err(in_page())
    }
    pub fn write_video(&mut self, _frame: &RgbaFrame, _index: i64) -> MediaResult<()> {
        Err(in_page())
    }
    pub fn encoder(&self) -> VideoEncoder {
        VideoEncoder::X264
    }
    pub fn write_audio(&mut self, _samples: &[f32]) -> MediaResult<()> {
        Err(in_page())
    }
    pub fn finish(self) -> MediaResult<()> {
        Err(in_page())
    }
}

/// Sound files are written by the page.
pub struct AudioWriter {
    /// Where the file would be written.
    pub path: PathBuf,
}

impl AudioWriter {
    pub fn create(_path: impl AsRef<Path>, _sample_rate: u32) -> MediaResult<AudioWriter> {
        Err(in_page())
    }
    pub fn write(&mut self, _samples: &[f32]) -> MediaResult<()> {
        Err(in_page())
    }
    pub fn finish(self) -> MediaResult<PathBuf> {
        Err(in_page())
    }
}

/// Soft subtitles inside the MP4 are not written in the browser (the
/// page offers the SRT file next to the video instead).
pub fn add_soft_subtitles(_path: impl AsRef<Path>, _cues: &[(Time, Time, String)], _language: &str) -> MediaResult<()> {
    Err(in_page())
}

#[cfg(test)]
#[allow(dead_code)]
mod tests {
    use super::*;
    // Run natively and in WebAssembly.
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn info() -> MediaInfo {
        MediaInfo {
            kind: AssetKind::Video,
            duration: Time::from_seconds(2.0),
            width: 4,
            height: 2,
            fps: Some(Rational::new(25, 1)),
            has_audio: true,
            audio_tracks: 1,
            video_codec: None,
        }
    }

    #[test]
    fn missing_frame_is_black_and_wanted() {
        register("a.mp4", info());
        let mut d = VideoDecoder::open("a.mp4").unwrap();
        let f = d.frame_at(Time::from_seconds(1.0), 4, 2).unwrap();
        assert_eq!(f.data[0], 0);
        assert_eq!(f.data[3], 255);
        let wanted = take_wanted();
        assert_eq!(wanted, vec![("a.mp4".to_string(), Time::from_seconds(1.0))]);
        assert!(take_wanted().is_empty());
    }

    #[test]
    fn given_frame_is_used_and_scaled() {
        register("b.mp4", info());
        push_frame("b.mp4", Time::from_seconds(1.0), 4, 2, vec![200; 32]);
        let mut d = VideoDecoder::open("b.mp4").unwrap();
        let f = d.frame_at(Time::from_seconds(1.01), 2, 2).unwrap();
        assert_eq!((f.width, f.height), (2, 2));
        assert_eq!(f.data[0], 200);
        assert!(take_wanted().is_empty());
    }

    #[test]
    fn a_copy_keeps_every_picture_and_leaves_the_file_alone() {
        register("/d.mp4", info());
        push_frame("/d.mp4", Time::ZERO, 4, 2, vec![9; 32]);
        assert!(open_copy("/d.mp4"));
        let copy = copy_path("/d.mp4");
        let at = |i: usize| Time::from_seconds(i as f64);
        for i in 0..FRAMES_PER_FILE * 3 {
            push_frame(&copy, at(i), 4, 2, vec![200; 32]);
        }
        let mut d = VideoDecoder::open(&copy).unwrap();
        for i in 0..FRAMES_PER_FILE * 3 {
            assert_eq!(d.frame_at(at(i), 4, 2).unwrap().data[0], 200);
        }
        assert!(take_wanted().is_empty());
        assert_eq!(VideoDecoder::open("/d.mp4").unwrap().frame_at(Time::ZERO, 4, 2).unwrap().data[0], 9);
        unregister(&copy);
        assert!(VideoDecoder::open(&copy).is_err());
        assert!(!open_copy("/unknown.mp4"));
    }

    #[test]
    fn audio_resamples() {
        register("c.mp4", info());
        push_audio("c.mp4", 8, vec![0.5; 16]);
        let mut d = AudioDecoder::open("c.mp4", 16).unwrap();
        let mut out = vec![0.0; 8];
        d.read(0, &mut out).unwrap();
        assert!(out.iter().all(|s| (*s - 0.5).abs() < 1e-6));
        assert_eq!(waveform("c.mp4", 1).unwrap(), vec![128]);
    }

    #[test]
    fn unknown_file_is_an_error() {
        assert!(probe("nope.mp4").is_err());
    }
}
