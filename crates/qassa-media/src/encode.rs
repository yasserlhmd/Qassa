//! Writing an MP4 (H.264 + AAC) from RGBA frames and stereo `f32` samples.
//!
//! The picture goes to the graphics card's own encoder when one works on
//! this computer (NVENC, Quick Sync, AMF, VA-API, VideoToolbox, Media
//! Foundation), found once with a short test encode; otherwise to x264.

use crate::{init, MediaResult, RgbaFrame};
use ff::format::sample::Type as SampleType;
use ff::format::{Pixel, Sample};
use ff::{codec, encoder, ChannelLayout, Dictionary, Packet, Rational};
use ffmpeg_next as ff;
use std::path::Path;
use std::ptr;
use std::sync::OnceLock;

/// Quality and speed of the H.264 encode.
#[derive(Clone, Copy, Debug)]
pub struct VideoQuality {
    /// x264 CRF: lower is better and bigger. 18–23 is the usual range.
    /// Hardware encoders get a bit rate that looks about the same.
    pub crf: u8,
    /// x264 preset name, e.g. "veryfast" or "medium".
    pub preset: &'static str,
    /// Average bits per second instead of a quality level (to hit a file size).
    pub bitrate: Option<u64>,
    /// Use the graphics card's encoder when one works here.
    pub hardware: bool,
    /// A whole picture at least this often (frames), for quick seeking.
    pub keyframe_every: Option<u32>,
    /// Sound bits per second (AAC); `None` is 192 kb/s.
    pub audio_bitrate: Option<u32>,
}

impl Default for VideoQuality {
    fn default() -> VideoQuality {
        VideoQuality { crf: 20, preset: "veryfast", bitrate: None, hardware: true, keyframe_every: None, audio_bitrate: None }
    }
}

impl VideoQuality {
    /// The bit rate that looks about like `crf` with x264 veryfast: about
    /// 0.13 bits per pixel at CRF 20, doubling every 6 steps down.
    pub fn bits_per_second(&self, width: u32, height: u32, fps: f64) -> u64 {
        self.bitrate.unwrap_or_else(|| {
            let bpp = 0.13 * 2f64.powf((20.0 - self.crf as f64) / 6.0);
            (bpp * width as f64 * height as f64 * fps).round().max(200_000.0) as u64
        })
    }
}

/// Which H.264 encoder writes the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoEncoder {
    /// Software, works everywhere.
    X264,
    /// NVIDIA.
    Nvenc,
    /// Intel Quick Sync.
    Qsv,
    /// AMD on Windows.
    Amf,
    /// Intel and AMD on Linux.
    Vaapi,
    /// Apple.
    VideoToolbox,
    /// Windows Media Foundation (any graphics card).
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

    /// FFmpeg's name for it.
    pub fn ffmpeg_name(self) -> &'static str {
        match self {
            VideoEncoder::X264 => "libx264",
            VideoEncoder::Nvenc => "h264_nvenc",
            VideoEncoder::Qsv => "h264_qsv",
            VideoEncoder::Amf => "h264_amf",
            VideoEncoder::Vaapi => "h264_vaapi",
            VideoEncoder::VideoToolbox => "h264_videotoolbox",
            VideoEncoder::MediaFoundation => "h264_mf",
        }
    }

    /// Short name, also what `QASSA_ENCODER` takes.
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
        VideoEncoder::ALL.into_iter().find(|e| e.id() == id || (id == "software" && *e == VideoEncoder::X264))
    }

    pub fn is_hardware(self) -> bool {
        self != VideoEncoder::X264
    }

    /// Hardware encoders worth trying on this system, best first.
    pub fn candidates() -> &'static [VideoEncoder] {
        if cfg!(target_os = "android") {
            // The phone's own encoder (MediaCodec) is not used yet: x264.
            &[]
        } else if cfg!(any(target_os = "macos", target_os = "ios")) {
            // iPhones and iPads have the same encoder as Macs.
            &[VideoEncoder::VideoToolbox]
        } else if cfg!(windows) {
            &[VideoEncoder::Nvenc, VideoEncoder::Amf, VideoEncoder::Qsv, VideoEncoder::MediaFoundation]
        } else {
            &[VideoEncoder::Nvenc, VideoEncoder::Vaapi, VideoEncoder::Qsv]
        }
    }

    /// The picture layout the encoder is fed in system memory.
    fn sw_format(self) -> Pixel {
        if self == VideoEncoder::X264 {
            Pixel::YUV420P
        } else {
            Pixel::NV12
        }
    }
}

