//! What a voice maker (text read in a copied voice) and a voice changer (a
//! reading turned into another voice) must do, so the app can use the real
//! models or the stand-ins in tests the same way.

use crate::profile::Profile;
use crate::{CloneError, CloneResult};

/// The example of a voice the maker learns from: a few seconds of the
/// person's live reading, at 16 kHz, and the words said in it.
pub struct Reference {
    pub pcm16k: Vec<f32>,
    pub text: String,
}

/// Makes text sound like a person's voice.
pub trait Cloner {
    /// A short name kept with each voice ("audar-flash").
    fn engine(&self) -> &'static str;
    /// Turns the example into what [`Cloner::speak`] needs later (speech
    /// codes for Audar), kept in the voice's [`Profile::codes`].
    fn build(&mut self, reference: &Reference, progress: &mut dyn FnMut(f32) -> bool) -> CloneResult<Vec<u32>>;
    /// Reads `text` (notes already applied) in the voice. Returns mono sound
    /// and its sample rate.
    fn speak(&mut self, profile: &Profile, text: &str, progress: &mut dyn FnMut(f32) -> bool) -> CloneResult<(Vec<f32>, u32)>;
}

/// Changes the voice of a recording into another voice, keeping the words,
/// the timing and the way they were said.
pub trait Converter {
    /// What a voice sounds like (its tone), from a recording of it.
    fn tone(&mut self, pcm: &[f32], rate: u32) -> CloneResult<Vec<f32>>;
    /// `pcm` (in the voice with tone `from`) said in the voice with tone `to`.
    fn convert(&mut self, pcm: &[f32], rate: u32, from: &[f32], to: &[f32], progress: &mut dyn FnMut(f32) -> bool) -> CloneResult<(Vec<f32>, u32)>;
}

/// A number from text, the same every time.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Seconds a stand-in voice takes for each word.
pub const FAKE_WORD_SECONDS: f32 = 0.35;
pub const FAKE_RATE: u32 = 24_000;

/// A stand-in voice maker: a hum whose pitch depends on the voice, as long
/// as the words would take. For tests, with no model.
#[derive(Default)]
pub struct FakeCloner;

impl Cloner for FakeCloner {
    fn engine(&self) -> &'static str {
        "fake"
    }

    fn build(&mut self, reference: &Reference, progress: &mut dyn FnMut(f32) -> bool) -> CloneResult<Vec<u32>> {
        if !progress(0.5) {
            return Err(CloneError::Cancelled);
        }
        if reference.pcm16k.is_empty() {
            return Err(CloneError::Model("the example is empty".into()));
        }
        let h = hash(&reference.text);
        Ok((0..8).map(|i| ((h >> (i * 8)) & 0xffff) as u32).collect())
    }

    fn speak(&mut self, profile: &Profile, text: &str, progress: &mut dyn FnMut(f32) -> bool) -> CloneResult<(Vec<f32>, u32)> {
        let words = text.split_whitespace().count();
        if words == 0 {
            return Err(CloneError::NoText);
        }
        if !progress(0.5) {
            return Err(CloneError::Cancelled);
        }
        let hz = 150.0 + (hash(&profile.id) % 100) as f32;
        let n = (words as f32 * FAKE_WORD_SECONDS * FAKE_RATE as f32) as usize;
        Ok(((0..n).map(|i| 0.25 * (i as f32 * hz * std::f32::consts::TAU / FAKE_RATE as f32).sin()).collect(), FAKE_RATE))
    }
}

/// A stand-in voice changer: the tone is a few simple measures of the
/// sound; changing keeps the length and the rhythm and multiplies by a hum
/// set by the target tone. For tests, with no model.
#[derive(Default)]
pub struct FakeConverter;

impl Converter for FakeConverter {
    fn tone(&mut self, pcm: &[f32], rate: u32) -> CloneResult<Vec<f32>> {
        if pcm.is_empty() {
            return Err(CloneError::Model("nothing to listen to".into()));
        }
        let level = (pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32).sqrt();
        let crossings = pcm.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count() as f32 * rate as f32 / pcm.len() as f32;
        let mut t = vec![0.0f32; 256];
        t[0] = level;
        t[1] = crossings / 1000.0;
        Ok(t)
    }

    fn convert(&mut self, pcm: &[f32], rate: u32, _from: &[f32], to: &[f32], progress: &mut dyn FnMut(f32) -> bool) -> CloneResult<(Vec<f32>, u32)> {
        if !progress(0.5) {
            return Err(CloneError::Cancelled);
        }
        let hz = 80.0 + to.get(1).copied().unwrap_or(0.1).abs() * 400.0;
        Ok((pcm.iter().enumerate().map(|(i, s)| s * (0.6 + 0.4 * (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin())).collect(), rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stand_in_maker_reads_as_long_as_the_words_take_in_its_own_pitch() {
        let mut c = FakeCloner;
        let codes = c.build(&Reference { pcm16k: vec![0.1; 16_000], text: "hello there".into() }, &mut |_| true).unwrap();
        assert_eq!(codes.len(), 8);
        assert!(c.build(&Reference { pcm16k: vec![], text: "x".into() }, &mut |_| true).is_err());
        let mut p = crate::profile::tests::sample("v1", 1);
        p.codes = codes;
        let (pcm, rate) = c.speak(&p, "one two three four", &mut |_| true).unwrap();
        assert_eq!(rate, FAKE_RATE);
        assert_eq!(pcm.len(), (4.0 * FAKE_WORD_SECONDS * FAKE_RATE as f32) as usize);
        assert!(matches!(c.speak(&p, "  ", &mut |_| true), Err(CloneError::NoText)));
        assert!(matches!(c.speak(&p, "x", &mut |_| false), Err(CloneError::Cancelled)));
    }

    #[test]
    fn the_stand_in_changer_keeps_length_and_follows_the_target() {
        let mut v = FakeConverter;
        let src: Vec<f32> = (0..16_000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        let from = v.tone(&src, 16_000).unwrap();
        assert_eq!(from.len(), 256);
        let to = vec![0.0, 0.5];
        let (out, rate) = v.convert(&src, 16_000, &from, &to, &mut |_| true).unwrap();
        assert_eq!((out.len(), rate), (src.len(), 16_000));
        assert_ne!(out, src);
        assert!(v.tone(&[], 16_000).is_err());
    }
}
