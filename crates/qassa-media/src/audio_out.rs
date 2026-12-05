//! Writing sound only: MP3 when FFmpeg has an MP3 encoder, else M4A (AAC).

use crate::{init, MediaResult};
use ff::format::sample::Type as SampleType;
use ff::format::Sample;
use ff::{codec, encoder, ChannelLayout, Packet, Rational};
use ffmpeg_next as ff;
use std::path::{Path, PathBuf};

pub struct AudioWriter {
    output: ff::format::context::Output,
    encoder: encoder::audio::Encoder,
    time_base: Rational,
    frame_size: usize,
    format: Sample,
    pending: Vec<f32>,
    next_pts: i64,
    /// Where the file is really written (the extension may have changed).
    pub path: PathBuf,
}

// SAFETY: only used through `&mut self`, like the video writer.
unsafe impl Send for AudioWriter {}

impl AudioWriter {
    /// Starts `path` (its extension becomes ".mp3", or ".m4a" when FFmpeg
    /// has no MP3 encoder). Stereo at `sample_rate`.
    pub fn create(path: impl AsRef<Path>, sample_rate: u32) -> MediaResult<AudioWriter> {
        init();
        let mp3 = encoder::find_by_name("libmp3lame").or_else(|| encoder::find_by_name("libshine")).or_else(|| encoder::find(codec::Id::MP3));
        let (codec, container, ext) = match mp3 {
            Some(c) => (c, "mp3", "mp3"),
            None => (encoder::find(codec::Id::AAC).ok_or(ff::Error::EncoderNotFound)?, "ipod", "m4a"),
        };
        let path = path.as_ref().with_extension(ext);
        let mut output = ff::format::output_as(&path, container)?;
        let global_header = output.format().flags().contains(ff::format::Flags::GLOBAL_HEADER);
        let mut ost = output.add_stream(codec)?;
        let mut enc = codec::context::Context::new_with_codec(codec).encoder().audio()?;
        // The first sample format the encoder takes, preferring planar float.
        let formats: Vec<Sample> = codec.audio().ok().and_then(|a| a.formats()).map(|f| f.collect()).unwrap_or_default();
        let format = [Sample::F32(SampleType::Planar), Sample::F32(SampleType::Packed), Sample::I16(SampleType::Planar), Sample::I16(SampleType::Packed)]
            .into_iter()
            .find(|f| formats.is_empty() || formats.contains(f))
            .unwrap_or(Sample::F32(SampleType::Planar));
        enc.set_rate(sample_rate as i32);
        enc.set_channel_layout(ChannelLayout::STEREO);
        enc.set_format(format);
        enc.set_bit_rate(192_000);
        let tb = Rational::new(1, sample_rate as i32);
        enc.set_time_base(tb);
        if global_header {
            enc.set_flags(codec::Flags::GLOBAL_HEADER);
        }
        let encoder = enc.open_as(codec)?;
        ost.set_parameters(&encoder);
        ost.set_time_base(tb);
        let frame_size = (encoder.frame_size() as usize).max(1152);
        output.write_header()?;
        Ok(AudioWriter { output, encoder, time_base: tb, frame_size, format, pending: Vec::new(), next_pts: 0, path })
    }

    /// Adds interleaved stereo samples.
    pub fn write(&mut self, samples: &[f32]) -> MediaResult<()> {
        self.pending.extend_from_slice(samples);
        while self.pending.len() >= self.frame_size * 2 {
            let chunk: Vec<f32> = self.pending.drain(..self.frame_size * 2).collect();
            self.encode(&chunk)?;
        }
        Ok(())
    }

    fn encode(&mut self, interleaved: &[f32]) -> MediaResult<()> {
        let n = interleaved.len() / 2;
        let mut frame = ff::frame::Audio::new(self.format, n, ChannelLayout::STEREO);
        frame.set_rate(self.encoder.rate());
        match self.format {
            Sample::F32(SampleType::Planar) => {
                for ch in 0..2 {
                    let plane = frame.plane_mut::<f32>(ch);
                    for i in 0..n {
                        plane[i] = interleaved[i * 2 + ch];
                    }
                }
            }
            Sample::F32(SampleType::Packed) => {
                frame.plane_mut::<(f32, f32)>(0).iter_mut().enumerate().for_each(|(i, p)| *p = (interleaved[i * 2], interleaved[i * 2 + 1]))
            }
            Sample::I16(SampleType::Planar) => {
                for ch in 0..2 {
                    let plane = frame.plane_mut::<i16>(ch);
                    for i in 0..n {
                        plane[i] = to_i16(interleaved[i * 2 + ch]);
                    }
                }
            }
            _ => frame.plane_mut::<(i16, i16)>(0).iter_mut().enumerate().for_each(|(i, p)| *p = (to_i16(interleaved[i * 2]), to_i16(interleaved[i * 2 + 1]))),
        }
        frame.set_pts(Some(self.next_pts));
        self.next_pts += n as i64;
        self.encoder.send_frame(&frame)?;
        self.drain()
    }

    fn drain(&mut self) -> MediaResult<()> {
        let ost_tb = self.output.stream(0).unwrap().time_base();
        let mut packet = Packet::empty();
        while self.encoder.receive_packet(&mut packet).is_ok() {
            packet.set_stream(0);
            packet.rescale_ts(self.time_base, ost_tb);
            packet.write_interleaved(&mut self.output)?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> MediaResult<PathBuf> {
        if !self.pending.is_empty() {
            // Encoders with a fixed frame size need the last frame padded.
            let mut rest = std::mem::take(&mut self.pending);
            rest.resize(self.frame_size * 2, 0.0);
            self.encode(&rest)?;
        }
        self.encoder.send_eof()?;
        self.drain()?;
        self.output.write_trailer()?;
        Ok(self.path)
    }
}

fn to_i16(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * 32767.0).round() as i16
}
