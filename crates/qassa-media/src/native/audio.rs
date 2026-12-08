//! Audio decoding to interleaved stereo `f32` at a chosen sample rate.

use crate::{init, MediaError, MediaResult};
use ff::format::sample::Type as SampleType;
use ff::format::Sample;
use ff::ChannelLayout;
use ffmpeg_next as ff;
use qassa_timeline::{Asset, AudioSetup, Ears};
use std::collections::VecDeque;
use std::path::Path;

/// Reads further than this ahead of what is buffered by seeking instead.
const MAX_FORWARD_SECONDS: i64 = 2;

/// Decodes the audio of one file on demand. Positions are counted in
/// samples (per channel) at the output rate, from the start of the file.
pub struct AudioDecoder {
    input: ff::format::context::Input,
    decoder: ff::decoder::Audio,
    stream_index: usize,
    time_base: ff::Rational,
    rate: u32,
    ears: Ears,
    resampler: Option<(ff::software::resampling::Context, (Sample, u64, u32))>,
    /// Interleaved stereo samples; `buf[0]` is at sample position `buf_start`.
    buf: VecDeque<f32>,
    buf_start: i64,
    /// Set after a seek: the next decoded frame tells where `buf` starts.
    need_timestamp: bool,
    eof: bool,
    sent_eof: bool,
}

// SAFETY: as for `VideoDecoder`, the FFmpeg contexts are only used through
// `&mut self`, never from two threads at once.
unsafe impl Send for AudioDecoder {}

impl AudioDecoder {
    /// The file's main sound, as recorded.
    pub fn open(path: impl AsRef<Path>, rate: u32) -> MediaResult<AudioDecoder> {
        AudioDecoder::open_with(path, rate, AudioSetup::default())
    }

    /// The sound of an asset, with the track and ears it was set to.
    pub fn for_asset(asset: &Asset, rate: u32) -> MediaResult<AudioDecoder> {
        AudioDecoder::open_with(&asset.path, rate, asset.audio)
    }

    /// Sound track `setup.track` (counted among the sound tracks; the main
    /// one when the file has a single track), played in `setup.ears`.
    pub fn open_with(path: impl AsRef<Path>, rate: u32, setup: AudioSetup) -> MediaResult<AudioDecoder> {
        init();
        let path = path.as_ref();
        let input = ff::format::input(path)?;
        let no_audio = || MediaError::NoAudio(path.display().to_string());
        // With several tracks, "track 1" is the first one in the file, which
        // is not always the one FFmpeg would pick as best.
        let stream = if setup.track == 0 && setup.tracks <= 1 {
            input.streams().best(ff::media::Type::Audio).ok_or_else(no_audio)?
        } else {
            input.streams().filter(|s| s.parameters().medium() == ff::media::Type::Audio).nth(setup.track as usize).ok_or_else(no_audio)?
        };
        let stream_index = stream.index();
        let time_base = stream.time_base();
        let ctx = ff::codec::context::Context::from_parameters(stream.parameters())?;
        let decoder = ctx.decoder().audio()?;
        Ok(AudioDecoder {
            input,
            decoder,
            stream_index,
            time_base,
            rate,
            ears: setup.ears,
            resampler: None,
            buf: VecDeque::new(),
            buf_start: 0,
            need_timestamp: true,
            eof: false,
            sent_eof: false,
        })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// True once the whole file has been decoded and handed out.
    pub fn at_end(&self) -> bool {
        self.eof && self.buf.is_empty()
    }

    /// Fills `out` (interleaved stereo) with the audio starting at sample
    /// position `start`. Silence where the file has no audio. Reading the
    /// position right after the previous read is cheap; anything else seeks.
    pub fn read(&mut self, start: i64, out: &mut [f32]) -> MediaResult<()> {
        let frames = (out.len() / 2) as i64;
        let buffered_end = self.buf_start + (self.buf.len() / 2) as i64;
        let too_far = start > buffered_end + MAX_FORWARD_SECONDS * self.rate as i64;
        if start < self.buf_start || too_far || (self.need_timestamp && !self.eof) {
            self.seek(start)?;
        }
        // Drop what comes before `start`, decoding further when needed.
        loop {
            let skip = ((start - self.buf_start).max(0) as usize * 2).min(self.buf.len());
            self.buf.drain(..skip);
            self.buf_start += (skip / 2) as i64;
            if self.buf_start >= start || self.eof {
                break;
            }
            self.decode_more()?;
        }
        // Make sure everything up to the end of the request is buffered.
        while !self.eof && self.buf_start + ((self.buf.len() / 2) as i64) < start + frames {
            self.decode_more()?;
        }
        for (i, pair) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let pos = start + i as i64;
            let idx = pos - self.buf_start;
            if idx >= 0 && ((idx as usize) * 2 + 1) < self.buf.len() {
                pair[0] = self.buf[idx as usize * 2];
                pair[1] = self.buf[idx as usize * 2 + 1];
            } else {
                pair[0] = 0.0;
                pair[1] = 0.0;
            }
        }
        // The samples handed out are consumed.
        let used = ((start + frames - self.buf_start).max(0) as usize * 2).min(self.buf.len());
        self.buf.drain(..used);
        self.buf_start += (used / 2) as i64;
        Ok(())
    }

