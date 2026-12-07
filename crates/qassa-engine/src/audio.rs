//! Mixes the audio of a timeline into interleaved stereo `f32`.

use qassa_media::AudioDecoder;
use qassa_timeline::{AssetKind, AudioSetup, Time, Timeline, TrackKind, TICKS_PER_SECOND};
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
    decoders: HashMap<(String, AudioSetup), Option<AudioDecoder>>,
    scratch: Vec<f32>,
    /// Source sound kept for sped-up or slowed-down clips, by file.
    grain: HashMap<String, Window>,
    /// Sound of tracks that duck, mixed apart and turned down under voice.
    ducked: Vec<f32>,
    duck: Ducker,
    /// Where the last mix ended, to tell playing on from a jump.
    next_start: Option<i64>,
    /// Bass and treble filters per clip, carried from block to block.
    eq: HashMap<qassa_timeline::Id, Eq>,
    /// Running sound plugins by (clip, place in its list, plugin); None once one failed.
    plugins: HashMap<(qassa_timeline::Id, usize, String), Option<qassa_plugins::Running>>,
}

/// A biquad filter (RBJ cookbook), one per channel.
#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [[f32; 2]; 2],
}

impl Biquad {
    /// A low (`high` false) or high shelf at `freq` Hz, `db` up or down.
    fn shelf(high: bool, freq: f32, db: f32, rate: u32) -> Biquad {
        let a = 10f32.powf(db / 40.0);
        let w = 2.0 * std::f32::consts::PI * freq / rate as f32;
        let (sin, cos) = w.sin_cos();
        // Shelf slope 1.
        let alpha = sin / 2.0 * 2f32.sqrt();
        let sq = 2.0 * a.sqrt() * alpha;
        let s = if high { -1.0 } else { 1.0 };
        let b0 = a * ((a + 1.0) - s * (a - 1.0) * cos + sq);
        let b1 = 2.0 * s * a * ((a - 1.0) - s * (a + 1.0) * cos);
        let b2 = a * ((a + 1.0) - s * (a - 1.0) * cos - sq);
        let a0 = (a + 1.0) + s * (a - 1.0) * cos + sq;
        let a1 = -2.0 * s * ((a - 1.0) + s * (a + 1.0) * cos);
        let a2 = (a + 1.0) + s * (a - 1.0) * cos - sq;
        Biquad { b: [b0 / a0, b1 / a0, b2 / a0], a: [a1 / a0, a2 / a0], z: [[0.0; 2]; 2] }
    }

