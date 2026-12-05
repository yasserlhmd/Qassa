//! The instruments: each makes one note as a mono buffer.
use super::sine_table;

#[inline]
fn sin1(phase: f32) -> f32 {
    // phase in cycles.
    let t = sine_table();
    let p = phase - phase.floor();
    let x = p * 4096.0;
    let i = x as usize & 4095;
    let f = x - x.floor();
    t[i] + (t[(i + 1) & 4095] - t[i]) * f
}

struct Noise(u64);

impl Noise {
    fn new(seed: u64) -> Noise {
        Noise(seed | 1)
    }
    #[inline]
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }
}

fn samples(dur: f32, rate: f32) -> usize {
    (dur.max(0.01) * rate) as usize
}

/// Attack, then hold, with a release over the last `rel` seconds.
#[inline]
fn ar(t: f32, dur: f32, att: f32, rel: f32) -> f32 {
    let a = if t < att { t / att } else { 1.0 };
    let r = if t > dur - rel { ((dur - t) / rel).max(0.0) } else { 1.0 };
    a * r
}

/// An electric-piano tone (two-operator FM with a fading bell).
pub fn keys(f: f32, dur: f32, rate: f32) -> Vec<f32> {
    let n = samples(dur, rate);
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let index = 1.6 * (-t * 3.0).exp() + 0.3;
            let m = sin1(f * t) * index;
            let body = sin1(f * t + m / std::f32::consts::TAU);
            let tine = sin1(f * 7.0 * t) * 0.12 * (-t * 9.0).exp();
            (body + tine) * (-t * 1.2).exp() * ar(t, dur, 0.004, 0.15)
        })
        .collect()
}

/// A round bass: sine with a little second harmonic, plucked.
pub fn bass(f: f32, dur: f32, rate: f32) -> Vec<f32> {
    let n = samples(dur, rate);
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let s = sin1(f * t) + 0.25 * sin1(2.0 * f * t) + 0.08 * sin1(3.0 * f * t);
            s * (0.65 + 0.35 * (-t * 6.0).exp()) * ar(t, dur, 0.006, 0.08)
        })
        .collect()
}

/// One cycle of a soft saw (seven harmonics, rolled off), for the pad.
fn soft_saw() -> &'static [f32] {
    use std::sync::OnceLock;
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| {
        let harm: Vec<(f32, f32)> = (1..=7).map(|h| (h as f32, (-(h as f32) * 0.45).exp() / h as f32)).collect();
        let norm: f32 = harm.iter().map(|(_, a)| a).sum();
        (0..4096)
            .map(|i| {
                let p = i as f32 / 4096.0;
                harm.iter().map(|&(h, a)| a * (std::f32::consts::TAU * h * p).sin()).sum::<f32>() / norm
            })
            .collect()
    })
}

#[inline]
fn saw1(phase: f32) -> f32 {
    let t = soft_saw();
    let p = phase - phase.floor();
    let x = p * 4096.0;
    let i = x as usize & 4095;
    let f = x - x.floor();
    t[i] + (t[(i + 1) & 4095] - t[i]) * f
}

/// A warm pad: three slightly detuned voices of a soft saw.
pub fn pad(f: f32, dur: f32, rate: f32) -> Vec<f32> {
    let n = samples(dur, rate);
    let detune = [0.996f32, 1.0, 1.0045];
    let att = 0.45f32.min(dur / 3.0);
    let rel = 0.5f32.min(dur / 3.0);
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let s: f32 = detune.iter().map(|&d| saw1(f * d * t + d * 3.0)).sum();
            let wobble = 1.0 + 0.06 * sin1(0.3 * t);
            s / 3.0 * wobble * ar(t, dur, att, rel) * 3.0
        })
        .collect()
}

