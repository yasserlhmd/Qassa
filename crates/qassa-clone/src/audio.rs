//! Sound helpers for the voice tools: WAV files, sample rates, loudness,
//! putting a new word in the place of an old one with short crossfades,
//! choosing a reference clip from a reading, and the spectrogram the voice
//! changer works on.

use crate::{CloneError, CloneResult};
use qassa_timeline::{Time, Word};
use std::path::Path;

/// 16-bit mono WAV bytes.
pub fn wav_bytes(samples: &[f32], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

pub fn write_wav(path: &Path, samples: &[f32], rate: u32) -> CloneResult<()> {
    let part = path.with_extension("part.wav");
    std::fs::write(&part, wav_bytes(samples, rate))?;
    std::fs::rename(part, path)?;
    Ok(())
}

/// Reads a PCM WAV (16-bit integer or 32-bit float, any channels) as mono.
pub fn parse_wav(bytes: &[u8]) -> CloneResult<(Vec<f32>, u32)> {
    let bad = || CloneError::Model("not a WAV file this can read".into());
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad());
    }
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let (mut format, mut channels, mut rate, mut bits) = (0u16, 0u16, 0u32, 0u16);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32_at(at + 4) as usize;
        let body = at + 8;
        let end = (body + len).min(bytes.len());
        if id == b"fmt " && len >= 16 && body + 16 <= bytes.len() {
            format = u16_at(body);
            channels = u16_at(body + 2);
            rate = u32_at(body + 4);
            bits = u16_at(body + 14);
            if format == 0xFFFE && len >= 26 {
                format = u16_at(body + 24);
            }
        } else if id == b"data" {
            if channels == 0 || rate == 0 {
                return Err(bad());
            }
            let data = &bytes[body..end];
            let ch = channels as usize;
            let samples: Vec<f32> = match (format, bits) {
                (1, 16) => data
                    .chunks(2 * ch)
                    .filter(|f| f.len() == 2 * ch)
                    .map(|f| (0..ch).map(|c| i16::from_le_bytes([f[2 * c], f[2 * c + 1]]) as f32 / 32768.0).sum::<f32>() / ch as f32)
                    .collect(),
                (3, 32) => data
                    .chunks(4 * ch)
                    .filter(|f| f.len() == 4 * ch)
                    .map(|f| (0..ch).map(|c| f32::from_le_bytes([f[4 * c], f[4 * c + 1], f[4 * c + 2], f[4 * c + 3]])).sum::<f32>() / ch as f32)
                    .collect(),
                _ => return Err(bad()),
            };
            return Ok((samples, rate));
        }
        at = body + len + (len & 1);
    }
    Err(bad())
}

pub fn read_wav(path: &Path) -> CloneResult<(Vec<f32>, u32)> {
    parse_wav(&std::fs::read(path)?)
}

/// `samples` at rate `from` as rate `to`. Lowered rates are averaged first,
/// so high sounds don't fold back as noise.
pub fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || samples.is_empty() || from == 0 || to == 0 {
        return samples.to_vec();
    }
    let smoothed: Vec<f32> = if to < from {
        let w = (from as f32 / to as f32).ceil() as usize;
        let mut acc = 0.0f32;
        let mut out = Vec::with_capacity(samples.len());
        for i in 0..samples.len() {
            acc += samples[i];
            if i >= w {
                acc -= samples[i - w];
            }
            out.push(acc / (i + 1).min(w) as f32);
        }
        // The running mean lags by half its width; put it back in place.
        let lag = w / 2;
        out.drain(..lag.min(out.len()));
        out.extend(std::iter::repeat_n(*samples.last().unwrap_or(&0.0), lag));
        out
    } else {
        samples.to_vec()
    };
    let n = ((samples.len() as u64 * to as u64) / from as u64) as usize;
    let step = from as f64 / to as f64;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let j = x as usize;
            let f = (x - j as f64) as f32;
            let a = smoothed[j.min(smoothed.len() - 1)];
            let b = smoothed[(j + 1).min(smoothed.len() - 1)];
            a + (b - a) * f
        })
        .collect()
}