    fn run(&mut self, ch: usize, x: f32) -> f32 {
        let z = &mut self.z[ch];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Where bass and treble sit.
pub const BASS_HZ: f32 = 150.0;
pub const TREBLE_HZ: f32 = 5000.0;

#[derive(Clone, Copy)]
struct Eq {
    bass: f32,
    treble: f32,
    low: Biquad,
    high: Biquad,
}

impl Eq {
    fn new(bass: f32, treble: f32, rate: u32) -> Eq {
        Eq { bass, treble, low: Biquad::shelf(false, BASS_HZ, bass, rate), high: Biquad::shelf(true, TREBLE_HZ, treble, rate) }
    }

    /// Filters interleaved stereo in place.
    fn run(&mut self, buf: &mut [f32]) {
        for fr in buf.as_chunks_mut::<2>().0.iter_mut() {
            for (ch, v) in fr.iter_mut().enumerate() {
                let mut x = *v;
                if self.bass != 0.0 {
                    x = self.low.run(ch, x);
                }
                if self.treble != 0.0 {
                    x = self.high.run(ch, x);
                }
                *v = x;
            }
        }
    }
}

/// How loud made music starts (about -6 dB). It was 0.35 (-9 dB): with
/// ducking on top, music under a voice was too quiet to hear on laptop
/// and phone speakers.
pub const MUSIC_VOLUME: f32 = 0.5;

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
        for (v, d) in voice.as_chunks_mut::<2>().0.iter_mut().zip(ducked.as_chunks::<2>().0.iter()) {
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
            timeline: open_groups(timeline),
            rate,
            decoders: HashMap::new(),
            scratch: Vec::new(),
            grain: HashMap::new(),
            ducked: Vec::new(),
            duck: Ducker::default(),
            next_start: None,
            eq: HashMap::new(),
            plugins: HashMap::new(),
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Replaces the timeline after an edit, keeping open decoders.
    pub fn set_timeline(&mut self, timeline: Timeline) {
        self.timeline = open_groups(timeline);
    }

    /// Mixes `out.len() / 2` stereo frames starting at timeline sample `start`.
    /// Files that cannot be decoded are silent rather than stopping playback.
    pub fn mix(&mut self, start: i64, out: &mut [f32]) {
        out.fill(0.0);
        if self.next_start != Some(start) {
            // A jump: filters start again from silence.
            self.eq.clear();
            for p in self.plugins.values_mut().flatten() {
                let _ = p.reset();
            }
        }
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
            let crossings = qassa_timeline::crossings(track);
            for clip in &track.clips {
                let Some(asset) = self.timeline.assets.get(&clip.asset) else { continue };
                let audible = asset.has_audio && (track.kind == TrackKind::Audio || asset.kind == AssetKind::Video);
                if !audible || clip.volume <= 0.0 {
                    continue;
                }
                // A transition plays a little of each clip past the cut.
                let head = crossings.iter().find(|x| x.into.id == clip.id);
                let tail = crossings.iter().find(|x| x.out.id == clip.id);
                let clip_start = to_samples(clip.start, rate);
                let from = to_samples(head.map_or(clip.start, |x| x.start), rate);
                let until = to_samples(tail.map_or(clip.end(), |x| x.end()), rate);
                // Nothing before the start of the file.
                let first_src = to_samples(clip.source_in, rate) - clip_start;
                let speed = clip.speed;
                let earliest = clip_start - (to_samples(clip.source_in, rate) as f64 / speed).floor() as i64;
                let lo = from.max(start).max(earliest);
                let hi = until.min(start + frames);
                if lo >= hi {
                    continue;
                }
                let path = crate::voice::playback_path(asset, clip.clean_voice, clip.voice);
                // A cleaned copy already has the picked track and ears.
                let setup = if path == asset.path { AudioSetup { tracks: 0, ..asset.audio } } else { AudioSetup::default() };
                let decoder = self.decoders.entry((path.clone(), setup)).or_insert_with(|| AudioDecoder::open_with(&path, rate, setup).ok());
                let Some(decoder) = decoder else { continue };
                let n = ((hi - lo) * 2) as usize;
                self.scratch.resize(n, 0.0);
                if clip.ramp.is_some() {
                    if varispeed(decoder, clip, rate, lo, &mut self.scratch[..n]).is_err() {
                        continue;
                    }
                } else if speed == 1.0 {
                    if decoder.read(first_src + lo, &mut self.scratch[..n]).is_err() {
                        continue;
                    }
                } else if stretch(
                    decoder,
                    to_samples(clip.source_in, rate),
                    speed,
                    lo - clip_start,
                    &mut self.scratch[..n],
                    self.grain.entry(path.clone()).or_default(),
                )
                .is_err()
                {
                    continue;
                }
                let offset = ((lo - start) * 2) as usize;
                let gain = clip.volume;
                let sound = clip.sound.as_ref().filter(|s| !s.is_plain());
                if let Some(s) = sound.filter(|s| s.has_eq()) {
                    let rate = self.rate;
                    let eq = self.eq.entry(clip.id.clone()).or_insert_with(|| Eq::new(s.bass, s.treble, rate));
                    if eq.bass != s.bass || eq.treble != s.treble {
                        *eq = Eq::new(s.bass, s.treble, rate);
                    }
                    eq.run(&mut self.scratch[..n]);
                }
                for (i, u) in clip.plugins.iter().enumerate().filter(|(_, u)| !u.off) {
                    if qassa_plugins::manifest(&u.id).is_none_or(|m| m.kind != qassa_plugins::PluginKind::Audio) {
                        continue;
                    }
                    let slot = self.plugins.entry((clip.id.clone(), i, u.id.clone())).or_insert_with(|| qassa_plugins::Running::start(&u.id).ok());
                    if let Some(p) = slot {
                        if p.audio(&mut self.scratch[..n], rate, &u.values).is_err() {
                            *slot = None;
                        }
                    }
                }
                let (pan_l, pan_r) = sound.map_or((1.0, 1.0), |s| s.pan_gains());
                let window = |x: &qassa_timeline::Crossing| (to_samples(x.start, rate), to_samples(x.end(), rate));
                let (h0, h1) = head.map_or((0, 0), window);
                let (t0, t1) = tail.map_or((0, 0), window);
                // A few milliseconds of fade at each cut, so a waveform cut
                // mid-swing doesn't click. Not where the sound simply goes on
                // into the next piece of the same recording, nor in a transition.
                let edge = rate as i64 * EDGE_FADE_MS / 1000;
                let fade_in = head.is_none() && !track.clips.iter().any(|p| continues(p, clip));
                let fade_out = tail.is_none() && !track.clips.iter().any(|n| continues(clip, n));
                let clip_end = to_samples(clip.end(), rate);
                let target = if track.duck { &mut self.ducked } else { &mut *out };
                for (k, (o, s)) in target[offset..offset + n].iter_mut().zip(&self.scratch[..n]).enumerate() {
                    let at = lo + (k / 2) as i64;
                    let mut g = gain;
                    if let Some(x) = head.filter(|_| at >= h0 && at < h1) {
                        g *= x.weights((at - h0) as f32 / (h1 - h0).max(1) as f32).1;
                    }
                    if let Some(x) = tail.filter(|_| at >= t0 && at < t1) {
                        g *= x.weights((at - t0) as f32 / (t1 - t0).max(1) as f32).0;
                    }
                    g *= edge_gain(at, clip_start, clip_end, fade_in, fade_out, edge);
                    if let Some(snd) = sound {
                        let tl_t = Time((at as i128 * TICKS_PER_SECOND as i128 / rate as i128) as i64);
                        g *= snd.fade_gain(tl_t, clip.start, clip.end());
                        if !snd.keys.is_empty() {
                            g *= snd.key_gain(clip.source_at(tl_t));
                        }
                        g *= if k % 2 == 0 { pan_l } else { pan_r };
                    }
                    *o += s * g;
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

/// Nested clips sound as the clips inside them.
fn open_groups(tl: Timeline) -> Timeline {
    if tl.groups.is_empty() {
        tl
    } else {
        qassa_timeline::unfold_groups(&tl)
    }
}

/// A clip on a speed curve, like tape: the sound follows the picture's
/// speed, its pitch going down in slow motion and up when fast. Fills `out`
/// (stereo) from timeline sample `lo`.
fn varispeed(decoder: &mut AudioDecoder, clip: &qassa_timeline::Clip, rate: u32, lo: i64, out: &mut [f32]) -> qassa_media::MediaResult<()> {
    const STEP: usize = 256;
    let frames = out.len() / 2;
    let at = |k: usize| {
        let t = Time(((lo + k as i64) as i128 * TICKS_PER_SECOND as i128 / rate as i128) as i64);
        clip.source_at(t).0 as f64 * rate as f64 / TICKS_PER_SECOND as f64
    };
    let mut buf = Vec::new();
    let mut k = 0;
    while k < frames {
        let len = STEP.min(frames - k);
        let (a, b) = (at(k), at(k + len));
        let first = a.min(b).floor() as i64 - 1;
        let count = (a.max(b).ceil() as i64 - first + 3).max(2) as usize;
        buf.resize(count * 2, 0.0);
        decoder.read(first.max(0), &mut buf)?;
        for j in 0..len {
            let p = a + (b - a) * j as f64 / len as f64 - first.max(0) as f64;
            let i = (p.floor().max(0.0) as usize).min(count - 2);
            let f = (p - i as f64).clamp(0.0, 1.0) as f32;
            for c in 0..2 {
                out[(k + j) * 2 + c] = buf[i * 2 + c] * (1.0 - f) + buf[(i + 1) * 2 + c] * f;
            }
        }
        k += len;
    }
    Ok(())
}

/// How long the fade at each audio cut is: short enough to hear as a cut,
/// long enough to stop the click.
pub const EDGE_FADE_MS: i64 = 5;

/// True when `next` plays on straight from `prev`: same file, same speed
/// and sound settings, picking up exactly where `prev` stops.
fn continues(prev: &qassa_timeline::Clip, next: &qassa_timeline::Clip) -> bool {
    prev.id != next.id
        && prev.end() == next.start
        && prev.asset == next.asset
        && prev.speed == next.speed
        && prev.ramp == next.ramp
        && prev.clean_voice == next.clean_voice
        && prev.voice == next.voice
        && prev.source_in + prev.scaled(prev.duration) == next.source_in
}

/// The gain at sample `at` from the fades at a clip's edges (`edge` samples
/// long): rising from the start, falling to the end.
fn edge_gain(at: i64, start: i64, end: i64, fade_in: bool, fade_out: bool, edge: i64) -> f32 {
    if edge <= 0 {
        return 1.0;
    }
    let mut g = 1.0;
    if fade_in && at >= start && at < start + edge {
        g *= (at - start + 1) as f32 / (edge + 1) as f32;
    }
    if fade_out && at < end && at >= end - edge {
        g *= (end - at) as f32 / (edge + 1) as f32;
    }
    g
}

/// Grain length and hop for changing speed without changing pitch (about
/// 32 ms and 16 ms at 48 kHz), and how far each grain may slide to line up
/// with the one before (about 7 ms).
const GRAIN: i64 = 1536;
const HOP: i64 = GRAIN / 2;
const SEEK: i64 = 336;

/// Fills `out` (stereo) with the clip's sound at `speed`, starting `at`
/// samples after the clip starts (negative inside a transition): waveform
/// similarity overlap-add, so voices keep their pitch. Grains sit at fixed
/// places counted from the clip start, so any block gives the same sound as
/// a longer one would.
fn stretch(decoder: &mut AudioDecoder, src0: i64, speed: f64, at: i64, out: &mut [f32], win: &mut Window) -> qassa_media::MediaResult<()> {
    let n = (out.len() / 2) as i64;
    out.fill(0.0);
    let first = (at - GRAIN).div_euclid(HOP) + 1;
    let last = (at + n - 1).div_euclid(HOP);
    let centre = |k: i64| src0 + ((k * HOP) as f64 * speed).round() as i64;
    // One read covers every grain, its search room and the previous grain's continuation.
    let lo = centre(first - 1) - SEEK;
    let hi = centre(last) + GRAIN + SEEK + HOP;
    win.fill(decoder, lo, hi)?;
    if win.speed != speed || win.src0 != src0 {
        win.speed = speed;
        win.src0 = src0;
        win.placed.clear();
    }
    let (wlo, buf) = (win.lo, win.data.clone());
    let mono = |i: i64| -> f32 {
        let j = ((i - wlo) as usize) * 2;
        buf[j] + buf[j + 1]
    };
    let window = |i: i64| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / GRAIN as f32).cos();
    for k in first..=last {
        let from = match win.placed(k) {
            Some(f) => f,
            None => {
                // Line this grain up with where the previous one carries on.
                let follow = win.placed(k - 1).unwrap_or_else(|| centre(k - 1)) + HOP;
                let base = centre(k);
                let (mut best, mut best_score) = (0i64, f32::MIN);
                let mut d = -SEEK;
                while d <= SEEK {
                    let mut score = 0.0;
                    let mut i = 0;
                    while i < HOP {
                        score += mono(base + d + i) * mono(follow + i);
                        i += 2;
                    }
                    if score > best_score {
                        best_score = score;
                        best = d;
                    }
                    d += 1;
                }
                win.place(k, base + best);
                base + best
            }
        };
        let o0 = k * HOP - at;
        for i in 0..GRAIN {
            let o = o0 + i;
            if o < 0 || o >= n {
                continue;
            }
            let w = window(i);
            let j = ((from + i - wlo) as usize) * 2;
            out[o as usize * 2] += buf[j] * w;
            out[o as usize * 2 + 1] += buf[j + 1] * w;
        }
    }
    Ok(())
}

/// A stretch of a file's sound kept between blocks, so playing forward only
/// decodes what is new (grains overlap, and the decoder hands samples out once).
#[derive(Default)]
pub(crate) struct Window {
    lo: i64,
    data: Vec<f32>,
    /// Where recent grains were taken from (grain number, source sample):
    /// each lines up with the one before, so playing on stays seamless.
    placed: std::collections::VecDeque<(i64, i64)>,
    speed: f64,
    src0: i64,
}

impl Window {
    fn placed(&self, k: i64) -> Option<i64> {
        self.placed.iter().find(|(g, _)| *g == k).map(|(_, f)| *f)
    }

    fn place(&mut self, k: i64, from: i64) {
        // A jump back or ahead starts a new run of grains.
        if self.placed.back().is_some_and(|(g, _)| *g != k - 1) {
            self.placed.clear();
        }
        self.placed.push_back((k, from));
        while self.placed.len() > 64 {
            self.placed.pop_front();
        }
    }

    fn end(&self) -> i64 {
        self.lo + (self.data.len() / 2) as i64
    }

    /// Makes sure samples `lo..hi` are held (silence before the file starts).
    fn fill(&mut self, decoder: &mut AudioDecoder, lo: i64, hi: i64) -> qassa_media::MediaResult<()> {
        if self.data.is_empty() || lo < self.lo || lo > self.end() {
            self.lo = lo;
            self.data.clear();
        } else {
            let drop = ((lo - self.lo) as usize * 2).min(self.data.len());
            self.data.drain(..drop);
            self.lo = lo;
        }
        let have = self.end();
        if hi > have {
            let old = self.data.len();
            self.data.resize(old + ((hi - have) as usize) * 2, 0.0);
            // The decoder cannot read before the file; those samples stay silent.
            let from = have.max(0);
            if hi > from {
                let skip = ((from - have) as usize) * 2;
                decoder.read(from, &mut self.data[old + skip..])?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::Clip;

    #[test]
    fn cuts_fade_in_and_out_but_straight_continuations_do_not() {
        // 5 samples of fade at 1 kHz.
        assert!(edge_gain(0, 0, 100, true, true, 5) < 0.2);
        assert_eq!(edge_gain(50, 0, 100, true, true, 5), 1.0);
        assert!(edge_gain(99, 0, 100, true, true, 5) < 0.2);
        assert_eq!(edge_gain(0, 0, 100, false, false, 5), 1.0);
        assert!(edge_gain(2, 0, 100, true, false, 5) < edge_gain(4, 0, 100, true, false, 5));

        let a = Clip::new("a", "file", Time::ZERO, Time::ZERO, Time::from_seconds(2.0));
        // Split at 2 s: the second half picks up where the first stopped.
        let b = Clip::new("b", "file", Time::from_seconds(2.0), Time::from_seconds(2.0), Time::from_seconds(1.0));
        assert!(continues(&a, &b));
        // A cut: something was removed between them.
        let c = Clip::new("c", "file", Time::from_seconds(2.0), Time::from_seconds(3.0), Time::from_seconds(1.0));
        assert!(!continues(&a, &c));
        let other = Clip::new("d", "other", Time::from_seconds(2.0), Time::from_seconds(2.0), Time::from_seconds(1.0));
        assert!(!continues(&a, &other));
    }
}