/// What the test encodes found on this computer.
#[derive(Clone, Debug)]
pub struct EncoderReport {
    /// The encoder exports use.
    pub chosen: VideoEncoder,
    /// Every candidate tried, and whether it worked.
    pub tried: Vec<(VideoEncoder, bool)>,
}

static REPORT: OnceLock<EncoderReport> = OnceLock::new();

/// The encoder exports use: `QASSA_ENCODER` if set (x264, nvenc, qsv, amf,
/// vaapi, videotoolbox, mf), else the first hardware encoder that passes a
/// short test encode, else x264. Found once per run.
pub fn encoder_report() -> &'static EncoderReport {
    REPORT.get_or_init(|| {
        init();
        if let Some(forced) = std::env::var("QASSA_ENCODER").ok().as_deref().and_then(VideoEncoder::from_id) {
            return EncoderReport { chosen: forced, tried: Vec::new() };
        }
        let mut tried = Vec::new();
        let mut chosen = VideoEncoder::X264;
        for &e in VideoEncoder::candidates() {
            let ok = test_encode(e);
            tried.push((e, ok));
            if ok {
                chosen = e;
                break;
            }
        }
        EncoderReport { chosen, tried }
    })
}

/// Encodes one second of a small moving picture and checks that the
/// encoder hands back pictures. Opening alone is not enough: some drivers
/// open and then fail on the first frame.
pub fn test_encode(e: VideoEncoder) -> bool {
    init();
    let run = || -> MediaResult<bool> {
        let (w, h) = (640u32, 360u32);
        let mut video = VideoOut::open(e, w, h, (30, 1), VideoQuality::default(), false)?;
        let mut frame = RgbaFrame { width: w, height: h, data: vec![0; (w * h * 4) as usize], time: qassa_timeline::Time::ZERO };
        let mut packets = 0usize;
        for i in 0..30i64 {
            for (p, px) in frame.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = (p as u32 % w) as i64;
                px.copy_from_slice(&[((x + i * 8) % 256) as u8, 128, (i * 8 % 256) as u8, 255]);
            }
            video.send(&frame, i)?;
            packets += video.drain_count();
        }
        video.encoder.send_eof()?;
        packets += video.drain_count();
        Ok(packets > 0)
    };
    run().unwrap_or(false)
}

struct VideoOut {
    encoder: encoder::video::Encoder,
    kind: VideoEncoder,
    stream: usize,
    time_base: Rational,
    scaler: ff::software::scaling::Context,
    width: u32,
    height: u32,
    /// VA-API takes pictures in the graphics card's memory, from this pool.
    hw_frames: *mut ff::ffi::AVBufferRef,
}

impl Drop for VideoOut {
    fn drop(&mut self) {
        if !self.hw_frames.is_null() {
            // SAFETY: our own reference, taken in `open`.
            unsafe { ff::ffi::av_buffer_unref(&mut self.hw_frames) };
        }
    }
}