/// A plucked string (Karplus-Strong), `bright` from 0 (dull) to 1.
pub fn pluck(f: f32, dur: f32, rate: f32, bright: f32, seed: u64) -> Vec<f32> {
    let n = samples(dur, rate);
    // The averaging filter adds half a sample of delay.
    let period = (rate / f - 0.5).max(2.0);
    let len = period as usize;
    let frac = period - len as f32;
    let c = (1.0 - frac) / (1.0 + frac);
    let mut noise = Noise::new(seed);
    let mut lp = 0.0;
    let b = 0.2 + 0.75 * bright;
    let mut buf: Vec<f32> = (0..len)
        .map(|_| {
            lp += b * (noise.next() - lp);
            lp
        })
        .collect();
    let mean = buf.iter().sum::<f32>() / len as f32;
    buf.iter_mut().for_each(|x| *x -= mean);
    let t60 = (dur * 1.4).clamp(0.4, 4.0);
    let g = 10f32.powf(-3.0 / (t60 * f));
    let (mut ap_x, mut ap_y) = (0.0f32, 0.0f32);
    let mut out = Vec::with_capacity(n);
    let mut idx = 0;
    for i in 0..n {
        let cur = buf[idx];
        let next = buf[(idx + 1) % len];
        let avg = g * 0.5 * (cur + next);
        // A first-order all-pass tunes the fractional part of the period.
        let y = c * avg + ap_x - c * ap_y;
        ap_x = avg;
        ap_y = y;
        buf[idx] = y;
        idx = (idx + 1) % len;
        let t = i as f32 / rate;
        out.push(cur * ar(t, dur, 0.001, 0.05) * 1.6);
    }
    out
}

/// A soft piano-like string: a dull pluck with a sine body.
pub fn piano(f: f32, dur: f32, rate: f32) -> Vec<f32> {
    let mut s = pluck(f, dur, rate, 0.25, (f * 1000.0) as u64);
    for (i, x) in s.iter_mut().enumerate() {
        let t = i as f32 / rate;
        *x = *x * 0.8 + 0.5 * sin1(f * t) * (-t * 2.2).exp() * ar(t, dur, 0.003, 0.08);
    }
    s
}

/// A long oud note for the last chord.
pub fn oud_long(f: f32, dur: f32, rate: f32) -> Vec<f32> {
    pluck(f, dur, rate, 0.5, (f * 77.0) as u64)
}

/// A bell (FM with an inharmonic ratio).
pub fn bell(f: f32, dur: f32, rate: f32) -> Vec<f32> {
    let n = samples(dur, rate);
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let m = sin1(f * 3.5 * t) * 2.0 * (-t * 2.5).exp();
            sin1(f * t + m / std::f32::consts::TAU) * (-t * 1.4).exp() * ar(t, dur, 0.002, 0.2)
        })
        .collect()
}

pub fn kick(rate: f32, vel: f32) -> Vec<f32> {
    let n = samples(0.4, rate);
    let mut phase = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let f = 45.0 + 110.0 * (-t * 35.0).exp();
            phase += f / rate;
            let click = if t < 0.003 { 1.0 - t / 0.003 } else { 0.0 };
            (sin1(phase) * (-t * 9.0).exp() + click * 0.3) * vel
        })
        .collect()
}

pub fn snare(rate: f32, vel: f32) -> Vec<f32> {
    let n = samples(0.25, rate);
    let mut noise = Noise::new(99);
    let mut prev = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let x = noise.next();
            let hp = x - prev;
            prev = x;
            let tone = sin1(190.0 * t) * (-t * 25.0).exp();
            (hp * 0.6 * (-t * 16.0).exp() + tone * 0.5) * vel
        })
        .collect()
}

pub fn hat(rate: f32, dur: f32, seed: u64) -> Vec<f32> {
    let n = samples(dur * 2.5, rate);
    let mut noise = Noise::new(seed);
    let (mut p1, mut p2) = (0.0, 0.0);
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let x = noise.next();
            // Second difference: only the hiss.
            let hp = x - 2.0 * p1 + p2;
            p2 = p1;
            p1 = x;
            hp * 0.35 * (-t / dur * 2.3).exp()
        })
        .collect()
}

pub fn clap(rate: f32, seed: u64) -> Vec<f32> {
    let n = samples(0.25, rate);
    let mut noise = Noise::new(seed);
    let mut prev = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let x = noise.next();
            let hp = x - prev;
            prev = x * 0.6;
            // Three quick slaps, then the tail.
            let env = [0.0, 0.011, 0.022].iter().map(|&s| if t >= s { (-(t - s) * 180.0).exp() } else { 0.0 }).sum::<f32>()
                + 0.5 * (-t * 14.0).exp() * (t > 0.022) as i32 as f32;
            hp * env * 0.7
        })
        .collect()
}

pub fn tom(rate: f32, f0: f32) -> Vec<f32> {
    let n = samples(0.8, rate);
    let mut phase = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            phase += (f0 + f0 * 0.6 * (-t * 12.0).exp()) / rate;
            sin1(phase) * (-t * 4.5).exp()
        })
        .collect()
}

