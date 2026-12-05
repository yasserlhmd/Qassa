//! Sound: the beat of the music (with the engine's beat finder), whether
//! there is music, speech or both (from how steady and how noise-like the
//! sound is), how loud it is, how long the pauses between words are, and
//! whether short hits (whooshes) sit on the cuts.

use crate::shots::median;
use qassa_engine::beats::{find_beats, onsets};
use qassa_engine::loudness::Meter;

/// Sound is read at this rate: plenty for beats and for telling speech from music.
pub const RATE: u32 = 22_050;
/// Samples in one look at the spectrum (about 93 ms).
const FRAME: usize = 2048;
const HOP: usize = 1024;

/// What the sound of a video is like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hearing {
    pub speech: bool,
    pub music: bool,
    pub bpm: Option<f32>,
    /// Beat times, in seconds.
    pub beats: Vec<f64>,
    /// Integrated loudness, when there is sound.
    pub lufs: Option<f32>,
    /// The longest pauses between words still left in (seconds), when there is speech.
    pub pause: Option<f32>,
    /// Onset strength 100 times a second, for hits near cuts.
    pub onsets: Vec<f32>,
}

/// In-place radix-2 FFT of `re` + i `im` (length a power of two).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (ang * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// Per frame: loudness (mean square), spectral flatness (0 tone, 1 noise)
/// and the part of the energy in the voice band (300 to 3400 Hz).
fn frames(mono: &[f32], rate: u32) -> Vec<(f32, f32, f32)> {
    let window: Vec<f32> = (0..FRAME).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / FRAME as f32).cos()).collect();
    let bin_hz = rate as f32 / FRAME as f32;
    let (voice_lo, voice_hi) = ((300.0 / bin_hz) as usize, (3400.0 / bin_hz) as usize);
    let mut out = Vec::new();
    let mut start = 0;
    let (mut re, mut im) = (vec![0f32; FRAME], vec![0f32; FRAME]);
    while start + FRAME <= mono.len() {
        let s = &mono[start..start + FRAME];
        let energy = s.iter().map(|x| x * x).sum::<f32>() / FRAME as f32;
        for i in 0..FRAME {
            re[i] = s[i] * window[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im);
        let power: Vec<f32> = (1..FRAME / 2).map(|k| re[k] * re[k] + im[k] * im[k] + 1e-12).collect();
        let log_mean = power.iter().map(|p| p.ln()).sum::<f32>() / power.len() as f32;
        let mean = power.iter().sum::<f32>() / power.len() as f32;
        let flatness = (log_mean.exp() / mean).clamp(0.0, 1.0);
        let voice: f32 = power[voice_lo.saturating_sub(1)..voice_hi.min(power.len())].iter().sum();
        out.push((energy, flatness, voice / power.iter().sum::<f32>()));
        start += HOP;
    }
    out
}