impl VideoOut {
    /// Opens encoder `kind` for `width` x `height` pictures.
    fn open(kind: VideoEncoder, width: u32, height: u32, fps: (i32, i32), quality: VideoQuality, global_header: bool) -> MediaResult<VideoOut> {
        // Without libx264 in this FFmpeg build, whatever H.264 encoder there is, else MPEG-4.
        // iPhones have no x264 (App Store build) and their only H.264 encoder is
        // VideoToolbox, which already failed when x264 is asked for: MPEG-4.
        let (vcodec, is_x264) = match (encoder::find_by_name(kind.ffmpeg_name()), kind) {
            (Some(c), _) => (c, kind == VideoEncoder::X264),
            (None, VideoEncoder::X264) => {
                let h264 = if cfg!(target_os = "ios") { None } else { encoder::find(codec::Id::H264) };
                (h264.or_else(|| encoder::find(codec::Id::MPEG4)).ok_or(ff::Error::EncoderNotFound)?, false)
            }
            (None, _) => return Err(ff::Error::EncoderNotFound.into()),
        };
        let time_base = Rational::new(fps.1, fps.0);
        let mut enc = codec::context::Context::new_with_codec(vcodec).encoder().video()?;
        enc.set_width(width);
        enc.set_height(height);
        enc.set_format(kind.sw_format());
        enc.set_time_base(time_base);
        enc.set_frame_rate(Some(Rational::new(fps.0, fps.1)));
        // Say which colours the picture is in (HD, BT.709, TV range), so
        // players and social apps don't guess and shift them.
        // SAFETY: the codec context is ours and not yet opened.
        unsafe {
            let ctx = enc.as_mut_ptr();
            (*ctx).color_primaries = ff::ffi::AVColorPrimaries::AVCOL_PRI_BT709;
            (*ctx).color_trc = ff::ffi::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
            (*ctx).colorspace = ff::ffi::AVColorSpace::AVCOL_SPC_BT709;
            (*ctx).color_range = ff::ffi::AVColorRange::AVCOL_RANGE_MPEG;
        }
        if global_header {
            enc.set_flags(codec::Flags::GLOBAL_HEADER);
        }
        let mut hw_frames = ptr::null_mut();
        if kind == VideoEncoder::Vaapi {
            hw_frames = vaapi_frames(width, height)?;
            // SAFETY: the context is not open; it takes its own reference.
            unsafe {
                let ctx = enc.as_mut_ptr();
                (*ctx).pix_fmt = ff::ffi::AVPixelFormat::AV_PIX_FMT_VAAPI;
                (*ctx).hw_frames_ctx = ff::ffi::av_buffer_ref(hw_frames);
            }
        }
        let fps_f = fps.0 as f64 / fps.1.max(1) as f64;
        let mut opts = Dictionary::new();
        if is_x264 {
            match quality.bitrate {
                Some(b) => {
                    enc.set_bit_rate(b as usize);
                    opts.set("maxrate", &(b * 3 / 2).to_string());
                    opts.set("bufsize", &(b * 2).to_string());
                }
                None => opts.set("crf", &quality.crf.to_string()),
            }
            opts.set("preset", quality.preset);
            if let Some(g) = quality.keyframe_every {
                enc.set_gop(g);
                opts.set("keyint_min", &g.to_string());
            }
        } else {
            let b = quality.bits_per_second(width, height, fps_f);
            enc.set_bit_rate(b as usize);
            enc.set_max_bit_rate((b * 3 / 2) as usize);
            enc.set_gop(quality.keyframe_every.unwrap_or((fps_f * 2.0).round().max(1.0) as u32));
            enc.set_max_b_frames(0);
            match kind {
                VideoEncoder::Nvenc => {
                    opts.set("preset", "p5");
                    opts.set("rc", "vbr");
                }
                VideoEncoder::Qsv => opts.set("preset", "medium"),
                VideoEncoder::Amf => {
                    opts.set("quality", "quality");
                    opts.set("rc", "vbr_peak");
                }
                VideoEncoder::Vaapi => opts.set("rc_mode", "VBR"),
                VideoEncoder::MediaFoundation => opts.set("hw_encoding", "1"),
                _ => {}
            }
        }
        let venc = match enc.open_with(opts) {
            Ok(v) => v,
            Err(e) => {
                if !hw_frames.is_null() {
                    // SAFETY: our reference; the failed context dropped its own.
                    unsafe { ff::ffi::av_buffer_unref(&mut hw_frames) };
                }
                return Err(e.into());
            }
        };
        let mut scaler =
            ff::software::scaling::Context::get(Pixel::RGBA, width, height, kind.sw_format(), width, height, ff::software::scaling::Flags::BICUBIC)?;
        // RGB to YUV with the same BT.709 maths the file says it uses.
        // SAFETY: the scaler is ours; the tables are static in libswscale.
        unsafe {
            let bt709 = ff::ffi::sws_getCoefficients(ff::ffi::SWS_CS_ITU709);
            ff::ffi::sws_setColorspaceDetails(scaler.as_mut_ptr(), bt709, 1, bt709, 0, 0, 1 << 16, 1 << 16);
        }
        Ok(VideoOut { encoder: venc, kind, stream: 0, time_base, scaler, width, height, hw_frames })
    }

