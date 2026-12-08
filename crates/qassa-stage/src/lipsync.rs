//! Lips that follow the voice, in any language. The shape comes from the
//! letters of the word being said (Arabic and English, from the captions'
//! word timing) and how open the mouth is comes from how loud the voice is
//! at that moment. With no words, loudness alone still moves the lips; this
//! needs no extra program or model.

use crate::figure::Mouth;

/// What a voice says and how loud it is, in the sound file's own time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VoiceTrack {
    /// (start, end, word) in seconds.
    pub words: Vec<(f64, f64, String)>,
    /// Loudness from 0 to 1, [`ENVELOPE_RATE`] values a second.
    pub envelope: Vec<f32>,
}

/// Loudness values per second.
pub const ENVELOPE_RATE: f64 = 100.0;

/// Shapes the mouth makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viseme {
    Rest,
    /// "a", "ا": wide open.
    A,
    /// "e", "i", "ي": open and wide.
    E,
    /// "o": round.
    O,
    /// "u", "w", "و": small and round.
    U,
    /// "m", "b", "p", "م", "ب": lips shut.
    M,
    /// "f", "v", "ف": almost shut.
    F,
    /// Other sounds: a little open.
    C,
}

impl Viseme {
    pub fn mouth(self) -> Mouth {
        let (open, wide) = match self {
            Viseme::Rest => (0.0, 1.0),
            Viseme::A => (1.0, 1.05),
            Viseme::E => (0.45, 1.3),
            Viseme::O => (0.8, 0.7),
            Viseme::U => (0.35, 0.55),
            Viseme::M => (0.0, 0.9),
            Viseme::F => (0.12, 1.1),
            Viseme::C => (0.32, 1.0),
        };
        Mouth { open, wide }
    }
}

/// The mouth shape for one letter, or None for a letter not sounded alone
/// (Arabic short-vowel marks, punctuation).
pub fn viseme_of(c: char) -> Option<Viseme> {
    let v = match c.to_ascii_lowercase() {
        'a' | 'ا' | 'آ' | 'أ' | 'إ' | 'ى' | 'ع' | 'ح' | 'ه' | 'ة' | 'ء' => Viseme::A,
        'e' | 'i' | 'y' | 'ي' | 'ئ' => Viseme::E,
        'o' => Viseme::O,
        'u' | 'w' | 'q' | 'و' | 'ؤ' => Viseme::U,
        'm' | 'b' | 'p' | 'م' | 'ب' => Viseme::M,
        'f' | 'v' | 'ف' => Viseme::F,
        c if c.is_alphabetic() && !('\u{064B}'..='\u{065F}').contains(&c) => Viseme::C,
        _ => return None,
    };
    Some(v)
}

impl VoiceTrack {
    /// Loudness at `t` seconds (0 outside the sound).
    pub fn loudness(&self, t: f64) -> f32 {
        if self.envelope.is_empty() || t < 0.0 {
            return 0.0;
        }
        let x = t * ENVELOPE_RATE;
        let i = x.floor() as usize;
        if i + 1 >= self.envelope.len() {
            return self.envelope.get(i).copied().unwrap_or(0.0);
        }
        let f = (x - i as f64) as f32;
        self.envelope[i] * (1.0 - f) + self.envelope[i + 1] * f
    }

    /// The letter shape being said at `t`, if inside a word.
    pub fn viseme(&self, t: f64) -> Option<Viseme> {
        let i = self.words.partition_point(|w| w.1 <= t);
        let (start, end, word) = self.words.get(i)?;
        if t < *start {
            return None;
        }
        let shapes: Vec<Viseme> = word.chars().filter_map(viseme_of).collect();
        if shapes.is_empty() {
            return Some(Viseme::C);
        }
        let p = ((t - start) / (end - start).max(1e-3)).clamp(0.0, 0.999);
        Some(shapes[(p * shapes.len() as f64) as usize])
    }

