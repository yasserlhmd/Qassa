//! Finding the beat of a song: where the hits are (rises in loudness), the
//! steady pulse they share (tempo), and where that pulse falls in time.

/// Onsets are looked at 100 times a second.
const FPS: f64 = 100.0;
/// Tempos Qassa looks for.
const MIN_BPM: f64 = 60.0;
const MAX_BPM: f64 = 180.0;

/// The beat of a song.
#[derive(Clone, Debug, PartialEq)]
pub struct Beats {
    pub bpm: f64,
    /// In seconds from the start of the samples.
    pub times: Vec<f64>,
}

/// How much louder each 10 ms got than the one before (never negative):
/// drums and plucks show as sharp peaks.
pub fn onsets(mono: &[f32], rate: u32) -> Vec<f32> {
    let hop = (rate as f64 / FPS).round().max(1.0) as usize;
    let frames = mono.len() / hop;
    let mut energy: Vec<f32> = (0..frames)
        .map(|i| {
            let s = &mono[i * hop..((i + 1) * hop).min(mono.len())];
            // High notes count more than low rumble: the change from sample to
            // sample stands for the bright part of the sound.
            let e: f32 = s.windows(2).map(|w| (w[1] - w[0]) * (w[1] - w[0])).sum::<f32>() + s.iter().map(|x| x * x).sum::<f32>() * 0.1;
            (1.0 + 1000.0 * e / s.len().max(1) as f32).ln()
        })
        .collect();
    if energy.is_empty() {
        return energy;
    }
    let mut out = vec![0.0f32; energy.len()];
    for i in 1..energy.len() {
        out[i] = (energy[i] - energy[i - 1]).max(0.0);
    }
    // Take away the local average so steady loudness doesn't count.
    let w = 8;
    let avg: Vec<f32> = (0..out.len())
        .map(|i| {
            let r = &out[i.saturating_sub(w)..(i + w + 1).min(out.len())];
            r.iter().sum::<f32>() / r.len() as f32
        })
        .collect();
    for (o, a) in out.iter_mut().zip(avg) {
        *o = (*o - a).max(0.0);
    }
    energy.clear();
    out
}