    fn seek(&mut self, pos: i64) -> MediaResult<()> {
        let us = (pos as i128 * ff::ffi::AV_TIME_BASE as i128 / self.rate as i128) as i64;
        self.input.seek(us, ..us + 1)?;
        self.decoder.flush();
        self.resampler = None;
        self.buf.clear();
        self.buf_start = pos;
        self.need_timestamp = true;
        self.eof = false;
        self.sent_eof = false;
        Ok(())
    }

    /// Decodes at least one more frame into `buf`, or sets `eof`.
    fn decode_more(&mut self) -> MediaResult<()> {
        loop {
            let mut frame = ff::frame::Audio::empty();
            if self.decoder.receive_frame(&mut frame).is_ok() {
                self.push_frame(&mut frame)?;
                return Ok(());
            }
            if self.sent_eof {
                self.eof = true;
                return Ok(());
            }
            let mut packet = ff::Packet::empty();
            match packet.read(&mut self.input) {
                Ok(()) => {
                    if packet.stream() == self.stream_index {
                        // A damaged packet should not stop playback.
                        let _ = self.decoder.send_packet(&packet);
                    }
                }
                Err(ff::Error::Eof) => {
                    self.decoder.send_eof()?;
                    self.sent_eof = true;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn push_frame(&mut self, frame: &mut ff::frame::Audio) -> MediaResult<()> {
        if frame.channel_layout().is_empty() {
            frame.set_channel_layout(ChannelLayout::default(frame.channels() as i32));
        }
        if self.need_timestamp {
            let pts = frame.timestamp().or(frame.pts()).unwrap_or(0);
            let num = self.time_base.numerator() as i128;
            let den = self.time_base.denominator() as i128;
            let pos = (pts as i128 * num * self.rate as i128 / den) as i64;
            // Silence fills any gap between the seek target and the first frame.
            if pos > self.buf_start {
                self.buf.extend(std::iter::repeat_n(0.0, (pos - self.buf_start) as usize * 2));
            } else {
                self.buf_start = pos;
            }
            self.need_timestamp = false;
        }
        let key = (frame.format(), frame.channel_layout().bits(), frame.rate());
        if self.resampler.as_ref().map(|r| r.1) != Some(key) {
            let ctx = ff::software::resampling::Context::get(
                frame.format(),
                frame.channel_layout(),
                frame.rate(),
                Sample::F32(SampleType::Packed),
                ChannelLayout::STEREO,
                self.rate,
            )?;
            self.resampler = Some((ctx, key));
        }
        // Room for every output sample, so nothing piles up inside swresample.
        let capacity = frame.samples() * self.rate as usize / frame.rate().max(1) as usize + 256;
        let mut out = ff::frame::Audio::new(Sample::F32(SampleType::Packed), capacity, ChannelLayout::STEREO);
        self.resampler.as_mut().unwrap().0.run(frame, &mut out)?;
        let n = out.samples() * 2;
        let bytes = &out.data(0)[..n * 4];
        let samples = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_ne_bytes([b[0], b[1], b[2], b[3]]));
        match self.ears {
            Ears::Both => self.buf.extend(samples),
            side => {
                let pick = usize::from(side == Ears::Right);
                let pairs: Vec<f32> = samples.collect();
                self.buf.extend(pairs.as_chunks::<2>().0.iter().flat_map(|p| [p[pick], p[pick]]));
            }
        }
        Ok(())
    }
}
