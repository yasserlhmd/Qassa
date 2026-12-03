//! Mixes the audio of a timeline into interleaved stereo `f32`.

use sard_media::AudioDecoder;
use sard_timeline::{AssetKind, Id, Time, Timeline, TrackKind, TICKS_PER_SECOND};
use std::collections::HashMap;

/// Converts timeline time to a sample position at `rate`.
pub fn to_samples(t: Time, rate: u32) -> i64 {
    (t.0 as i128 * rate as i128 / TICKS_PER_SECOND as i128) as i64
}

/// Owns its own decoders, so it can run on an audio thread while the
/// engine keeps decoding video on another.
pub struct AudioMixer {
    timeline: Timeline,
    rate: u32,
    /// One decoder per asset: clips cut from the same file read on
    /// without seeking across a split.
    decoders: HashMap<Id, Option<AudioDecoder>>,
    scratch: Vec<f32>,
}

impl AudioMixer {
    pub fn new(timeline: Timeline, rate: u32) -> AudioMixer {
        AudioMixer { timeline, rate, decoders: HashMap::new(), scratch: Vec::new() }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Replaces the timeline after an edit, keeping open decoders.
    pub fn set_timeline(&mut self, timeline: Timeline) {
        self.timeline = timeline;
    }

    /// Mixes `out.len() / 2` stereo frames starting at timeline sample `start`.
    /// Files that cannot be decoded are silent rather than stopping playback.
    pub fn mix(&mut self, start: i64, out: &mut [f32]) {
        out.fill(0.0);
        let frames = (out.len() / 2) as i64;
        let rate = self.rate;
        for track in &self.timeline.tracks {
            if track.muted {
                continue;
            }
            for clip in &track.clips {
                let Some(asset) = self.timeline.assets.get(&clip.asset) else { continue };
                let audible = asset.has_audio
                    && (track.kind == TrackKind::Audio || asset.kind == AssetKind::Video);
                if !audible || clip.volume <= 0.0 {
                    continue;
                }
                let clip_start = to_samples(clip.start, rate);
                let clip_end = to_samples(clip.end(), rate);
                let lo = clip_start.max(start);
                let hi = clip_end.min(start + frames);
                if lo >= hi {
                    continue;
                }
                let decoder = self
                    .decoders
                    .entry(clip.asset.clone())
                    .or_insert_with(|| AudioDecoder::open(&asset.path, rate).ok());
                let Some(decoder) = decoder else { continue };
                let n = ((hi - lo) * 2) as usize;
                self.scratch.resize(n, 0.0);
                let src = to_samples(clip.source_in, rate) + (lo - clip_start);
                if decoder.read(src, &mut self.scratch[..n]).is_err() {
                    continue;
                }
                let offset = ((lo - start) * 2) as usize;
                let gain = clip.volume;
                for (o, s) in out[offset..offset + n].iter_mut().zip(&self.scratch[..n]) {
                    *o += s * gain;
                }
            }
        }
        for s in out.iter_mut() {
            *s = s.clamp(-1.0, 1.0);
        }
    }
}