fn frame_rms(samples: &[f32], frame: usize) -> Vec<f32> {
    samples.chunks(frame.max(1)).map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt()).collect()
}

/// How loud the speech in `samples` is (RMS), counting only the 20 ms
/// stretches that are speech, not the pauses between words.
pub fn speech_rms(samples: &[f32], rate: u32) -> f32 {
    let frames = frame_rms(samples, (rate / 50) as usize);
    let top = frames.iter().cloned().fold(0.0f32, f32::max);
    if top <= 1e-5 {
        return 0.0;
    }
    let voiced: Vec<f32> = frames.into_iter().filter(|r| *r >= top * 0.15).collect();
    (voiced.iter().map(|r| r * r).sum::<f32>() / voiced.len() as f32).sqrt()
}

/// `samples` made as loud as `target` (speech RMS), never clipping. The
/// change is kept between a tenth and ten times.
pub fn match_loudness(samples: &[f32], rate: u32, target: f32) -> Vec<f32> {
    let now = speech_rms(samples, rate);
    if now <= 1e-5 || target <= 0.0 {
        return samples.to_vec();
    }
    let mut gain = (target / now).clamp(0.1, 10.0);
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak * gain > 0.98 {
        gain = 0.98 / peak;
    }
    samples.iter().map(|s| s * gain).collect()
}

/// `samples` with the quiet start and end taken off, keeping 40 ms of
/// breath on each side. Silence alone gives an empty result.
pub fn trim_silence(samples: &[f32], rate: u32) -> Vec<f32> {
    let frame = (rate / 100).max(1) as usize;
    let frames = frame_rms(samples, frame);
    let top = frames.iter().cloned().fold(0.0f32, f32::max);
    let floor = (top * 0.1).max(0.003);
    let (Some(first), Some(last)) = (frames.iter().position(|r| *r >= floor), frames.iter().rposition(|r| *r >= floor)) else {
        return Vec::new();
    };
    let pad = 4;
    let a = first.saturating_sub(pad) * frame;
    let b = ((last + 1 + pad) * frame).min(samples.len());
    samples[a..b].to_vec()
}

/// Fastest a new word is sped up to fit its place before it is cut short.
pub const MAX_SQUEEZE: f32 = 1.15;

/// `samples` played `factor` times faster without changing the pitch (the
/// voice stays the same voice): overlapping 30 ms pieces, each taken from
/// where it lines up best with the piece before (WSOLA), laid down closer
/// together. The result is about `len / factor` long.
pub fn stretch(samples: &[f32], factor: f32, rate: u32) -> Vec<f32> {
    let n = samples.len();
    if n == 0 || !factor.is_finite() || factor <= 0.0 || (factor - 1.0).abs() < 1e-3 {
        return samples.to_vec();
    }
    let frame = (((rate as f32 * 0.03) as usize).max(16)) & !1;
    let hop = frame / 2;
    let tol = (frame / 4) as isize;
    let out_len = (n as f32 / factor).round() as usize;
    let win: Vec<f32> = (0..frame).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / frame as f32).cos()).collect();
    let mut out = vec![0.0f32; out_len + frame];
    let mut norm = vec![0.0f32; out_len + frame];
    let get = |i: isize| if i >= 0 && (i as usize) < n { samples[i as usize] } else { 0.0 };
    let mut prev: isize = 0;
    let mut k = 0usize;
    while k * hop < out_len {
        let o = k * hop;
        let nominal = (o as f64 * factor as f64) as isize;
        let pos = if k == 0 {
            0
        } else {
            // Where the last piece would naturally go on: the new piece's
            // start must sound like that, so the overlap adds up smoothly.
            let natural = prev + hop as isize;
            let mut best = (f32::MIN, nominal);
            for d in -tol..=tol {
                let c = nominal + d;
                let score: f32 = (0..hop as isize).map(|j| get(c + j) * get(natural + j)).sum();
                if score > best.0 {
                    best = (score, c);
                }
            }
            best.1
        };
        for j in 0..frame {
            out[o + j] += get(pos + j as isize) * win[j];
            norm[o + j] += win[j];
        }
        prev = pos;
        k += 1;
    }
    out.truncate(out_len);
    for (s, w) in out.iter_mut().zip(&norm) {
        if *w > 1e-3 {
            *s /= w;
        }
    }
    out
}

