//! Original background music, written on the spot to fit a video.
//!
//! Instead of a library of fixed tracks that have to be cut and faded, each
//! piece is composed for the video's exact length: the tempo is nudged so a
//! whole number of bars fits, and the last chord lands on the last frame. The
//! same mood, length and seed always give the same music, and nobody else's
//! rights are involved, so it is safe to post anywhere.
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

pub mod sfx;
mod synth;
use synth::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mood {
    /// Slow, warm keys and a soft swung beat.
    Chill,
    /// Bright plucks and a four-on-the-floor beat.
    Upbeat,
    /// Big chords, rolling piano, a build.
    Inspiring,
    /// Maqam Hijaz on an oud-like string, darbuka in maqsum.
    Arabic,
    /// Pads and bells, no drums: for talking.
    Calm,
    /// Frame drum and darbuka only, no tuned instruments.
    Drums,
}

impl Mood {
    pub const ALL: [Mood; 6] = [Mood::Chill, Mood::Upbeat, Mood::Inspiring, Mood::Arabic, Mood::Calm, Mood::Drums];

    fn tempo(self) -> f32 {
        match self {
            Mood::Chill => 80.0,
            Mood::Upbeat => 116.0,
            Mood::Inspiring => 86.0,
            Mood::Arabic => 96.0,
            Mood::Calm => 68.0,
            Mood::Drums => 100.0,
        }
    }
}

/// A stereo piece (interleaved left, right) `seconds` long at `rate` samples a second.
pub fn compose(mood: Mood, seconds: f32, seed: u64, rate: u32) -> Vec<f32> {
    let seconds = seconds.clamp(2.0, 20.0 * 60.0);
    let mut song = Song::new(mood, seconds, seed, rate as f32);
    song.write();
    song.finish()
}

/// Whole bars that fit, and the tempo that makes them fit exactly.
pub fn fit_tempo(target_bpm: f32, seconds: f32) -> (usize, f32) {
    let bar = 4.0 * 60.0 / target_bpm;
    let bars = ((seconds / bar).round() as usize).max(2);
    (bars, bars as f32 * 4.0 * 60.0 / seconds)
}

/// 16-bit PCM WAV bytes for interleaved stereo samples.
pub fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Small deterministic random numbers (SplitMix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[(self.next() % xs.len() as u64) as usize]
    }
    fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

fn hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

// Chords as semitones above the key note.
const I: &[i32] = &[0, 4, 7];
const IV: &[i32] = &[5, 9, 12];
const V: &[i32] = &[7, 11, 14];
const VI: &[i32] = &[9, 12, 16];
const I7: &[i32] = &[0, 4, 7, 11];
const II7: &[i32] = &[2, 5, 9, 12];
const III7: &[i32] = &[4, 7, 11, 14];
const IV7: &[i32] = &[5, 9, 12, 16];
const V7: &[i32] = &[7, 11, 14, 17];
const VI7: &[i32] = &[9, 12, 16, 19];
/// Maqam Hijaz on its tonic: D Eb F# G A Bb C.
const HIJAZ: [i32; 7] = [0, 1, 4, 5, 7, 8, 10];

/// Which part of the piece a bar is in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Intro,
    Main,
    /// Drums drop out for a moment in longer pieces.
    Break,
    /// The bar before the end: everything, with a lift.
    Lift,
    /// The final chord, ringing out to the last frame.
    End,
}

struct Song {
    mood: Mood,
    rate: f32,
    len: usize,
    bars: usize,
    beat: f32,
    key: f32,
    prog: Vec<&'static [i32]>,
    rng: Rng,
    dry: Vec<f32>,
    wet: Vec<f32>,
}