/// A noise swell that rises into the next bar.
pub fn riser(dur: f32, rate: f32, seed: u64) -> Vec<f32> {
    let n = samples(dur, rate);
    let mut noise = Noise::new(seed);
    let mut lp = 0.0;
    (0..n)
        .map(|i| {
            let p = i as f32 / n as f32;
            let k = 0.02 + 0.5 * p * p;
            lp += k * (noise.next() - lp);
            lp * p * p * 1.5
        })
        .collect()
}

/// The darbuka's low stroke, in the middle of the head.
pub fn doum(rate: f32) -> Vec<f32> {
    let n = samples(0.5, rate);
    let mut phase = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            phase += (95.0 + 60.0 * (-t * 30.0).exp()) / rate;
            let s = sin1(phase) + 0.3 * sin1(phase * 2.3);
            s * (-t * 6.0).exp()
        })
        .collect()
}

/// The darbuka's sharp stroke at the rim.
pub fn tek(rate: f32, seed: u64) -> Vec<f32> {
    let n = samples(0.12, rate);
    let mut noise = Noise::new(seed);
    let mut prev = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let x = noise.next();
            let hp = x - prev;
            prev = x;
            (hp * 0.6 + sin1(1350.0 * t) * 0.5 + sin1(2650.0 * t) * 0.2) * (-t * 55.0).exp()
        })
        .collect()
}

/// The riq's jingles.
pub fn riq(rate: f32, seed: u64) -> Vec<f32> {
    let n = samples(0.15, rate);
    let mut noise = Noise::new(seed);
    let (mut p1, mut p2) = (0.0, 0.0);
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let x = noise.next();
            let hp = x - 2.0 * p1 + p2;
            p2 = p1;
            p1 = x;
            let shimmer = 0.6 + 0.4 * sin1(70.0 * t);
            hp * 0.3 * shimmer * (-t * 22.0).exp()
        })
        .collect()
}

/// A frame drum (daf): a deep thump with a short skin buzz.
pub fn frame_drum(rate: f32, seed: u64) -> Vec<f32> {
    let n = samples(0.45, rate);
    let mut noise = Noise::new(seed);
    let mut lp = 0.0;
    let mut phase = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            phase += (70.0 + 40.0 * (-t * 25.0).exp()) / rate;
            lp += 0.3 * (noise.next() - lp);
            sin1(phase) * (-t * 7.0).exp() + lp * 0.5 * (-t * 30.0).exp()
        })
        .collect()
}

struct Comb {
    buf: Vec<f32>,
    i: usize,
    store: f32,
}

impl Comb {
    fn tick(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let y = self.buf[self.i];
        self.store = y * (1.0 - damp) + self.store * damp;
        self.buf[self.i] = x + self.store * feedback;
        self.i = (self.i + 1) % self.buf.len();
        y
    }
}

struct AllPass {
    buf: Vec<f32>,
    i: usize,
}

impl AllPass {
    fn tick(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        let y = b - x;
        self.buf[self.i] = x + b * 0.5;
        self.i = (self.i + 1) % self.buf.len();
        y
    }
}

/// A small room (Schroeder-Moorer, after Freeverb) for an interleaved stereo send.
pub fn reverb(wet: &[f32], rate: f32) -> Vec<f32> {
    let k = rate / 44_100.0;
    let make = |spread: usize| {
        let combs: Vec<Comb> =
            [1116usize, 1277, 1422, 1557].iter().map(|&d| Comb { buf: vec![0.0; ((d + spread) as f32 * k) as usize], i: 0, store: 0.0 }).collect();
        let aps: Vec<AllPass> = [556usize, 341].iter().map(|&d| AllPass { buf: vec![0.0; ((d + spread) as f32 * k) as usize], i: 0 }).collect();
        (combs, aps)
    };
    let mut ch = [make(0), make(23)];
    let mut out = vec![0.0; wet.len()];
    for (frame, o) in wet.as_chunks::<2>().0.iter().zip(out.as_chunks_mut::<2>().0.iter_mut()) {
        let input = (frame[0] + frame[1]) * 0.5 * 0.2;
        for (c, (combs, aps)) in ch.iter_mut().enumerate() {
            let mut y = combs.iter_mut().map(|cb| cb.tick(input, 0.82, 0.3)).sum::<f32>();
            for ap in aps.iter_mut() {
                y = ap.tick(y);
            }
            o[c] = y;
        }
    }
    out
}