/// Listens to `mono` (one channel at [`RATE`]) and `stereo` (for loudness).
pub fn hear(mono: &[f32], stereo: &[f32]) -> Hearing {
    let mut h = Hearing { onsets: onsets(mono, RATE), ..Hearing::default() };
    let f = frames(mono, RATE);
    if f.is_empty() {
        return h;
    }
    let mut energies: Vec<f32> = f.iter().map(|x| x.0).collect();
    let loud = {
        let mut e = energies.clone();
        e.sort_by(|a, b| a.total_cmp(b));
        e[(e.len() * 9 / 10).min(e.len() - 1)]
    };
    // Near silence all through: nothing to hear.
    if loud < 1e-6 {
        return h;
    }
    let mut meter = Meter::new(RATE);
    meter.add(stereo);
    h.lufs = meter.lufs();
    if let Some(b) = find_beats(mono, RATE) {
        h.bpm = Some(b.bpm as f32);
        h.beats = b.times;
    }
    // Gaps: frames far quieter than the loud ones. Speech has many,
    // music fills them.
    let quiet = |e: f32| e < loud * 0.03;
    let gaps = f.iter().filter(|x| quiet(x.0)).count() as f32 / f.len() as f32;
    let sounding: Vec<&(f32, f32, f32)> = f.iter().filter(|x| !quiet(x.0)).collect();
    let flatness = median(&mut sounding.iter().map(|x| x.1).collect::<Vec<f32>>());
    let voice_band = median(&mut sounding.iter().map(|x| x.2).collect::<Vec<f32>>());
    // Syllables: rises in loudness a few times a second at uneven spacing;
    // a click track or a drum loop rises at an even pace.
    let frame_rate = RATE as f32 / HOP as f32;
    let level: Vec<f32> = f.iter().map(|x| (x.0 / loud + 1e-4).log10()).collect();
    let mut rises = Vec::new();
    for i in 1..level.len().saturating_sub(1) {
        if level[i] > -1.0 && level[i] >= level[i - 1] && level[i] > level[i + 1] && level[i] - level[i.saturating_sub(3)] > 0.4 {
            rises.push(i as f32 / frame_rate);
        }
    }
    let seconds = mono.len() as f32 / RATE as f32;
    let rate_per_second = rises.len() as f32 / seconds.max(1.0);
    let spacing: Vec<f32> = rises.windows(2).map(|w| w[1] - w[0]).collect();
    let mean_gap = spacing.iter().sum::<f32>() / spacing.len().max(1) as f32;
    let uneven = if spacing.len() > 3 { (spacing.iter().map(|g| (g - mean_gap).powi(2)).sum::<f32>() / spacing.len() as f32).sqrt() / mean_gap } else { 0.0 };
    let syllables = (1.5..=9.0).contains(&rate_per_second) && uneven > 0.35;
    h.music = h.bpm.is_some() || (gaps < 0.08 && flatness < 0.3);
    h.speech = syllables && voice_band > 0.45 && (gaps > 0.05 || h.music);
    if h.speech {
        // Pause lengths: runs of quiet frames, ignoring the shortest.
        let mut pauses = Vec::new();
        let mut run = 0usize;
        for x in &f {
            if quiet(x.0) || (h.music && x.0 < loud * 0.1) {
                run += 1;
            } else {
                if run as f32 / frame_rate >= 0.15 {
                    pauses.push(run as f32 / frame_rate);
                }
                run = 0;
            }
        }
        pauses.sort_by(|a, b| a.total_cmp(b));
        h.pause = pauses.get(pauses.len() * 9 / 10).copied().or(Some(0.4));
    }
    energies.clear();
    h
}

/// Part of the cuts within `near` seconds of a beat.
pub fn share_on_beat(cuts: &[f64], beats: &[f64], near: f64) -> f32 {
    if cuts.is_empty() || beats.is_empty() {
        return 0.0;
    }
    let on = cuts.iter().filter(|&&c| beats.iter().any(|&b| (b - c).abs() <= near)).count();
    on as f32 / cuts.len() as f32
}

/// Part of the cuts with a short, sharp hit right on them.
pub fn share_with_hits(cuts: &[f64], onsets: &[f32]) -> f32 {
    if cuts.is_empty() || onsets.is_empty() {
        return 0.0;
    }
    let mut busy: Vec<f32> = onsets.iter().copied().filter(|&o| o > 0.0).collect();
    let usual = median(&mut busy).max(1e-3);
    let hits = cuts
        .iter()
        .filter(|&&c| {
            let i = (c * 100.0).round() as isize;
            (i - 12..=i + 12).filter(|&k| k >= 0 && (k as usize) < onsets.len()).any(|k| onsets[k as usize] > usual * 6.0)
        })
        .count();
    hits as f32 / cuts.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_finds_a_tone() {
        let n = 256;
        let mut re: Vec<f32> = (0..n).map(|i| (2.0 * std::f32::consts::PI * 8.0 * i as f32 / n as f32).sin()).collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        let peak = (0..n / 2).max_by(|&a, &b| (re[a].hypot(im[a])).total_cmp(&re[b].hypot(im[b]))).unwrap();
        assert_eq!(peak, 8);
    }

    #[test]
    fn a_steady_tone_is_music_not_speech_and_silence_is_nothing() {
        let tone: Vec<f32> = (0..RATE as usize * 6).map(|i| 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / RATE as f32).sin()).collect();
        let stereo: Vec<f32> = tone.iter().flat_map(|&x| [x, x]).collect();
        let h = hear(&tone, &stereo);
        assert!(h.music && !h.speech, "{:?}", (h.music, h.speech));
        let silence = vec![0.0f32; RATE as usize * 4];
        let h = hear(&silence, &[0.0; 8]);
        assert!(!h.music && !h.speech && h.lufs.is_none());
    }

    #[test]
    fn cuts_on_beats_and_hits() {
        assert_eq!(share_on_beat(&[1.0, 2.02, 3.3], &[1.0, 1.5, 2.0, 2.5, 3.0], 0.07), 2.0 / 3.0);
        let mut onsets = vec![0.01f32; 500];
        onsets[150] = 1.0;
        onsets[300] = 1.0;
        assert_eq!(share_with_hits(&[1.5, 3.0, 4.0], &onsets), 2.0 / 3.0);
    }
}