impl Song {
    fn new(mood: Mood, seconds: f32, seed: u64, rate: f32) -> Song {
        let mut rng = Rng(seed ^ (mood as u64).wrapping_mul(0x1234_5678_9ABC));
        let (bars, _bpm) = fit_tempo(mood.tempo(), seconds);
        let key = match mood {
            Mood::Arabic | Mood::Drums => 50.0, // D
            _ => *rng.pick(&[48.0, 50.0, 52.0, 53.0, 55.0, 57.0]),
        };
        let prog: Vec<&'static [i32]> = match mood {
            Mood::Chill => rng.pick(&[[IV7, III7, II7, I7], [II7, V7, I7, VI7], [I7, VI7, II7, V7]]).to_vec(),
            Mood::Upbeat => rng.pick(&[[I, V, VI, IV], [VI, IV, I, V], [I, IV, VI, V]]).to_vec(),
            Mood::Inspiring => rng.pick(&[[VI, IV, I, V], [I, V, VI, IV], [IV, I, V, VI]]).to_vec(),
            Mood::Calm => rng.pick(&[[I7, IV7, VI7, IV7], [I7, III7, IV7, II7]]).to_vec(),
            Mood::Arabic => vec![&[0, 4, 7], &[0, 4, 7], &[5, 8, 12], &[-2, 1, 5]],
            Mood::Drums => vec![I],
        };
        let len = (seconds * rate) as usize;
        Song { mood, rate, len, bars, beat: seconds / (bars as f32 * 4.0), key, prog, rng, dry: vec![0.0; len * 2], wet: vec![0.0; len * 2] }
    }

    fn part(&self, bar: usize) -> Part {
        let n = self.bars;
        if bar + 1 == n {
            Part::End
        } else if bar + 2 == n && n >= 6 {
            Part::Lift
        } else if bar < if n >= 8 { 2 } else { 1 } && n >= 4 {
            Part::Intro
        } else if n >= 16 && (n / 2..n / 2 + 2).contains(&bar) {
            Part::Break
        } else {
            Part::Main
        }
    }

    fn at(&self, bar: usize, beat: f32) -> usize {
        ((bar as f32 * 4.0 + beat) * self.beat * self.rate) as usize
    }

    fn jitter(&mut self) -> f32 {
        (self.rng.unit() - 0.5) * 0.01
    }

    fn chord(&self, bar: usize) -> &'static [i32] {
        if bar + 1 == self.bars {
            // Home at the end.
            return match self.mood {
                Mood::Chill | Mood::Calm => I7,
                _ => I,
            };
        }
        self.prog[bar % self.prog.len()]
    }

    /// Adds a sound starting at sample `at`, panned (-1 left .. 1 right),
    /// with `send` of it going to the room.
    fn put(&mut self, at: usize, sound: &[f32], gain: f32, pan: f32, send: f32) {
        let (l, r) = (((1.0 - pan) * 0.5).sqrt() * gain, ((1.0 + pan) * 0.5).sqrt() * gain);
        for (i, s) in sound.iter().enumerate() {
            let j = at + i;
            if j >= self.len {
                break;
            }
            self.dry[j * 2] += s * l;
            self.dry[j * 2 + 1] += s * r;
            self.wet[j * 2] += s * l * send;
            self.wet[j * 2 + 1] += s * r * send;
        }
    }

    fn secs(&self, beats: f32) -> f32 {
        beats * self.beat
    }

    fn write(&mut self) {
        for bar in 0..self.bars {
            let part = self.part(bar);
            let chord = self.chord(bar);
            match self.mood {
                Mood::Chill => self.chill(bar, part, chord),
                Mood::Upbeat => self.upbeat(bar, part, chord),
                Mood::Inspiring => self.inspiring(bar, part, chord),
                Mood::Arabic => self.arabic(bar, part, chord),
                Mood::Calm => self.calm(bar, part, chord),
                Mood::Drums => self.drums(bar, part),
            }
        }
        if self.mood == Mood::Arabic {
            self.oud_melody();
        }
    }

    fn end_chord(&mut self, bar: usize, chord: &[i32], octave: f32, voice: fn(f32, f32, f32) -> Vec<f32>, gain: f32) {
        let rest = self.len.saturating_sub(self.at(bar, 0.0)) as f32 / self.rate;
        for (k, n) in chord.iter().enumerate() {
            let s = voice(hz(self.key + octave + *n as f32), rest, self.rate);
            let at = self.at(bar, 0.0) + k * (self.rate * 0.012) as usize;
            self.put(at, &s, gain, (k as f32 - 1.0) * 0.3, 0.5);
        }
    }

    fn chill(&mut self, bar: usize, part: Part, chord: &'static [i32]) {
        let rate = self.rate;
        if part == Part::End {
            self.end_chord(bar, chord, 12.0, keys, 0.16);
            self.put(self.at(bar, 0.0), &bass(hz(self.key - 12.0), self.secs(4.0), rate), 0.35, 0.0, 0.05);
            return;
        }
        // Keys: on 1 and on the "and" of 2, swung.
        for &(b, len, g) in &[(0.0, 1.6, 0.14), (1.67, 2.2, 0.11)] {
            for (k, n) in chord.iter().enumerate() {
                let j = self.jitter();
                let s = keys(hz(self.key + 12.0 + *n as f32), self.secs(len), rate);
                let at = self.at(bar, b + j + k as f32 * 0.02);
                self.put(at, &s, g, (k as f32 - 1.5) * 0.25, 0.4);
            }
        }
        if part == Part::Intro {
            return;
        }
        let root = hz(self.key - 12.0 + chord[0] as f32);
        for &(b, len) in &[(0.0, 1.4), (2.67, 1.2)] {
            let s = bass(root, self.secs(len), rate);
            self.put(self.at(bar, b), &s, 0.32, 0.0, 0.05);
        }
        if part == Part::Break {
            return;
        }
        for &b in &[0.0, 2.5] {
            self.put(self.at(bar, b), &kick(rate, 0.8), 0.5, 0.0, 0.02);
        }
        for &b in &[1.0, 3.0] {
            self.put(self.at(bar, b + 0.02), &snare(rate, 0.6), 0.22, 0.05, 0.25);
        }
        for i in 0..8 {
            // Swing: the off-beats come late.
            let b = (i / 2) as f32 + if i % 2 == 1 { 0.67 } else { 0.0 };
            let g = if i % 2 == 1 { 0.05 } else { 0.08 };
            let s = hat(rate, 0.035, self.rng.next());
            self.put(self.at(bar, b), &s, g, 0.3, 0.05);
        }
    }

    fn upbeat(&mut self, bar: usize, part: Part, chord: &'static [i32]) {
        let rate = self.rate;
        let bar_len = self.secs(4.0);
        if part == Part::End {
            self.end_chord(bar, chord, 12.0, pad, 0.07);
            self.put(self.at(bar, 0.0), &kick(rate, 1.0), 0.55, 0.0, 0.02);
            self.put(self.at(bar, 0.0), &bass(hz(self.key - 12.0), self.secs(3.0), rate), 0.3, 0.0, 0.0);
            return;
        }
        for (k, n) in chord.iter().enumerate() {
            let s = pad(hz(self.key + 12.0 + *n as f32), bar_len, rate);
            self.put(self.at(bar, 0.0), &s, 0.045, (k as f32 - 1.0) * 0.5, 0.5);
        }
        // Plucked arpeggio in eighths: up through the chord and back.
        let order = [0usize, 1, 2, 1, 0, 1, 2, 1];
        for (i, &o) in order.iter().enumerate() {
            let up = if i >= 4 && bar % 2 == 1 { 12.0 } else { 0.0 };
            let f = hz(self.key + 24.0 + chord[o % chord.len()] as f32 + up);
            let s = pluck(f, self.secs(1.0), rate, 0.6, self.rng.next());
            let r1 = self.jitter();
            let at = self.at(bar, i as f32 * 0.5 + r1);
            self.put(at, &s, 0.13, if i % 2 == 0 { -0.35 } else { 0.35 }, 0.35);
        }
        if part == Part::Intro {
            return;
        }
        let root = hz(self.key - 12.0 + chord[0] as f32);
        for i in 0..8 {
            let s = bass(root * if i % 4 == 3 { 2.0 } else { 1.0 }, self.secs(0.45), rate);
            self.put(self.at(bar, i as f32 * 0.5), &s, 0.28, 0.0, 0.0);
        }
        if part == Part::Break {
            return;
        }
        for b in 0..4 {
            self.put(self.at(bar, b as f32), &kick(rate, 1.0), 0.55, 0.0, 0.02);
            let s = hat(rate, 0.09, self.rng.next());
            self.put(self.at(bar, b as f32 + 0.5), &s, 0.09, 0.25, 0.1);
        }
        for &b in &[1.0, 3.0] {
            let r1 = self.rng.next();
            self.put(self.at(bar, b), &clap(rate, r1), 0.26, -0.05, 0.3);
        }
        if part == Part::Lift {
            for i in 0..8 {
                let at = self.at(bar, 2.0 + i as f32 * 0.25);
                self.put(at, &snare(rate, 0.3 + i as f32 * 0.08), 0.12 + i as f32 * 0.02, 0.0, 0.2);
            }
        }
    }

    fn inspiring(&mut self, bar: usize, part: Part, chord: &'static [i32]) {
        let rate = self.rate;
        let bar_len = self.secs(4.0);
        if part == Part::End {
            self.end_chord(bar, chord, 0.0, pad, 0.08);
            self.end_chord(bar, chord, 12.0, piano, 0.12);
            self.put(self.at(bar, 0.0), &bass(hz(self.key - 24.0), self.secs(4.0), rate), 0.3, 0.0, 0.1);
            self.put(self.at(bar, 0.0), &tom(rate, 70.0), 0.4, 0.0, 0.4);
            return;
        }
        for (k, n) in chord.iter().enumerate() {
            let s = pad(hz(self.key + *n as f32), bar_len + 0.3, rate);
            self.put(self.at(bar, 0.0), &s, 0.06, (k as f32 - 1.0) * 0.6, 0.6);
        }
        // Rolling piano: root, fifth, octave, tenth.
        let pattern = [0, 7, 12, 16, 12, 7, 12, 16];
        let third = chord[1] - chord[0];
        for (i, &p) in pattern.iter().enumerate() {
            let p = if p == 16 { 12 + third } else { p };
            let f = hz(self.key + 12.0 + (chord[0] + p) as f32);
            let s = piano(f, self.secs(1.2), rate);
            let r1 = self.jitter();
            let at = self.at(bar, i as f32 * 0.5 + r1);
            let g = if i % 2 == 0 { 0.12 } else { 0.09 };
            self.put(at, &s, g, (i as f32 / 7.0 - 0.5) * 0.6, 0.45);
        }
        if part == Part::Intro {
            return;
        }
        let s = bass(hz(self.key - 24.0 + chord[0] as f32), bar_len, rate);
        self.put(self.at(bar, 0.0), &s, 0.3, 0.0, 0.1);
        // The beat grows in through the piece.
        let grown = bar as f32 / self.bars as f32;
        if part != Part::Break && grown > 0.3 {
            self.put(self.at(bar, 0.0), &kick(rate, 0.9), 0.5, 0.0, 0.1);
            self.put(self.at(bar, 2.0), &tom(rate, 90.0), 0.3, 0.1, 0.4);
            if grown > 0.55 {
                self.put(self.at(bar, 2.5), &kick(rate, 0.7), 0.35, 0.0, 0.1);
                for &b in &[1.0, 3.0] {
                    self.put(self.at(bar, b), &snare(rate, 0.8), 0.2, 0.0, 0.5);
                }
            }
        }
        if part == Part::Lift {
            let s = riser(self.secs(4.0), rate, self.rng.next());
            self.put(self.at(bar, 0.0), &s, 0.12, 0.0, 0.5);
        }
    }

    fn arabic(&mut self, bar: usize, part: Part, chord: &'static [i32]) {
        let rate = self.rate;
        let bar_len = self.secs(4.0);
        // A soft drone on the tonic and fifth throughout.
        for (k, n) in [0, 7, 12].iter().enumerate() {
            let s = pad(hz(self.key - 12.0 + *n as f32), bar_len + 0.2, rate);
            self.put(self.at(bar, 0.0), &s, 0.035, (k as f32 - 1.0) * 0.5, 0.5);
        }
        if part == Part::End {
            self.end_chord(bar, chord, 0.0, oud_long, 0.2);
            self.put(self.at(bar, 0.0), &doum(rate), 0.6, 0.0, 0.15);
            return;
        }
        let s = pluck(hz(self.key - 12.0 + chord[0] as f32), self.secs(2.0), rate, 0.35, self.rng.next());
        self.put(self.at(bar, 0.0), &s, 0.22, -0.1, 0.2);
        if part == Part::Intro || part == Part::Break {
            for i in 0..8 {
                let s = riq(rate, self.rng.next());
                self.put(self.at(bar, i as f32 * 0.5), &s, if i % 2 == 0 { 0.07 } else { 0.04 }, 0.35, 0.15);
            }
            return;
        }
        self.maqsum(bar, part == Part::Lift);
    }

    /// Darbuka in maqsum: DOUM tek - tek DOUM - tek -, with riq jingles.
    fn maqsum(&mut self, bar: usize, fill: bool) {
        let rate = self.rate;
        let hits: [(f32, u8); 5] = [(0.0, b'D'), (0.5, b'T'), (1.5, b'T'), (2.0, b'D'), (3.0, b'T')];
        for (b, h) in hits {
            let r1 = self.jitter();
            let at = self.at(bar, b + r1 * 0.5);
            if h == b'D' {
                self.put(at, &doum(rate), 0.62, 0.0, 0.12);
            } else {
                let r1 = self.rng.next();
                self.put(at, &tek(rate, r1), 0.3, 0.15, 0.15);
            }
        }
        // Small "ka" ornaments between, more of them in a fill.
        for i in 0..16 {
            let b = i as f32 * 0.25;
            if hits.iter().any(|(x, _)| (*x - b).abs() < 0.01) {
                continue;
            }
            if self.rng.chance(if fill { 0.75 } else { 0.25 }) {
                let s = tek(rate, self.rng.next());
                self.put(self.at(bar, b), &s, 0.11, -0.15, 0.1);
            }
        }
        for i in 0..8 {
            let s = riq(rate, self.rng.next());
            self.put(self.at(bar, i as f32 * 0.5), &s, if i % 2 == 0 { 0.06 } else { 0.035 }, 0.4, 0.15);
        }
    }

    /// An oud line in Hijaz: two-bar phrases, each said twice, the second
    /// time with a different ending, always coming home to the tonic.
    fn oud_melody(&mut self) {
        let rate = self.rate;
        let first = if self.bars >= 8 { 2 } else { 1 };
        let last = self.bars.saturating_sub(1);
        let mut bar = first;
        while bar + 1 < last {
            if self.part(bar) == Part::Break {
                bar += 1;
                continue;
            }
            // A motif of steps through the maqam (in eighths; None = rest).
            let mut deg: i32 = *self.rng.pick(&[0, 2, 4]);
            let mut motif: Vec<Option<i32>> = Vec::new();
            for i in 0..16 {
                if i % 4 == 3 && self.rng.chance(0.4) {
                    motif.push(None);
                    continue;
                }
                deg = (deg + *self.rng.pick(&[-1, -1, 1, 1, 2, -2, 0])).clamp(-2, 9);
                motif.push(Some(deg));
            }
            for rep in 0..2 {
                let start = bar + rep * 2;
                if start + 1 >= last {
                    break;
                }
                for (i, d) in motif.iter().enumerate() {
                    let mut d = match d {
                        Some(d) => *d,
                        None => continue,
                    };
                    // The second time, the phrase falls home.
                    if rep == 1 && i >= 12 {
                        d = (15 - i as i32).max(0);
                    }
                    let oct = d.div_euclid(7);
                    let semi = HIJAZ[d.rem_euclid(7) as usize] + 12 * oct;
                    let f = hz(self.key + 12.0 + semi as f32);
                    let b = start as f32 * 4.0 + i as f32 * 0.5;
                    let s = pluck(f, self.secs(0.9), rate, 0.5, self.rng.next());
                    let at = ((b + self.jitter()) * self.beat * self.rate) as usize;
                    self.put(at, &s, 0.2, 0.15, 0.3);
                    // Oud players double longer notes with a quick tremolo.
                    if i % 4 == 0 && self.rng.chance(0.3) {
                        let at = ((b + 0.25) * self.beat * self.rate) as usize;
                        self.put(at, &s, 0.1, 0.15, 0.3);
                    }
                }
            }
            bar += 4;
        }
    }

    fn calm(&mut self, bar: usize, part: Part, chord: &'static [i32]) {
        let rate = self.rate;
        let bar_len = self.secs(4.0);
        if part == Part::End {
            self.end_chord(bar, chord, 0.0, pad, 0.08);
            let s = bell(hz(self.key + 24.0), self.secs(4.0), rate);
            self.put(self.at(bar, 0.0), &s, 0.08, 0.2, 0.7);
            return;
        }
        for (k, n) in chord.iter().enumerate() {
            let s = pad(hz(self.key + *n as f32), bar_len + 0.5, rate);
            self.put(self.at(bar, 0.0), &s, 0.065, (k as f32 - 1.5) * 0.4, 0.6);
        }
        let s = bass(hz(self.key - 12.0 + chord[0] as f32), bar_len, rate);
        self.put(self.at(bar, 0.0), &s, 0.18, 0.0, 0.2);
        // A few bells on chord notes.
        for b in 0..4 {
            if self.rng.chance(if part == Part::Intro { 0.2 } else { 0.45 }) {
                let n = *self.rng.pick(chord);
                let s = bell(hz(self.key + 24.0 + n as f32), self.secs(3.0), rate);
                let pan = self.rng.unit() - 0.5;
                let r1 = self.rng.unit();
                self.put(self.at(bar, b as f32 + 0.5 * (r1 > 0.5) as i32 as f32), &s, 0.05, pan, 0.7);
            }
        }
    }

    fn drums(&mut self, bar: usize, part: Part) {
        let rate = self.rate;
        if part == Part::End {
            self.put(self.at(bar, 0.0), &doum(rate), 0.65, 0.0, 0.2);
            let r1 = self.rng.next();
            self.put(self.at(bar, 0.0), &frame_drum(rate, r1), 0.5, 0.0, 0.3);
            return;
        }
        // The frame drum (daf) carries the pulse; darbuka joins after the intro.
        for b in 0..4 {
            let s = frame_drum(rate, self.rng.next());
            self.put(self.at(bar, b as f32), &s, if b % 2 == 0 { 0.5 } else { 0.32 }, -0.1, 0.25);
        }
        for &b in &[1.5, 3.5] {
            let s = frame_drum(rate, self.rng.next());
            self.put(self.at(bar, b), &s, 0.2, -0.1, 0.25);
        }
        if part == Part::Intro {
            return;
        }
        if part != Part::Break {
            self.maqsum(bar, part == Part::Lift);
        }
        for &b in &[1.0, 3.0] {
            let r1 = self.rng.next();
            self.put(self.at(bar, b), &clap(rate, r1), 0.14, 0.2, 0.3);
        }
    }

    fn finish(self) -> Vec<f32> {
        let mut out = self.dry;
        let room = reverb(&self.wet, self.rate);
        for (o, w) in out.iter_mut().zip(room) {
            *o += w * 0.35;
        }
        let len = self.len;
        // Fade in a touch and out to silence exactly at the end.
        let fade_in = (0.02 * self.rate) as usize;
        let fade_out = ((1.2 * self.rate) as usize).min(len / 3);
        for i in 0..len {
            let mut g = 1.0;
            if i < fade_in {
                g *= i as f32 / fade_in as f32;
            }
            if i + fade_out > len {
                let x = (len - i) as f32 / fade_out as f32;
                g *= x * x;
            }
            out[i * 2] *= g;
            out[i * 2 + 1] *= g;
        }
        // Voiced for small speakers: laptops and phones play almost nothing
        // under about 200 Hz, so bass-heavy music under a voice sounded like
        // no music at all. Less low end, more of the notes in the middle.
        speaker_voicing(&mut out, self.rate);
        // Level by loudness, not by the loudest peak, so every mood sits at
        // the same level under a voice; a soft clip keeps the peaks round.
        let level = (out.iter().map(|s| s * s).sum::<f32>() / out.len().max(1) as f32).sqrt().max(1e-6);
        let k = TARGET_RMS / level;
        for s in out.iter_mut() {
            *s = (*s * k).tanh();
        }
        let peak = out.iter().fold(0f32, |m, s| m.max(s.abs())).max(1e-6);
        let k = 0.79 / peak;
        for s in out.iter_mut() {
            *s *= k;
        }
        out
    }
}

