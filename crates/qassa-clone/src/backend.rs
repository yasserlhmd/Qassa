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

/// How alike two tones are: 1 the same, 0 unrelated.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na * nb)
    }
}

/// Tones of the consent and of the reading at least this alike (cosine of
/// the voice changer's speaker tones) are taken as the same person. The
/// tone model (OpenVoice's reference encoder) gives one speaker's
/// recordings a high likeness; this is set high on purpose, so a reading by
/// someone else than the person who agreed is refused. A refusal only means
/// "read again", never a voice made from the wrong person.
pub const SAME_VOICE: f32 = 0.75;

/// Whether the reading's tone is the voice that gave the consent.
pub fn same_voice(consent: &[f32], reading: &[f32]) -> bool {
    cosine(consent, reading) >= SAME_VOICE
}

/// A stand-in voice changer: the tone is where the sound's pitch is (a bump
/// at its zero-crossing rate, so two hums of different pitch are different
/// voices and the same hum is the same voice); changing keeps the length
/// and the rhythm and multiplies by a hum set by the target tone. For tests,
/// with no model.
#[derive(Default)]
pub struct FakeConverter;

/// Hertz per bin of the stand-in tone.
const FAKE_BIN_HZ: f32 = 10.0;

impl Converter for FakeConverter {
    fn tone(&mut self, pcm: &[f32], rate: u32) -> CloneResult<Vec<f32>> {
        if pcm.is_empty() {
            return Err(CloneError::Model("nothing to listen to".into()));
        }
        let crossings = pcm.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count() as f32 * rate as f32 / pcm.len() as f32;
        let centre = crossings / 2.0 / FAKE_BIN_HZ;
        Ok((0..256).map(|i| (-((i as f32 - centre) / 2.0).powi(2)).exp()).collect())
    }

    fn convert(&mut self, pcm: &[f32], rate: u32, _from: &[f32], to: &[f32], progress: &mut dyn FnMut(f32) -> bool) -> CloneResult<(Vec<f32>, u32)> {
        if !progress(0.5) {
            return Err(CloneError::Cancelled);
        }
        let peak = to.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(10, |(i, _)| i);
        let hz = 80.0 + peak as f32 * FAKE_BIN_HZ * 0.5;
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

    #[test]
    fn the_stand_in_tone_tells_two_voices_apart() {
        let hum = |hz: f32, amp: f32| -> Vec<f32> { (0..48_000).map(|i| amp * (i as f32 * hz * std::f32::consts::TAU / 48_000.0).sin()).collect() };
        let mut v = FakeConverter;
        let consent = v.tone(&hum(220.0, 0.3), 48_000).unwrap();
        // The same voice, louder or softer: the same.
        assert!(same_voice(&consent, &v.tone(&hum(220.0, 0.1), 48_000).unwrap()));
        // Another voice (another pitch): refused.
        assert!(!same_voice(&consent, &v.tone(&hum(440.0, 0.3), 48_000).unwrap()));
        assert!(!same_voice(&consent, &v.tone(&hum(260.0, 0.3), 48_000).unwrap()));
        assert_eq!(cosine(&[1.0], &[1.0, 0.0]), 0.0, "different lengths never match");
        assert!(!same_voice(&[], &[]));
    }
}