/// `word` fitted to exactly `target` samples: a shorter word is padded with
/// quiet at the end; a longer one is sped up (at most [`MAX_SQUEEZE`], its
/// pitch kept) and then cut, with a short fade at the cut.
pub fn fit_length(word: &[f32], target: usize, rate: u32) -> Vec<f32> {
    if word.len() <= target {
        let mut out = word.to_vec();
        out.resize(target, 0.0);
        return out;
    }
    let squeeze = (word.len() as f32 / target as f32).min(MAX_SQUEEZE);
    let faster = stretch(word, squeeze, rate);
    let mut out: Vec<f32> = faster.into_iter().take(target).collect();
    out.resize(target, 0.0);
    let fade = ((rate / 100) as usize).min(target);
    for i in 0..fade {
        let k = target - fade + i;
        out[k] *= 1.0 - (i + 1) as f32 / fade as f32;
    }
    out
}

/// The original sound around a word (`margin` samples on each side of the
/// word's place) with the word's place replaced by `word` (as long as that
/// place), crossfading over `fade` samples at both ends so there is no click
/// and no gap. The edges are the original sound unchanged.
pub fn patch(original: &[f32], word: &[f32], margin: usize, fade: usize) -> Vec<f32> {
    let slot = word.len();
    let mut out = original.to_vec();
    out.resize(slot + 2 * margin, 0.0);
    let fade = fade.min(slot / 2).max(1);
    for (i, w) in word.iter().enumerate() {
        let g = if i < fade {
            (i as f32 + 0.5) / fade as f32
        } else if i >= slot - fade {
            (slot - i) as f32 / fade as f32
        } else {
            1.0
        };
        // Equal-power crossfade.
        let (gw, go) = ((g * std::f32::consts::FRAC_PI_2).sin(), (g * std::f32::consts::FRAC_PI_2).cos());
        let k = margin + i;
        out[k] = out[k] * go + w * gw;
    }
    out
}

/// The best stretch of a reading to give the voice maker as its example:
/// whole words, `min` to `max` seconds long, as long as it can be within
/// that, with no pause longer than a second inside. Returns its start and
/// end (with a little room) and its words.
pub fn pick_reference(words: &[Word], min: f64, max: f64) -> Option<(Time, Time, String)> {
    let mut best: Option<(usize, usize, f64)> = None;
    for a in 0..words.len() {
        for b in a..words.len() {
            if b > a && (words[b].start - words[b - 1].end).as_seconds() > 1.0 {
                break;
            }
            let len = (words[b].end - words[a].start).as_seconds();
            if len > max {
                break;
            }
            if len >= min && best.is_none_or(|(_, _, l)| len > l) {
                best = Some((a, b, len));
            }
        }
    }
    let (a, b, _) = best?;
    let room = Time::from_seconds(0.15);
    let text = words[a..=b].iter().map(|w| w.text.trim()).collect::<Vec<_>>().join(" ");
    Some(((words[a].start - room).max(Time::ZERO), words[b].end + room, text))
}

/// Pieces of `len` samples, each `size` long (the last may be shorter),
/// overlapping by `overlap`.
pub fn windows(len: usize, size: usize, overlap: usize) -> Vec<(usize, usize)> {
    let size = size.max(1);
    let step = size.saturating_sub(overlap).max(1);
    let mut out = Vec::new();
    let mut a = 0;
    while a < len {
        let b = (a + size).min(len);
        out.push((a, b));
        if b == len {
            break;
        }
        a += step;
    }
    out
}