    /// How the mouth looks at `t`, smoothed over a few hundredths of a second
    /// so it never flickers.
    pub fn mouth(&self, t: f64) -> Mouth {
        let mut acc = Mouth { open: 0.0, wide: 0.0 };
        let taps = [-0.04, -0.02, 0.0, 0.02, 0.04];
        let weights = [0.15, 0.2, 0.3, 0.2, 0.15];
        for (dt, w) in taps.iter().zip(weights) {
            let m = self.mouth_raw(t + dt);
            acc.open += m.open * w;
            acc.wide += m.wide * w;
        }
        acc
    }

    fn mouth_raw(&self, t: f64) -> Mouth {
        let loud = self.loudness(t);
        let has_env = !self.envelope.is_empty();
        match self.viseme(t) {
            Some(v) => {
                let m = v.mouth();
                // Loudness opens or closes the shape; words alone use it as is.
                let k = if has_env { 0.35 + 0.75 * loud.min(1.0) } else { 1.0 };
                Mouth { open: m.open * k, wide: m.wide }
            }
            None if has_env && self.words.is_empty() => {
                // No words known: loudness alone, with a rounder mouth at times.
                let round = ((t * 7.3).sin() * 0.5 + 0.5) as f32;
                Mouth { open: (loud * 1.1).min(1.0), wide: 1.0 - 0.3 * round * loud }
            }
            None => Mouth::REST,
        }
    }

    /// Whether the voice is speaking around `t` (for nods and eyebrows).
    pub fn speaking(&self, t: f64) -> f32 {
        if self.words.is_empty() {
            return (self.loudness(t) * 1.5).min(1.0);
        }
        if self.viseme(t).is_some() {
            1.0
        } else {
            0.0
        }
    }
}

/// Loudness from sound samples (mono, `rate` a second): the level every
/// hundredth of a second, scaled so normal speech reaches about 1.
pub fn envelope(samples: &[f32], rate: u32) -> Vec<f32> {
    let step = (rate as f64 / ENVELOPE_RATE).max(1.0) as usize;
    let rms: Vec<f32> = samples.chunks(step).map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len().max(1) as f32).sqrt()).collect();
    // The loud end of speech, ignoring the very loudest moments.
    let mut sorted: Vec<f32> = rms.iter().copied().filter(|v| *v > 0.003).collect();
    if sorted.is_empty() {
        return vec![0.0; rms.len()];
    }
    sorted.sort_by(|a, b| a.total_cmp(b));
    let top = sorted[(sorted.len() as f32 * 0.9) as usize].max(1e-4);
    let floor = sorted[(sorted.len() as f32 * 0.1) as usize] * 0.8;
    rms.iter().map(|v| ((v - floor) / (top - floor).max(1e-4)).clamp(0.0, 1.2)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_shape_the_mouth_in_arabic_and_english() {
        assert_eq!(viseme_of('m'), Some(Viseme::M));
        assert_eq!(viseme_of('ب'), Some(Viseme::M));
        assert_eq!(viseme_of('ا'), Some(Viseme::A));
        assert_eq!(viseme_of('و'), Some(Viseme::U));
        assert_eq!(viseme_of('\u{064E}'), None, "a fatha mark is not a sound alone");
        assert_eq!(viseme_of(','), None);
    }

    #[test]
    fn the_mouth_moves_inside_words_and_rests_between() {
        let v = VoiceTrack { words: vec![(0.0, 0.5, "ماما".into()), (1.0, 1.4, "hello".into())], envelope: vec![] };
        assert_eq!(v.viseme(0.01), Some(Viseme::M));
        assert_eq!(v.viseme(0.2), Some(Viseme::A));
        assert_eq!(v.viseme(0.7), None);
        assert!(v.mouth(0.7).open < 0.05);
        assert!(v.mouth(0.2).open > 0.4);
        assert_eq!(v.speaking(1.2), 1.0);
    }

    #[test]
    fn loudness_alone_moves_the_lips() {
        let mut samples = vec![0.0f32; 16_000];
        for (i, s) in samples.iter_mut().enumerate().skip(8_000) {
            *s = (i as f32 * 0.3).sin() * 0.4;
        }
        let env = envelope(&samples, 16_000);
        assert_eq!(env.len(), 100);
        let v = VoiceTrack { words: vec![], envelope: env };
        assert!(v.mouth(0.2).open < 0.05, "quiet first half");
        assert!(v.mouth(0.8).open > 0.5, "loud second half");
    }
}
