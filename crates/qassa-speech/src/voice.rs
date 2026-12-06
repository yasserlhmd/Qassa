//! Fits word times to where the voice actually is.
//!
//! Whisper's per-word times drift: a word often starts before the voice does
//! (inside the pause before it) or stops before the voice does, and word ends
//! run into the next word, so the pauses between words vanish and "Remove
//! pauses" finds only some of them. The sound itself says where the voice is:
//! each word is pulled in to the loud part of its span and its end carried on
//! while the voice goes on, never past where the next word starts.

use qassa_timeline::{Time, Word, TICKS_PER_SECOND};

/// Samples per second of the sound handed to the transcriber.
const RATE: usize = crate::SAMPLE_RATE as usize;
/// 10 ms frames.
const FRAME: usize = RATE / 100;
/// Quiet stretches shorter than this inside speech (a "t", a breath between
/// syllables) still count as voice.
const BRIDGE_FRAMES: usize = 8;
/// How far a word's end may be carried on into voice after it.
const MAX_CARRY_FRAMES: usize = 50;

fn frame_of(t: Time) -> usize {
    (t.0.max(0) as i128 * 100 / TICKS_PER_SECOND as i128) as usize
}

fn time_of(frame: usize) -> Time {
    Time(frame as i64 * (TICKS_PER_SECOND / 100))
}

/// Which 10 ms frames hold voice: louder than three times the quiet floor and
/// than 5 % of the loud level, with short gaps bridged.
pub fn voiced_frames(pcm: &[f32]) -> Vec<bool> {
    let rms: Vec<f32> = pcm.chunks(FRAME).map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt()).collect();
    if rms.is_empty() {
        return Vec::new();
    }
    let mut sorted = rms.clone();
    sorted.sort_by(f32::total_cmp);
    let at = |q: f32| sorted[((sorted.len() - 1) as f32 * q) as usize];
    let threshold = (at(0.1) * 3.0).max(at(0.95) * 0.05).max(1e-4);
    let mut voiced: Vec<bool> = rms.iter().map(|&r| r > threshold).collect();
    // Bridge short quiet gaps between voiced frames.
    let mut last_voice: Option<usize> = None;
    for i in 0..voiced.len() {
        if voiced[i] {
            if let Some(l) = last_voice {
                if i - l > 1 && i - l <= BRIDGE_FRAMES {
                    voiced[l + 1..i].iter_mut().for_each(|v| *v = true);
                }
            }
            last_voice = Some(i);
        }
    }
    voiced
}

/// Word times moved onto the voice in `pcm` (16 kHz mono). A word with no
/// voice under it at all keeps its times; times stay in order.
pub fn fit_to_voice(words: Vec<Word>, pcm: &[f32]) -> Vec<Word> {
    let voiced = voiced_frames(pcm);
    if voiced.is_empty() || !voiced.contains(&true) {
        return words;
    }
    let n = voiced.len();
    let starts: Vec<usize> = words.iter().map(|w| frame_of(w.start).min(n)).collect();
    let mut out: Vec<Word> = Vec::with_capacity(words.len());
    let mut floor = 0usize;
    for (i, w) in words.into_iter().enumerate() {
        let s = starts[i].max(floor);
        let e = frame_of(w.end).min(n).max(s);
        let Some(first) = (s..e).find(|&f| voiced[f]) else {
            let start = w.start.max(time_of(floor));
            floor = frame_of(w.end.max(start));
            out.push(Word::new(w.text, start, w.end.max(start)));
            continue;
        };
        let mut last = (first..e).rev().find(|&f| voiced[f]).unwrap_or(first) + 1;
        // Carry the end on while the voice goes on, up to where the next word starts.
        let limit = starts.get(i + 1).copied().unwrap_or(n).max(last).min(last + MAX_CARRY_FRAMES).min(n);
        while last < limit && voiced[last] {
            last += 1;
        }
        floor = last;
        out.push(Word::new(w.text, time_of(first), time_of(last)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::{find_pauses, PAUSE_MIN, PAUSE_PAD};

    fn secs(s: f64) -> Time {
        Time((s * TICKS_PER_SECOND as f64) as i64)
    }

    /// Voice (a tone over faint noise) in the given stretches of seconds.
    fn sound(total: f64, voice: &[(f64, f64)]) -> Vec<f32> {
        (0..(total * RATE as f64) as usize)
            .map(|i| {
                let t = i as f64 / RATE as f64;
                let noise = ((i * 7919 % 101) as f32 / 101.0 - 0.5) * 0.002;
                let on = voice.iter().any(|&(a, b)| t >= a && t < b);
                noise + if on { (t * 220.0 * std::f64::consts::TAU).sin() as f32 * 0.3 } else { 0.0 }
            })
            .collect()
    }

    fn near(t: Time, s: f64) -> bool {
        (t.0 - secs(s).0).abs() <= secs(0.03).0
    }

    #[test]
    fn early_word_times_land_on_the_voice_so_every_pause_is_found() {
        // Three words with two one-second pauses; Whisper's times run early and
        // close the gaps: each word ends where the next starts.
        let pcm = sound(6.0, &[(0.5, 1.5), (2.5, 3.5), (4.5, 5.5)]);
        let words = vec![Word::new("one", secs(0.3), secs(2.2)), Word::new("two", secs(2.2), secs(4.2)), Word::new("three", secs(4.2), secs(5.3))];
        assert!(find_pauses(&words, Some(secs(6.0)), PAUSE_MIN, PAUSE_PAD).len() <= 1);
        let fitted = fit_to_voice(words, &pcm);
        assert!(near(fitted[0].start, 0.5) && near(fitted[0].end, 1.5), "{fitted:?}");
        assert!(near(fitted[1].start, 2.5) && near(fitted[1].end, 3.5), "{fitted:?}");
        // The last word stopped early; its end follows the voice to 5.5 s.
        assert!(near(fitted[2].start, 4.5) && near(fitted[2].end, 5.5), "{fitted:?}");
        let inner = find_pauses(&fitted, Some(secs(6.0)), PAUSE_MIN, PAUSE_PAD).into_iter().filter(|&(a, b)| a > secs(1.0) && b < secs(5.0)).count();
        assert_eq!(inner, 2);
    }

    #[test]
    fn a_word_over_silence_keeps_its_times_and_order_holds() {
        let pcm = sound(3.0, &[(0.0, 1.0)]);
        let words = vec![Word::new("a", secs(0.0), secs(1.2)), Word::new("b", secs(1.5), secs(2.0))];
        let fitted = fit_to_voice(words, &pcm);
        assert!(near(fitted[0].end, 1.0));
        assert_eq!((fitted[1].start, fitted[1].end), (secs(1.5), secs(2.0)));
        assert!(fitted.windows(2).all(|w| w[0].end <= w[1].start));
    }

    #[test]
    fn short_gaps_inside_a_word_stay_part_of_it_and_silence_changes_nothing() {
        let pcm = sound(2.0, &[(0.2, 0.6), (0.65, 1.0)]);
        let fitted = fit_to_voice(vec![Word::new("word", secs(0.1), secs(1.1))], &pcm);
        assert!(near(fitted[0].start, 0.2) && near(fitted[0].end, 1.0), "{fitted:?}");
        let quiet = vec![0.0f32; RATE];
        let w = vec![Word::new("x", secs(0.1), secs(0.5))];
        assert_eq!(fit_to_voice(w.clone(), &quiet), w);
    }
}