/// The beat in `mono` (one channel at `rate`), or `None` when there is no
/// steady pulse to follow (speech, silence, free-flowing music).
pub fn find_beats(mono: &[f32], rate: u32) -> Option<Beats> {
    let env = onsets(mono, rate);
    let n = env.len();
    // The real frame rate: a whole number of samples per frame.
    let fps = rate as f64 / (rate as f64 / FPS).round().max(1.0);
    let min_lag = (fps * 60.0 / MAX_BPM).floor() as usize;
    let max_lag = (fps * 60.0 / MIN_BPM).ceil() as usize;
    if n < max_lag * 4 {
        return None;
    }
    let total: f32 = env.iter().map(|x| x * x).sum();
    if total <= 1e-6 {
        return None;
    }
    // How well the hits line up with themselves `lag` frames later; tempos
    // near 120 are a little preferred, as most songs sit there.
    let acf = |lag: usize| -> f32 { env[..n - lag].iter().zip(&env[lag..]).map(|(a, b)| a * b).sum() };
    let weight = |lag: usize| -> f32 {
        let bpm = 60.0 * fps / lag as f64;
        (-0.5 * ((bpm / 120.0).log2() / 0.9).powi(2)).exp() as f32
    };
    let scores: Vec<f32> = (min_lag..=max_lag).map(|l| acf(l) * weight(l)).collect();
    let (best_i, &best) = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    // A real pulse stands out from the other tempos; noise lines up with
    // itself about as well at any of them.
    let raw: Vec<f32> = (min_lag..=max_lag).map(acf).collect();
    let mean = raw.iter().sum::<f32>() / raw.len() as f32;
    if raw[best_i] < mean * 2.0 || raw[best_i] / total < 0.05 {
        return None;
    }
    // Between whole frames, for a steadier tempo over a long song.
    let lag = best_i + min_lag;
    let refine = if best_i > 0 && best_i + 1 < scores.len() {
        let (a, b, c) = (scores[best_i - 1], best, scores[best_i + 1]);
        let d = a - 2.0 * b + c;
        if d.abs() > 1e-9 {
            (0.5 * (a - c) / d).clamp(-0.5, 0.5) as f64
        } else {
            0.0
        }
    } else {
        0.0
    };
    let period = lag as f64 + refine;
    // Where the pulse sits: the offset whose grid catches the most hits.
    let near = |pos: f64| -> f32 {
        let i = pos.round() as isize;
        (i - 1..=i + 1).filter(|&k| k >= 0 && (k as usize) < n).map(|k| env[k as usize]).fold(0.0, f32::max)
    };
    let steps = (period * 4.0).ceil() as usize;
    let (offset, _) = (0..steps)
        .map(|s| {
            let o = s as f64 * period / steps as f64;
            let mut sum = 0.0;
            let mut pos = o;
            while pos < n as f64 {
                sum += near(pos);
                pos += period;
            }
            (o, sum)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    let mut times = Vec::new();
    let mut pos = offset;
    while pos < n as f64 {
        // Each beat moves onto its own hit when one is within 20 ms.
        let i = pos.round() as isize;
        let hit = (i - 2..=i + 2).filter(|&k| k >= 0 && (k as usize) < n).max_by(|a, b| env[*a as usize].total_cmp(&env[*b as usize]));
        let at = match hit {
            Some(k) if env[k as usize] > 0.0 => k as f64,
            _ => pos,
        };
        times.push(at / fps);
        // Follow the song: the next beat is a period after this one's hit,
        // so a tempo a hair off doesn't drift away over a long song.
        pos = at + period;
    }
    Some(Beats { bpm: 60.0 * fps / period, times })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click track: short bright clicks every beat, over soft noise.
    fn clicks(bpm: f64, first: f64, seconds: f64, rate: u32) -> Vec<f32> {
        let mut out = vec![0.0f32; (seconds * rate as f64) as usize];
        let mut seed = 7u32;
        for s in out.iter_mut() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *s = ((seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5) * 0.02;
        }
        let mut t = first;
        while t < seconds {
            let at = (t * rate as f64) as usize;
            for k in 0..(rate as usize / 50).min(out.len().saturating_sub(at)) {
                let decay = (-(k as f32) / (rate as f32 / 400.0)).exp();
                out[at + k] += (k as f32 * 0.9).sin() * 0.8 * decay;
            }
            t += 60.0 / bpm;
        }
        out
    }

    #[test]
    fn finds_the_tempo_and_where_the_beats_fall() {
        let rate = 22050;
        for (bpm, first) in [(120.0, 0.3), (92.0, 0.11), (140.0, 0.05)] {
            let b = find_beats(&clicks(bpm, first, 20.0, rate), rate).unwrap_or_else(|| panic!("no beat at {bpm}"));
            assert!((b.bpm - bpm).abs() < 1.5, "{bpm}: got {}", b.bpm);
            let period = 60.0 / bpm;
            for &t in b.times.iter().take(30) {
                let off = ((t - first) / period).fract();
                let off = off.min(1.0 - off) * period;
                assert!(off < 0.025, "{bpm}: beat at {t} is {off} s off; all {:?}", &b.times[..30.min(b.times.len())]);
            }
            assert!(b.times.len() as f64 >= 20.0 / period - 2.0);
        }
    }

    #[test]
    fn no_beat_in_silence_or_noise() {
        assert!(find_beats(&vec![0.0; 22050 * 10], 22050).is_none());
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..22050 * 10)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5) * 0.3
            })
            .collect();
        assert!(find_beats(&noise, 22050).is_none());
        assert!(find_beats(&[0.1; 100], 22050).is_none());
    }
}