    /// Converts and sends picture number `index`.
    fn send(&mut self, frame: &RgbaFrame, index: i64) -> MediaResult<()> {
        let mut rgba = ff::frame::Video::new(Pixel::RGBA, self.width, self.height);
        let stride = rgba.stride(0);
        let row = self.width as usize * 4;
        let dst = rgba.data_mut(0);
        for y in 0..self.height.min(frame.height) as usize {
            dst[y * stride..y * stride + row.min(frame.width as usize * 4)]
                .copy_from_slice(&frame.data[y * frame.width as usize * 4..][..row.min(frame.width as usize * 4)]);
        }
        let mut yuv = ff::frame::Video::empty();
        self.scaler.run(&rgba, &mut yuv)?;
        yuv.set_pts(Some(index));
        if self.hw_frames.is_null() {
            self.encoder.send_frame(&yuv)?;
        } else {
            let mut hw = ff::frame::Video::empty();
            // SAFETY: both frames are ours; the pool outlives this call.
            unsafe {
                let r = ff::ffi::av_hwframe_get_buffer(self.hw_frames, hw.as_mut_ptr(), 0);
                if r < 0 {
                    return Err(ff::Error::from(r).into());
                }
                let r = ff::ffi::av_hwframe_transfer_data(hw.as_mut_ptr(), yuv.as_ptr(), 0);
                if r < 0 {
                    return Err(ff::Error::from(r).into());
                }
            }
            hw.set_pts(Some(index));
            self.encoder.send_frame(&hw)?;
        }
        Ok(())
    }

    /// Takes finished pictures out without writing them (for test encodes).
    fn drain_count(&mut self) -> usize {
        let mut packet = Packet::empty();
        let mut n = 0;
        while self.encoder.receive_packet(&mut packet).is_ok() {
            n += 1;
        }
        n
    }
}

/// A pool of NV12 pictures in the graphics card's memory, for VA-API.
fn vaapi_frames(width: u32, height: u32) -> MediaResult<*mut ff::ffi::AVBufferRef> {
    // SAFETY: plain FFmpeg calls; every reference is released on failure.
    unsafe {
        let mut device = ptr::null_mut();
        let r = ff::ffi::av_hwdevice_ctx_create(&mut device, ff::ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI, ptr::null(), ptr::null_mut(), 0);
        if r < 0 {
            return Err(ff::Error::from(r).into());
        }
        let mut frames = ff::ffi::av_hwframe_ctx_alloc(device);
        ff::ffi::av_buffer_unref(&mut device);
        if frames.is_null() {
            return Err(ff::Error::Unknown.into());
        }
        let ctx = (*frames).data as *mut ff::ffi::AVHWFramesContext;
        (*ctx).format = ff::ffi::AVPixelFormat::AV_PIX_FMT_VAAPI;
        (*ctx).sw_format = ff::ffi::AVPixelFormat::AV_PIX_FMT_NV12;
        (*ctx).width = width as i32;
        (*ctx).height = height as i32;
        (*ctx).initial_pool_size = 20;
        let r = ff::ffi::av_hwframe_ctx_init(frames);
        if r < 0 {
            ff::ffi::av_buffer_unref(&mut frames);
            return Err(ff::Error::from(r).into());
        }
        Ok(frames)
    }
}

struct AudioOut {
    encoder: encoder::audio::Encoder,
    stream: usize,
    time_base: Rational,
    frame_size: usize,
    format: Sample,
    /// Interleaved stereo waiting for a full encoder frame.
    pending: Vec<f32>,
    next_pts: i64,
}

/// An MP4 being written. Call [`Mp4Writer::finish`] at the end, or the
/// file is left incomplete.
pub struct Mp4Writer {
    output: ff::format::context::Output,
    video: VideoOut,
    audio: Option<AudioOut>,
}

// SAFETY: as for the decoders, only used through `&mut self`.
unsafe impl Send for Mp4Writer {}

