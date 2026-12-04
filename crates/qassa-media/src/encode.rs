//! Writing an MP4 (H.264 + AAC) from RGBA frames and stereo `f32` samples.

use crate::{init, MediaResult, RgbaFrame};
use ff::format::sample::Type as SampleType;
use ff::format::{Pixel, Sample};
use ff::{codec, encoder, ChannelLayout, Dictionary, Packet, Rational};
use ffmpeg_next as ff;
use std::path::Path;

/// Quality and speed of the H.264 encode.
#[derive(Clone, Copy, Debug)]
pub struct VideoQuality {
    /// x264 CRF: lower is better and bigger. 18–23 is the usual range.
    pub crf: u8,
    /// x264 preset name, e.g. "veryfast" or "medium".
    pub preset: &'static str,
}

impl Default for VideoQuality {
    fn default() -> VideoQuality {
        VideoQuality { crf: 20, preset: "veryfast" }
    }
}

struct VideoOut {
    encoder: encoder::video::Encoder,
    stream: usize,
    time_base: Rational,
    scaler: ff::software::scaling::Context,
    width: u32,
    height: u32,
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
    pub fn create(
        path: impl AsRef<Path>,
        width: u32,
        height: u32,
        fps: (i32, i32),
        sample_rate: u32,
        quality: VideoQuality,
    ) -> MediaResult<Mp4Writer> {
        init();
        let mut output = ff::format::output_as(&path, "mp4")?;
        let global_header = output.format().flags().contains(ff::format::Flags::GLOBAL_HEADER);

        // Video: libx264 when present, else whatever H.264 encoder exists, else MPEG-4.
        let (vcodec, is_x264) = match encoder::find_by_name("libx264") {
            Some(c) => (c, true),
            None => (
                encoder::find(codec::Id::H264).or_else(|| encoder::find(codec::Id::MPEG4)).ok_or(ff::Error::EncoderNotFound)?,
                false,
            ),
        };
        let time_base = Rational::new(fps.1, fps.0);
        let mut ost = output.add_stream(vcodec)?;
        let vstream = ost.index();
        let mut enc = codec::context::Context::new_with_codec(vcodec).encoder().video()?;
        enc.set_width(width);
        enc.set_height(height);
        enc.set_format(Pixel::YUV420P);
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
        let mut opts = Dictionary::new();
        if is_x264 {
            opts.set("crf", &quality.crf.to_string());
            opts.set("preset", quality.preset);
        } else {
            enc.set_bit_rate(8_000_000);
        }
        let venc = enc.open_with(opts)?;
        ost.set_parameters(&venc);
        ost.set_time_base(time_base);
        let mut scaler = ff::software::scaling::Context::get(
            Pixel::RGBA,
            width,
            height,
            Pixel::YUV420P,
            width,
            height,
            ff::software::scaling::Flags::BICUBIC,
        )?;
        // RGB to YUV with the same BT.709 maths the file says it uses.
        // SAFETY: the scaler is ours; the tables are static in libswscale.
        unsafe {
            let bt709 = ff::ffi::sws_getCoefficients(ff::ffi::SWS_CS_ITU709 as i32);
            ff::ffi::sws_setColorspaceDetails(scaler.as_mut_ptr(), bt709, 1, bt709, 0, 0, 1 << 16, 1 << 16);
        }
        let video = VideoOut { encoder: venc, stream: vstream, time_base, scaler, width, height };

        let audio = if sample_rate > 0 {
            let acodec = encoder::find(codec::Id::AAC).ok_or(ff::Error::EncoderNotFound)?;
            let mut ost = output.add_stream(acodec)?;
            let astream = ost.index();
            let mut enc = codec::context::Context::new_with_codec(acodec).encoder().audio()?;
            let format = Sample::F32(SampleType::Planar);
            enc.set_rate(sample_rate as i32);
            enc.set_channel_layout(ChannelLayout::STEREO);
            enc.set_format(format);
            enc.set_bit_rate(192_000);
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
        let v = &mut self.video;
        let mut rgba = ff::frame::Video::new(Pixel::RGBA, v.width, v.height);
        let stride = rgba.stride(0);
        let row = v.width as usize * 4;
        let dst = rgba.data_mut(0);
        for y in 0..v.height.min(frame.height) as usize {
            dst[y * stride..y * stride + row.min(frame.width as usize * 4)]
                .copy_from_slice(&frame.data[y * frame.width as usize * 4..][..row.min(frame.width as usize * 4)]);
        }
        let mut yuv = ff::frame::Video::empty();
        v.scaler.run(&rgba, &mut yuv)?;
        yuv.set_pts(Some(index));
        v.encoder.send_frame(&yuv)?;
        self.drain_video()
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
