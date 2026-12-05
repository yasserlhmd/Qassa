//! Even loudness for the finished video: measure how loud the whole mix is
//! (ITU-R BS.1770, the LUFS that YouTube, TikTok and Instagram use), turn it
//! to the target, and keep peaks under a ceiling so nothing clips.

/// Where social apps play videos: they turn louder ones down to about here.
pub const TARGET_LUFS: f32 = -14.0;
/// The highest a sample may reach after the turn (dBFS). A little under
/// -1 so the peaks between samples stay under -1 dB too.
pub const CEILING_DB: f32 = -1.5;
use std::collections::VecDeque;

/// Never boost a quiet mix by more than this (dB): a whisper stays a whisper.
const MAX_BOOST_DB: f32 = 12.0;

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// The "K" weighting of BS.1770: a shelf that hears highs as the head does,
/// and a high-pass that ignores rumble.
fn k_weighting(rate: u32) -> [Biquad; 2] {
    let fs = rate as f64;
    let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        z: [0.0; 2],
    };
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    let high_pass = Biquad { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], z: [0.0; 2] };
    [shelf, high_pass]
}

/// Measures integrated loudness of interleaved stereo, block by block.
pub struct Meter {
    filters: [[Biquad; 2]; 2],
    /// Weighted energy of each 100 ms step.
    steps: Vec<f64>,
    acc: f64,
    count: usize,
    step: usize,
}

impl Meter {
    pub fn new(rate: u32) -> Meter {
        let k = k_weighting(rate);
        Meter { filters: [k, k], steps: Vec::new(), acc: 0.0, count: 0, step: (rate as usize / 10).max(1) }
    }

    /// Adds interleaved stereo samples.
    pub fn add(&mut self, stereo: &[f32]) {
        for frame in stereo.as_chunks::<2>().0.iter() {
            let mut e = 0.0;
            for (c, f) in self.filters.iter_mut().enumerate() {
                let shelved = f[0].run(frame[c] as f64);
                let y = f[1].run(shelved);
                e += y * y;
            }
            self.acc += e;
            self.count += 1;
            if self.count == self.step {
                self.steps.push(self.acc / self.step as f64);
                self.acc = 0.0;
                self.count = 0;
            }
        }
    }

    /// Integrated loudness in LUFS (400 ms blocks overlapping by 75%,
    /// gated at -70 LUFS and 10 LU under the average), or `None` for silence.
    pub fn lufs(&self) -> Option<f32> {
        let to_lufs = |e: f64| -0.691 + 10.0 * e.log10();
        let blocks: Vec<f64> = self.steps.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).filter(|&e| e > 0.0 && to_lufs(e) > -70.0).collect();
        if blocks.is_empty() {
            return None;
        }
        let mean = blocks.iter().sum::<f64>() / blocks.len() as f64;
        let gate = to_lufs(mean) - 10.0;
        let kept: Vec<f64> = blocks.into_iter().filter(|&e| to_lufs(e) > gate).collect();
        let mean = kept.iter().sum::<f64>() / kept.len().max(1) as f64;
        Some(to_lufs(mean) as f32)
    }
}

/// The turn (in dB) that brings `measured` to `target`, boosting no more
/// than a little.
pub fn gain_db(measured: f32, target: f32) -> f32 {
    (target - measured).min(MAX_BOOST_DB)
}

/// Keeps peaks under the ceiling by turning down just before them (it looks
/// a few milliseconds ahead) and coming back up gently. Its output runs
/// `delay()` samples behind its input.
pub struct Limiter {
    gain: f32,
    ceiling: f32,
    /// Samples waiting to go out, and the gain each one alone would need.
    ahead: VecDeque<([f32; 2], f32)>,
    look: usize,
    release: f32,
    env: f32,
}

impl Limiter {
    pub fn new(rate: u32, gain_db: f32) -> Limiter {
        let look = (rate as usize * 5 / 1000).max(1);
        Limiter {
            gain: 10f32.powf(gain_db / 20.0),
            ceiling: 10f32.powf(CEILING_DB / 20.0),
            ahead: std::iter::repeat_n(([0.0; 2], 1.0), look).collect(),
            look,
            release: 1.0 - (-1.0 / (0.15 * rate as f32)).exp(),
            env: 1.0,
        }
    }

    /// How many samples (per channel) the output lags the input.
    pub fn delay(&self) -> usize {
        self.look
    }

    /// Takes interleaved stereo in and writes the same amount out, from
    /// `delay()` samples earlier, turned and limited.
    pub fn process(&mut self, io: &mut [f32]) {
        for frame in io.as_chunks_mut::<2>().0.iter_mut() {
            let s = [frame[0] * self.gain, frame[1] * self.gain];
            let peak = s[0].abs().max(s[1].abs());
            let need = if peak > self.ceiling { self.ceiling / peak } else { 1.0 };
            self.ahead.push_back((s, need));
            let (out, _) = self.ahead.pop_front().unwrap_or(([0.0; 2], 1.0));
            // Down at once to what the loudest sample ahead needs; back up slowly.
            let target = self.ahead.iter().map(|a| a.1).fold(1.0f32, f32::min);
            self.env = if target < self.env { target } else { self.env + (target - self.env) * self.release };
            frame[0] = (out[0] * self.env).clamp(-self.ceiling, self.ceiling);
            frame[1] = (out[1] * self.env).clamp(-self.ceiling, self.ceiling);
        }
    }
}