impl Mp4Writer {
    /// `fps` is (numerator, denominator). `sample_rate` 0 writes no audio.
    pub fn create(path: impl AsRef<Path>, width: u32, height: u32, fps: (i32, i32), sample_rate: u32, quality: VideoQuality) -> MediaResult<Mp4Writer> {
        init();
        let mut output = ff::format::output_as(&path, "mp4")?;
        let global_header = output.format().flags().contains(ff::format::Flags::GLOBAL_HEADER);

        // The graphics card's encoder when allowed and working, else x264.
        let preferred = if quality.hardware { encoder_report().chosen } else { VideoEncoder::X264 };
        let mut video = match VideoOut::open(preferred, width, height, fps, quality, global_header) {
            Ok(v) => v,
            Err(_) if preferred.is_hardware() => VideoOut::open(VideoEncoder::X264, width, height, fps, quality, global_header)?,
            Err(e) => return Err(e),
        };
        let mut ost = output.add_stream(video.encoder.codec())?;
        video.stream = ost.index();
        ost.set_parameters(&video.encoder);
        ost.set_time_base(video.time_base);

        let audio = if sample_rate > 0 {
            let acodec = encoder::find(codec::Id::AAC).ok_or(ff::Error::EncoderNotFound)?;
            let mut ost = output.add_stream(acodec)?;
            let astream = ost.index();
            let mut enc = codec::context::Context::new_with_codec(acodec).encoder().audio()?;
            let format = Sample::F32(SampleType::Planar);
            enc.set_rate(sample_rate as i32);
            enc.set_channel_layout(ChannelLayout::STEREO);
            enc.set_format(format);
            enc.set_bit_rate(quality.audio_bitrate.unwrap_or(192_000) as usize);
            let tb = Rational::new(1, sample_rate as i32);
            enc.set_time_base(tb);
            if global_header {
                enc.set_flags(codec::Flags::GLOBAL_HEADER);
            }
            let aenc = enc.open_as(acodec)?;
            ost.set_parameters(&aenc);
            ost.set_time_base(tb);
            let frame_size = (aenc.frame_size() as usize).max(1024);
            Some(AudioOut { encoder: aenc, stream: astream, time_base: tb, frame_size, format, pending: Vec::new(), next_pts: 0 })
        } else {
            None
        };

        // The index at the front of the file, so a video starts playing
        // online before it has fully downloaded.
        let mut mux = Dictionary::new();
        mux.set("movflags", "+faststart");
        output.write_header_with(mux)?;
        Ok(Mp4Writer { output, video, audio })
    }

    /// Adds picture number `index` (counting from 0 at the given fps).
    pub fn write_video(&mut self, frame: &RgbaFrame, index: i64) -> MediaResult<()> {
        self.video.send(frame, index)?;
        self.drain_video()
    }

    /// The encoder writing the picture.
    pub fn encoder(&self) -> VideoEncoder {
        self.video.kind
    }

    /// Adds interleaved stereo samples, continuing from the previous call.
    pub fn write_audio(&mut self, samples: &[f32]) -> MediaResult<()> {
        let Some(a) = &mut self.audio else { return Ok(()) };
        a.pending.extend_from_slice(samples);
        while a.pending.len() >= a.frame_size * 2 {
            let chunk: Vec<f32> = a.pending.drain(..a.frame_size * 2).collect();
            Self::encode_audio(a, &chunk)?;
        }
        self.drain_audio()
    }

    fn encode_audio(a: &mut AudioOut, interleaved: &[f32]) -> MediaResult<()> {
        let n = interleaved.len() / 2;
        let mut frame = ff::frame::Audio::new(a.format, n, ChannelLayout::STEREO);
        frame.set_rate(a.encoder.rate());
        for ch in 0..2 {
            let plane = frame.plane_mut::<f32>(ch);
            for i in 0..n {
                plane[i] = interleaved[i * 2 + ch];
            }
        }
        frame.set_pts(Some(a.next_pts));
        a.next_pts += n as i64;
        a.encoder.send_frame(&frame)?;
        Ok(())
    }

    fn drain_video(&mut self) -> MediaResult<()> {
        let v = &mut self.video;
        let ost_tb = self.output.stream(v.stream).unwrap().time_base();
        let mut packet = Packet::empty();
        while v.encoder.receive_packet(&mut packet).is_ok() {
            packet.set_stream(v.stream);
            packet.rescale_ts(v.time_base, ost_tb);
            packet.write_interleaved(&mut self.output)?;
        }
        Ok(())
    }

    fn drain_audio(&mut self) -> MediaResult<()> {
        let Some(a) = &mut self.audio else { return Ok(()) };
        let ost_tb = self.output.stream(a.stream).unwrap().time_base();
        let mut packet = Packet::empty();
        while a.encoder.receive_packet(&mut packet).is_ok() {
            packet.set_stream(a.stream);
            packet.rescale_ts(a.time_base, ost_tb);
            packet.write_interleaved(&mut self.output)?;
        }
        Ok(())
    }

    /// Flushes the encoders and completes the file.
    pub fn finish(mut self) -> MediaResult<()> {
        if let Some(a) = &mut self.audio {
            if !a.pending.is_empty() {
                let rest = std::mem::take(&mut a.pending);
                Self::encode_audio(a, &rest)?;
            }
            a.encoder.send_eof()?;
        }
        self.drain_audio()?;
        self.video.encoder.send_eof()?;
        self.drain_video()?;
        self.output.write_trailer()?;
        Ok(())
    }
}
