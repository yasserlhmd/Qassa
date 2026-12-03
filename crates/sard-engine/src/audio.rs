//! Mixes the audio of a timeline into interleaved stereo `f32`.

use sard_media::AudioDecoder;
use sard_timeline::{AssetKind, Time, Timeline, TrackKind, TICKS_PER_SECOND};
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
    decoders: HashMap<String, Option<AudioDecoder>>,
    scratch: Vec<f32>,
    /// Sound of tracks that duck, mixed apart and turned down under voice.
    ducked: Vec<f32>,
    duck: Ducker,
    /// Where the last mix ended, to tell playing on from a jump.
    next_start: Option<i64>,
}

/// How quiet ducked music gets while someone talks (about -10 dB).
pub const DUCK_GAIN: f32 = 0.3;
/// Voice louder than this (about -30 dBFS) counts as talking.
const DUCK_THRESHOLD: f32 = 0.03;

/// A sidechain: follows how loud the voice is and smoothly turns the
/// ducked tracks down while it's above the threshold.
#[derive(Clone, Copy)]
struct Ducker {
    env: f32,
    gain: f32,
    /// Samples left before the music may come back: bridges gaps between words.
    hold: u32,
}

impl Default for Ducker {
    fn default() -> Ducker {
        Ducker { env: 0.0, gain: 1.0, hold: 0 }
    }
}

impl Ducker {
    fn coeff(ms: f32, rate: u32) -> f32 {
        1.0 - (-1.0 / (ms / 1000.0 * rate as f32)).exp()
    }

    /// Adds `ducked` to `voice` (both interleaved stereo), turned down where the voice talks.
    fn apply(&mut self, voice: &mut [f32], ducked: &[f32], rate: u32) {
        let (attack, release) = (Self::coeff(5.0, rate), Self::coeff(100.0, rate));
        let (down, up) = (Self::coeff(80.0, rate), Self::coeff(300.0, rate));
        for (v, d) in voice.chunks_exact_mut(2).zip(ducked.chunks_exact(2)) {
            let level = v[0].abs().max(v[1].abs());
            self.env += (level - self.env) * if level > self.env { attack } else { release };
            if self.env > DUCK_THRESHOLD {
                self.hold = rate / 4;
            } else {
                self.hold = self.hold.saturating_sub(1);
            }
            let target = if self.hold > 0 { DUCK_GAIN } else { 1.0 };
            self.gain += (target - self.gain) * if target < self.gain { down } else { up };
            v[0] += d[0] * self.gain;
            v[1] += d[1] * self.gain;
        }
    }
}

impl AudioMixer {
    pub fn new(timeline: Timeline, rate: u32) -> AudioMixer {
        AudioMixer {
            timeline,
            rate,
            decoders: HashMap::new(),
            scratch: Vec::new(),
            ducked: Vec::new(),
            duck: Ducker::default(),
            next_start: None,
        }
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
        let any_duck = self.timeline.tracks.iter().any(|t| t.duck && !t.muted && !t.clips.is_empty());
        if any_duck {
            self.ducked.clear();
            self.ducked.resize(out.len(), 0.0);
        }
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
                let path = crate::voice::playback_path(asset, clip.clean_voice);
                let decoder = self.decoders.entry(path.clone()).or_insert_with(|| AudioDecoder::open(&path, rate).ok());
                let Some(decoder) = decoder else { continue };
                let n = ((hi - lo) * 2) as usize;
                self.scratch.resize(n, 0.0);
                let src = to_samples(clip.source_in, rate) + (lo - clip_start);
                if decoder.read(src, &mut self.scratch[..n]).is_err() {
                    continue;
                }
                let offset = ((lo - start) * 2) as usize;
                let gain = clip.volume;
                let target = if track.duck { &mut self.ducked } else { &mut *out };
                for (o, s) in target[offset..offset + n].iter_mut().zip(&self.scratch[..n]) {
                    *o += s * gain;
                }
            }
        }
        if self.next_start != Some(start) {
            self.duck = Ducker::default();
        }
        self.next_start = Some(start + frames);
        if any_duck {
            self.duck.apply(out, &self.ducked, rate);
        }
        for s in out.iter_mut() {
            *s = s.clamp(-1.0, 1.0);
        }
    }
}