/// Joins pieces made from [`windows`] (scaled by `scale` samples out per
/// sample in), crossfading the overlaps.
pub fn join_windows(parts: &[(usize, Vec<f32>)], overlap: usize) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    for (start, piece) in parts {
        let start = *start;
        if out.len() <= start {
            out.resize(start, 0.0);
            out.extend_from_slice(piece);
            continue;
        }
        let shared = (out.len() - start).min(piece.len()).min(overlap.max(1));
        for i in 0..shared {
            let g = (i as f32 + 0.5) / shared as f32;
            out[start + i] = out[start + i] * (1.0 - g) + piece[i] * g;
        }
        out.truncate(start + shared);
        out.extend_from_slice(&piece[shared..]);
    }
    out
}

/// In-place radix-2 FFT of `re` + i`im` (length a power of two).
pub fn fft(re: &mut [f64], im: &mut [f64]) {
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
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
        }
        len <<= 1;
    }
}

/// The linear spectrogram as OpenVoice computes it: reflect padding of
/// (n_fft - hop) / 2, a periodic Hann window, no centring, magnitude
/// sqrt(re² + im² + 1e-6). Frames of n_fft / 2 + 1 bins.
pub fn spectrogram(samples: &[f32], n_fft: usize, hop: usize) -> Vec<Vec<f32>> {
    let pad = (n_fft - hop) / 2;
    if samples.len() < 2 {
        return Vec::new();
    }
    let reflect = |i: isize| -> f32 {
        let n = samples.len() as isize;
        let mut i = i;
        if i < 0 {
            i = -i;
        }
        if i >= n {
            i = 2 * (n - 1) - i;
        }
        samples[i.clamp(0, n - 1) as usize]
    };
    let total = samples.len() + 2 * pad;
    if total < n_fft {
        return Vec::new();
    }
    let frames = 1 + (total - n_fft) / hop;
    let window: Vec<f64> = (0..n_fft).map(|n| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / n_fft as f64).cos()).collect();
    let mut out = Vec::with_capacity(frames);
    let (mut re, mut im) = (vec![0.0f64; n_fft], vec![0.0f64; n_fft]);
    for f in 0..frames {
        for k in 0..n_fft {
            re[k] = reflect((f * hop + k) as isize - pad as isize) as f64 * window[k];
            im[k] = 0.0;
        }
        fft(&mut re, &mut im);
        out.push((0..=n_fft / 2).map(|k| (re[k] * re[k] + im[k] * im[k] + 1e-6).sqrt() as f32).collect());
    }
    out
}

