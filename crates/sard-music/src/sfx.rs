//! Short sound effects made from scratch: whoosh, pop, ding, click, rise and
//! boom. Like the music, nobody else's recording is involved, so they are
//! safe to post anywhere. The same effect always sounds the same.
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    /// Air rushing past: for a cut or a transition.
    Whoosh,
    /// A soft bubble pop: for a title, sticker or emoji appearing.
    Pop,
    /// A bright bell: for a tip, a number, "done".
    Ding,
    /// A short tick: for a list or a fast cut.
    Click,
    /// Rising noise and tone: before a reveal.
    Rise,
    /// A low thump: for a big moment.
    Boom,
}

impl Effect {
    pub const ALL: [Effect; 6] = [Effect::Whoosh, Effect::Pop, Effect::Ding, Effect::Click, Effect::Rise, Effect::Boom];

    pub fn name(self) -> &'static str {
        match self {
            Effect::Whoosh => "whoosh",
            Effect::Pop => "pop",
            Effect::Ding => "ding",
            Effect::Click => "click",
            Effect::Rise => "rise",
            Effect::Boom => "boom",
        }
    }

    /// How long it lasts, in seconds.
    pub fn seconds(self) -> f32 {
        match self {
            Effect::Whoosh => 0.6,
            Effect::Pop => 0.18,
            Effect::Ding => 1.2,
            Effect::Click => 0.06,
            Effect::Rise => 1.5,
            Effect::Boom => 1.0,
        }
    }

    /// Where the effect "hits", from its start: a whoosh peaks in the
    /// middle, so it is placed to peak on the cut.
    pub fn hit(self) -> f32 {
        match self {
            Effect::Whoosh => 0.3,
            Effect::Rise => 1.45,
            _ => 0.0,
        }
    }
}

/// Small deterministic noise (xorshift), so effects are the same every time.
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// One-pole low-pass with a cutoff that can change every sample.
struct LowPass(f32);
impl LowPass {
    fn run(&mut self, x: f32, cutoff: f32, rate: f32) -> f32 {
        let a = 1.0 - (-TAU * cutoff / rate).exp();
        self.0 += a * (x - self.0);
        self.0
    }
}

/// The effect as interleaved stereo at `rate`, peaking near -3 dB.
pub fn effect(e: Effect, rate: u32) -> Vec<f32> {
    let r = rate as f32;
    let n = (e.seconds() * r) as usize;
    let mut noise = Noise(0x9E37_79B9);
    let (mut lp, mut lp2) = (LowPass(0.0), LowPass(0.0));
    let mut out = Vec::with_capacity(n * 2);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / r;
        let p = t / e.seconds();
        let (l, rt) = match e {
            Effect::Whoosh => {
                // Band of noise sweeping up then down, panning across.
                let env = (p * std::f32::consts::PI).sin().powf(1.6);
                let cutoff = 300.0 + 3500.0 * (1.0 - (2.0 * p - 1.0).abs());
                let x = noise.next();
                let band = lp.run(x, cutoff, r) - lp2.run(x, cutoff * 0.25, r);
                let s = band * env * 2.2;
                (s * (1.0 - p * 0.8), s * (0.2 + p * 0.8))
            }
            Effect::Pop => {
                // A sine that drops quickly in pitch, with a soft attack.
                let f = 900.0 * (1.0 - p * 0.65);
                phase += TAU * f / r;
                let env = (t / 0.004).min(1.0) * (1.0 - p).powi(3);
                let s = phase.sin() * env;
                (s, s)
            }
            Effect::Ding => {
                // Bell partials, the higher ones dying sooner.
                let partials = [(1.0, 1.0, 1.0), (2.76, 0.45, 2.0), (5.4, 0.25, 3.5), (8.93, 0.12, 5.0)];
                let s: f32 = partials.iter().map(|(m, a, d)| (TAU * 1320.0 * m * t).sin() * a * (-t * d * 3.0).exp()).sum::<f32>() * 0.55;
                let env = (t / 0.002).min(1.0);
                (s * env, s * env)
            }
            Effect::Click => {
                let env = (-t * 120.0).exp();
                let s = (lp.run(noise.next(), 6000.0, r) * 1.5 + (TAU * 2400.0 * t).sin() * 0.6) * env;
                (s, s)
            }
            Effect::Rise => {
                let env = p.powf(2.2) * (1.0 - ((p - 0.97) / 0.03).clamp(0.0, 1.0));
                let cutoff = 400.0 + 6000.0 * p * p;
                let x = lp.run(noise.next(), cutoff, r) * 0.9;
                let f = 220.0 * 2f32.powf(p * 2.0);
                phase += TAU * f / r;
                let s = (x + phase.sin() * 0.35) * env;
                (s * (1.0 - p * 0.3), s * (0.7 + p * 0.3))
            }
            Effect::Boom => {
                // A pitched-down kick with a little noise on the hit.
                let f = 40.0 + 90.0 * (-t * 18.0).exp();
                phase += TAU * f / r;
                let env = (t / 0.003).min(1.0) * (-t * 4.5).exp();
                let s = phase.sin() * env * 1.2 + lp.run(noise.next(), 900.0, r) * (-t * 30.0).exp() * 0.5;
                (s, s)
            }
        };
        out.push(l);
        out.push(rt);
    }
    // Same loudness for every effect: peak at about -3 dB.
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
    let k = 0.7 / peak;
    out.iter_mut().for_each(|s| *s *= k);
    // No click at the very end.
    let fade = (0.004 * r) as usize;
    let frames = out.len() / 2;
    for i in 0..fade.min(frames) {
        let g = i as f32 / fade as f32;
        let j = (frames - 1 - i) * 2;
        out[j] *= g;
        out[j + 1] *= g;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_is_short_loud_enough_and_the_same_each_time() {
        for e in Effect::ALL {
            let a = effect(e, 48000);
            assert_eq!(a.len(), (e.seconds() * 48000.0) as usize * 2, "{e:?}");
            let peak = a.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!((0.6..=0.71).contains(&peak), "{e:?} peak {peak}");
            assert!(a.iter().all(|s| s.is_finite()));
            assert_eq!(a, effect(e, 48000));
            assert!(a[a.len() - 2].abs() < 0.01, "{e:?} ends quietly");
        }
    }

    #[test]
    fn a_whoosh_moves_from_left_to_right() {
        let a = effect(Effect::Whoosh, 48000);
        let half = a.len() / 2;
        let energy = |s: &[f32], ch: usize| s.chunks(2).map(|f| f[ch] * f[ch]).sum::<f32>();
        assert!(energy(&a[..half], 0) > energy(&a[..half], 1));
        assert!(energy(&a[half..], 1) > energy(&a[half..], 0));
    }
}