/// How loud a finished piece is on average (about -15 dBFS), before its
/// peaks are capped at 0.79.
const TARGET_RMS: f32 = 0.18;

/// Turns the low end down below about 200 Hz and lifts the middle and top
/// a little, so the music is heard on laptop and phone speakers.
fn speaker_voicing(buf: &mut [f32], rate: f32) {
    let mut low = [shelf(false, 200.0, -12.0, rate); 2];
    let mut high = [shelf(true, 2000.0, 5.0, rate); 2];
    for fr in buf.as_chunks_mut::<2>().0 {
        for (ch, v) in fr.iter_mut().enumerate() {
            *v = high[ch].run(low[ch].run(*v));
        }
    }
}

/// A shelf filter (RBJ cookbook, slope 1), one per channel.
#[derive(Clone, Copy)]
struct Shelf {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

fn shelf(high: bool, freq: f32, db: f32, rate: f32) -> Shelf {
    let a = 10f32.powf(db / 40.0);
    let w = TAU * freq / rate;
    let (sin, cos) = w.sin_cos();
    let sq = 2.0 * a.sqrt() * (sin / 2.0 * 2f32.sqrt());
    let s = if high { -1.0 } else { 1.0 };
    let b0 = a * ((a + 1.0) - s * (a - 1.0) * cos + sq);
    let b1 = 2.0 * s * a * ((a - 1.0) - s * (a + 1.0) * cos);
    let b2 = a * ((a + 1.0) - s * (a - 1.0) * cos - sq);
    let a0 = (a + 1.0) + s * (a - 1.0) * cos + sq;
    let a1 = -2.0 * s * ((a - 1.0) + s * (a + 1.0) * cos);
    let a2 = (a + 1.0) + s * (a - 1.0) * cos - sq;
    Shelf { b: [b0 / a0, b1 / a0, b2 / a0], a: [a1 / a0, a2 / a0], z: [0.0; 2] }
}

impl Shelf {
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// One cycle of a sine, for quick lookups.
pub(crate) fn sine_table() -> &'static [f32] {
    use std::sync::OnceLock;
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| (0..4096).map(|i| (i as f32 / 4096.0 * TAU).sin()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn the_tempo_is_nudged_so_whole_bars_fit() {
        let (bars, bpm) = fit_tempo(80.0, 30.0);
        assert_eq!(bars, 10);
        assert!((bpm - 80.0).abs() < 1.0);
        let (bars, bpm) = fit_tempo(116.0, 47.3);
        assert!((bars as f32 * 4.0 * 60.0 / bpm - 47.3).abs() < 1e-3);
    }

    #[test]
    fn every_mood_fills_the_length_and_ends_in_silence() {
        for mood in Mood::ALL {
            let rate = 24_000;
            let x = compose(mood, 12.0, 7, rate);
            assert_eq!(x.len(), 12 * rate as usize * 2, "{mood:?}");
            assert!(x.iter().all(|s| s.is_finite() && s.abs() <= 0.8), "{mood:?}");
            let sec = rate as usize * 2;
            for s in 0..10 {
                assert!(rms(&x[s * sec..(s + 1) * sec]) > 0.02, "{mood:?} has sound in second {s}");
            }
            let tail = &x[x.len() - 200..];
            assert!(tail.iter().all(|s| s.abs() < 0.01), "{mood:?} ends quietly");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_music_and_another_seed_does_not() {
        let a = compose(Mood::Chill, 6.0, 1, 16_000);
        assert_eq!(a, compose(Mood::Chill, 6.0, 1, 16_000));
        assert_ne!(a, compose(Mood::Chill, 6.0, 2, 16_000));
    }

    #[test]
    fn writing_three_minutes_is_quick() {
        let t = std::time::Instant::now();
        let x = compose(Mood::Upbeat, 180.0, 3, 48_000);
        assert_eq!(x.len(), 180 * 48_000 * 2);
        assert!(t.elapsed().as_secs_f32() < 6.0, "{:?}", t.elapsed());
    }

    #[test]
    fn wav_has_a_proper_header() {
        let w = wav(&[0.0, 0.5, -0.5, 1.0], 48_000);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(w.len(), 44 + 8);
        assert_eq!(i16::from_le_bytes([w[46], w[47]]), 16383);
    }
}