/// Repeatable normal noise (xorshift and Box–Muller).
pub fn noise(seed: u64, n: usize) -> Vec<f32> {
    let mut x = seed.max(1);
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        ((x >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    };
    (0..n).map(|_| ((-2.0 * next().ln()).sqrt() * (2.0 * std::f64::consts::PI * next()).cos()) as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, secs: f32, rate: u32, amp: f32) -> Vec<f32> {
        (0..(secs * rate as f32) as usize).map(|i| amp * (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin()).collect()
    }

    #[test]
    fn wav_files_round_trip_and_stereo_becomes_mono() {
        let t = tone(220.0, 0.1, 8000, 0.5);
        let (back, rate) = parse_wav(&wav_bytes(&t, 8000)).unwrap();
        assert_eq!(rate, 8000);
        assert_eq!(back.len(), t.len());
        assert!(back.iter().zip(&t).all(|(a, b)| (a - b).abs() < 1e-3));
        // A float stereo file with an extra chunk before the data.
        let mut f = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        f.extend_from_slice(&16u32.to_le_bytes());
        f.extend_from_slice(&3u16.to_le_bytes());
        f.extend_from_slice(&2u16.to_le_bytes());
        f.extend_from_slice(&16000u32.to_le_bytes());
        f.extend_from_slice(&(16000u32 * 8).to_le_bytes());
        f.extend_from_slice(&8u16.to_le_bytes());
        f.extend_from_slice(&32u16.to_le_bytes());
        f.extend_from_slice(b"LIST");
        f.extend_from_slice(&3u32.to_le_bytes());
        f.extend_from_slice(b"abc\0");
        f.extend_from_slice(b"data");
        f.extend_from_slice(&16u32.to_le_bytes());
        for v in [0.5f32, 0.1, -0.2, -0.4] {
            f.extend_from_slice(&v.to_le_bytes());
        }
        let (m, r) = parse_wav(&f).unwrap();
        assert_eq!(r, 16000);
        assert_eq!(m.len(), 2);
        assert!((m[0] - 0.3).abs() < 1e-6 && (m[1] + 0.3).abs() < 1e-6);
        assert!(parse_wav(b"not a wav").is_err());
    }

    #[test]
    fn resampling_keeps_length_and_pitch() {
        let t = tone(200.0, 1.0, 48_000, 0.5);
        let r = resample(&t, 48_000, 16_000);
        assert_eq!(r.len(), 16_000);
        // Still 200 Hz: about 400 zero crossings a second.
        let crossings = r.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
        assert!((390..=410).contains(&crossings), "{crossings}");
        assert_eq!(resample(&t, 48_000, 48_000).len(), t.len());
        assert_eq!(resample(&r, 16_000, 24_000).len(), 24_000);
    }

    #[test]
    fn loudness_is_matched_on_speech_not_pauses() {
        let mut quiet = tone(200.0, 0.5, 16_000, 0.05);
        quiet.extend(vec![0.0; 8000]);
        let loud = tone(200.0, 0.5, 16_000, 0.4);
        let target = speech_rms(&loud, 16_000);
        let matched = match_loudness(&quiet, 16_000, target);
        assert!((speech_rms(&matched, 16_000) - target).abs() < 0.02, "pauses don't pull the level down");
        // Never clips.
        let hot = match_loudness(&tone(200.0, 0.2, 16_000, 0.5), 16_000, 5.0);
        assert!(hot.iter().all(|s| s.abs() <= 0.981));
        assert_eq!(match_loudness(&[0.0; 10], 16_000, 0.3), vec![0.0; 10]);
    }

    #[test]
    fn silence_is_trimmed_with_a_little_breath_left() {
        let mut s = vec![0.0; 16_000];
        s.extend(tone(200.0, 0.5, 16_000, 0.3));
        s.extend(vec![0.0; 16_000]);
        let t = trim_silence(&s, 16_000);
        let secs = t.len() as f32 / 16_000.0;
        assert!((0.55..0.62).contains(&secs), "{secs}");
        assert!(trim_silence(&[0.0; 1000], 16_000).is_empty());
    }

    #[test]
    fn a_word_is_fitted_to_its_place() {
        let w = tone(200.0, 0.5, 1000, 0.5);
        assert_eq!(fit_length(&w, 600, 1000).len(), 600);
        assert_eq!(fit_length(&w, 600, 1000)[550], 0.0, "short words are padded at the end");
        let squeezed = fit_length(&w, 450, 1000);
        assert_eq!(squeezed.len(), 450);
        assert!(squeezed[449].abs() < 1e-6, "the cut fades out");
    }

    #[test]
    fn a_word_sped_up_keeps_its_pitch() {
        let crossings = |s: &[f32]| s.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count() as f32 / (s.len() as f32 / 48_000.0);
        let w = tone(200.0, 1.0, 48_000, 0.5);
        let fast = stretch(&w, 1.15, 48_000);
        assert!((fast.len() as f32 - 48_000.0 / 1.15).abs() < 2.0, "{}", fast.len());
        let hz = crossings(&fast[2000..fast.len() - 2000]) / 2.0;
        assert!((hz - 200.0).abs() < 6.0, "still 200 Hz, not 230: {hz}");
        // Steady level: no holes or bumps where the pieces join.
        let mid = &fast[2000..fast.len() - 2000];
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        for piece in mid.chunks(1440) {
            assert!((rms(piece) - 0.354).abs() < 0.05, "{}", rms(piece));
        }
        // Fitting uses it: the squeezed word is still 200 Hz.
        let fitted = fit_length(&w, 44_000, 48_000);
        assert!((crossings(&fitted[2000..40_000]) / 2.0 - 200.0).abs() < 6.0);
        assert_eq!(stretch(&w, 1.0, 48_000), w);
        assert!(stretch(&[], 1.1, 48_000).is_empty());
    }

    #[test]
    fn the_patch_keeps_the_edges_and_crossfades_into_the_word() {
        let orig = vec![0.5f32; 100];
        let word = vec![-0.5f32; 60];
        let p = patch(&orig, &word, 20, 10);
        assert_eq!(p.len(), 100);
        assert!(p[..20].iter().all(|s| *s == 0.5) && p[80..].iter().all(|s| *s == 0.5), "edges unchanged");
        assert!(p[35..65].iter().all(|s| (*s + 0.5).abs() < 1e-6), "the middle is the new word");
        assert!(p[20] > 0.3 && p[29] < 0.0 && p[79] > 0.3, "it fades in and out");
    }

    #[test]
    fn the_reference_is_a_long_unbroken_stretch_of_whole_words() {
        let w = |t: &str, a: f64, b: f64| Word::new(t, Time::from_seconds(a), Time::from_seconds(b));
        let words: Vec<Word> = (0..30).map(|i| w(&format!("w{i}"), i as f64 * 0.5, i as f64 * 0.5 + 0.4)).collect();
        let (a, b, text) = pick_reference(&words, 6.0, 10.0).unwrap();
        let len = (b - a).as_seconds();
        assert!((9.5..=10.4).contains(&len), "{len}");
        assert!(text.starts_with("w0 w1"));
        // A long pause splits stretches.
        let mut gap = words.clone();
        for x in gap.iter_mut().skip(5) {
            x.start = x.start + Time::from_seconds(3.0);
            x.end = x.end + Time::from_seconds(3.0);
        }
        let (a, _, text) = pick_reference(&gap, 6.0, 10.0).unwrap();
        assert!(a >= Time::from_seconds(5.0) && text.starts_with("w5"), "{text}");
        assert!(pick_reference(&words[..3], 6.0, 10.0).is_none());
    }

    #[test]
    fn windows_cover_everything_and_join_back() {
        assert_eq!(windows(10, 4, 1), vec![(0, 4), (3, 7), (6, 10)]);
        assert_eq!(windows(3, 4, 1), vec![(0, 3)]);
        assert!(windows(0, 4, 1).is_empty());
        let src: Vec<f32> = (0..10).map(|i| i as f32).collect();
        let parts: Vec<(usize, Vec<f32>)> = windows(10, 4, 1).into_iter().map(|(a, b)| (a, src[a..b].to_vec())).collect();
        assert_eq!(join_windows(&parts, 1), src);
    }

    #[test]
    fn the_spectrogram_finds_a_tone_in_its_bin() {
        assert_eq!(windows(1, 1, 0), vec![(0, 1)]);
        let (mut re, mut im) = (vec![0.0, 1.0, 0.0, 0.0], vec![0.0; 4]);
        fft(&mut re, &mut im);
        assert!((re[0] - 1.0).abs() < 1e-9 && (im[1] + 1.0).abs() < 1e-9);
        // 22050 Hz rate, 1024 points: bin k is k * 21.5 Hz; 1077 Hz is bin 50.
        let t = tone(1076.66, 0.5, 22_050, 0.5);
        let spec = spectrogram(&t, 1024, 256);
        assert_eq!(spec.len(), 1 + (t.len() + 768 - 1024) / 256);
        assert_eq!(spec[0].len(), 513);
        let peak = (0..513).max_by(|a, b| spec[10][*a].total_cmp(&spec[10][*b])).unwrap();
        assert_eq!(peak, 50);
        assert!(spec[10][300] < 0.1);
    }

    #[test]
    fn noise_is_repeatable_and_normal() {
        let n = noise(7, 20_000);
        assert_eq!(n, noise(7, 20_000));
        let mean = n.iter().sum::<f32>() / n.len() as f32;
        let var = n.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / n.len() as f32;
        assert!(mean.abs() < 0.05 && (var - 1.0).abs() < 0.05, "{mean} {var}");
    }
}