/// The timeline's mix, mastered: turned to the target loudness and kept
/// under the ceiling. Asked for in order, block after block, from the start.
pub struct Master {
    mixer: crate::AudioMixer,
    limiter: Option<Limiter>,
}

impl Master {
    /// Measures the whole mix first when `target` is set (that is the
    /// `progress` reported, 0 to 1; false stops). `None` for `target` leaves
    /// the mix as it is.
    pub fn new(
        timeline: &qassa_timeline::Timeline,
        rate: u32,
        target: Option<f32>,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<Master, crate::ExportError> {
        let mut mixer = crate::AudioMixer::new(timeline.clone(), rate);
        let Some(target) = target else { return Ok(Master { mixer, limiter: None }) };
        let total = crate::to_samples(timeline.duration(), rate);
        let mut meter = Meter::new(rate);
        let mut buf = Vec::new();
        let mut at = 0;
        while at < total {
            let n = (rate as i64).min(total - at);
            buf.resize(n as usize * 2, 0.0);
            mixer.mix(at, &mut buf);
            meter.add(&buf);
            at += n;
            if !progress(at as f32 / total.max(1) as f32) {
                return Err(crate::ExportError::Cancelled);
            }
        }
        let Some(measured) = meter.lufs() else { return Ok(Master { mixer, limiter: None }) };
        let mut limiter = Limiter::new(rate, gain_db(measured, target));
        // Fill the look-ahead with the very start, so block one is on time.
        let mut head = vec![0.0; limiter.delay() * 2];
        mixer.mix(0, &mut head);
        limiter.process(&mut head);
        Ok(Master { mixer, limiter: Some(limiter) })
    }

    /// Fills `out` (interleaved stereo) with the mastered sound from sample `at`.
    pub fn mix(&mut self, at: i64, out: &mut [f32]) {
        match &mut self.limiter {
            Some(l) => {
                self.mixer.mix(at + l.delay() as i64, out);
                l.process(out);
            }
            None => self.mixer.mix(at, out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(amp: f32, hz: f32, seconds: f32, rate: u32) -> Vec<f32> {
        (0..(seconds * rate as f32) as usize)
            .flat_map(|i| {
                let v = amp * (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin();
                [v, v]
            })
            .collect()
    }

    #[test]
    fn measures_lufs_like_the_standard() {
        // A 1 kHz sine peaking at 0.1 in both channels reads about -20 LUFS.
        for rate in [44100, 48000] {
            let mut m = Meter::new(rate);
            m.add(&sine(0.1, 1000.0, 5.0, rate));
            let l = m.lufs().unwrap();
            assert!((l + 20.0).abs() < 0.3, "{rate}: {l}");
        }
        // Silence and very short sounds have no loudness.
        let mut m = Meter::new(48000);
        m.add(&vec![0.0; 48000 * 2]);
        assert!(m.lufs().is_none());
        // Quiet parts are left out (gated), so pauses don't drag it down.
        let mut m = Meter::new(48000);
        m.add(&sine(0.1, 1000.0, 3.0, 48000));
        m.add(&vec![0.0; 48000 * 6]);
        assert!((m.lufs().unwrap() + 20.0).abs() < 0.5);
        assert_eq!(gain_db(-20.0, TARGET_LUFS), 6.0);
        assert_eq!(gain_db(-40.0, TARGET_LUFS), 12.0);
        assert_eq!(gain_db(-8.0, TARGET_LUFS), -6.0);
    }

    #[test]
    fn the_limiter_turns_up_and_keeps_peaks_under_the_ceiling() {
        let rate = 48000;
        let mut l = Limiter::new(rate, 12.0);
        let mut x = sine(0.5, 440.0, 1.0, rate);
        l.process(&mut x);
        let ceiling = 10f32.powf(CEILING_DB / 20.0);
        assert!(x.iter().all(|s| s.abs() <= ceiling + 1e-6));
        // Quiet sound is just turned up, untouched by the limiter.
        let mut l = Limiter::new(rate, 6.0);
        let mut q = sine(0.1, 440.0, 0.5, rate);
        l.process(&mut q);
        let peak = q.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak - 0.2).abs() < 0.01, "{peak}");
        // The output is late by the look-ahead.
        let mut l = Limiter::new(rate, 0.0);
        let mut click = vec![0.0f32; 2000];
        click[0] = 0.5;
        l.process(&mut click);
        assert!(click[0].abs() < 1e-6 && (click[l.delay() * 2] - 0.5).abs() < 1e-6);
    }
}
