//! The real voice changer: OpenVoice V2's tone colour converter (MIT,
//! commercial use allowed), in the ONNX export at
//! huggingface.co/moonbox-dev/OpenVoiceV2-ONNX. It works on the sound, not
//! on words, so it does not depend on the language.
//!
//! As that export's pipeline does: sound at 22.05 kHz; a linear spectrogram
//! ([`crate::audio::spectrogram`], 1024 points, hop 256); the tone of a
//! voice from `ref_encoder.onnx` (spectrogram [1, T, 513] → [1, 256]); and
//! `converter.onnx` (spectrogram [1, 513, T], noise [1, 192, T], source
//! and target tones [1, 256, 1] → sound [1, 1, 256·T]).
//!
//! tract needs fixed sizes, so both run on windows of [`WINDOW`] frames
//! (about 10 s), the last padded; the converted windows overlap a little
//! and are crossfaded together.

use crate::audio::{join_windows, noise, resample, spectrogram, windows};
use crate::backend::Converter;
use crate::hf;
use crate::models::{Digest, ModelFile};
use crate::{CloneError, CloneResult};
use std::path::{Path, PathBuf};
use tract_onnx::prelude::*;

pub const CONVERTER: ModelFile = ModelFile {
    file: "openvoice_v2_converter.onnx",
    url: hf!("moonbox-dev/OpenVoiceV2-ONNX", "1be2e319a10a88ff2d268eb1ec2977740df729f2", "fp16/converter.onnx"),
    approx_bytes: 64_313_099,
    digest: Digest::Sha256("22a79ab872d1fd3b9da5853f7725b97fddac1a6eee18f8478ea5d010973fa4c3"),
};
pub const TONE: ModelFile = ModelFile {
    file: "openvoice_v2_ref_encoder.onnx",
    url: hf!("moonbox-dev/OpenVoiceV2-ONNX", "1be2e319a10a88ff2d268eb1ec2977740df729f2", "fp16/ref_encoder.onnx"),
    approx_bytes: 1_635_922,
    digest: Digest::Sha256("50742432520f98aabe70148674109fbe66a33f3a73fa5cd014edd600830b6321"),
};
pub const FILES: [ModelFile; 2] = [CONVERTER, TONE];

pub const RATE: u32 = 22_050;
pub const N_FFT: usize = 1024;
pub const HOP: usize = 256;
pub const BINS: usize = N_FFT / 2 + 1;
/// Frames per window: 860 × 256 samples ≈ 10 s.
pub const WINDOW: usize = 860;
/// Frames shared by neighbouring windows (≈ 0.3 s), crossfaded.
pub const OVERLAP: usize = 24;
pub const TONE_SIZE: usize = 256;

type Plan = std::sync::Arc<TypedRunnableModel>;

fn err(e: TractError) -> CloneError {
    CloneError::Model(format!("{e:#}"))
}

fn plan(path: &Path, facts: &[Vec<usize>]) -> CloneResult<Plan> {
    let mut m = tract_onnx::onnx().model_for_path(path).map_err(err)?;
    for (i, shape) in facts.iter().enumerate() {
        m.set_input_fact(i, f32::fact(shape).into()).map_err(err)?;
    }
    m.into_optimized().map_err(err)?.into_runnable().map_err(err)
}

/// A spectrogram window (frames × bins) padded to `WINDOW` frames.
fn padded(spec: &[Vec<f32>]) -> Vec<f32> {
    let mut flat = vec![0.0f32; WINDOW * BINS];
    for (f, frame) in spec.iter().take(WINDOW).enumerate() {
        flat[f * BINS..(f + 1) * BINS].copy_from_slice(frame);
    }
    flat
}

/// The mean of tones measured on windows, weighted by how much of each
/// window is real sound.
pub fn mean_tone(parts: &[(Vec<f32>, usize)]) -> Vec<f32> {
    let total: usize = parts.iter().map(|(_, w)| *w).sum();
    let mut out = vec![0.0f32; TONE_SIZE];
    if total == 0 {
        return out;
    }
    for (t, w) in parts {
        for (o, v) in out.iter_mut().zip(t) {
            *o += v * *w as f32 / total as f32;
        }
    }
    out
}

pub struct OpenVoice {
    pub dir: PathBuf,
    tone_plan: Option<Plan>,
    convert_plan: Option<Plan>,
}

impl OpenVoice {
    pub fn new(dir: impl Into<PathBuf>) -> OpenVoice {
        OpenVoice { dir: dir.into(), tone_plan: None, convert_plan: None }
    }
}

impl Converter for OpenVoice {
    fn tone(&mut self, pcm: &[f32], rate: u32) -> CloneResult<Vec<f32>> {
        let spec = spectrogram(&resample(pcm, rate, RATE), N_FFT, HOP);
        if spec.is_empty() {
            return Err(CloneError::Model("the recording is too short".into()));
        }
        if self.tone_plan.is_none() {
            self.tone_plan = Some(plan(&TONE.path_in(&self.dir), &[vec![1, WINDOW, BINS]])?);
        }
        let p = self.tone_plan.as_ref().expect("loaded");
        let mut parts = Vec::new();
        for (a, b) in windows(spec.len(), WINDOW, 0) {
            let input = tract_ndarray::Array3::from_shape_vec((1, WINDOW, BINS), padded(&spec[a..b])).map_err(|e| CloneError::Model(e.to_string()))?;
            let out = p.run(tvec![input.into_tensor().into()]).map_err(err)?;
            let se = out[0].cast_to::<f32>().map_err(err)?;
            let v: Vec<f32> = se.to_plain_array_view::<f32>().map_err(err)?.iter().copied().collect();
            parts.push((v, b - a));
        }
        Ok(mean_tone(&parts))
    }

    fn convert(&mut self, pcm: &[f32], rate: u32, from: &[f32], to: &[f32], progress: &mut dyn FnMut(f32) -> bool) -> CloneResult<(Vec<f32>, u32)> {
        if from.len() != TONE_SIZE || to.len() != TONE_SIZE {
            return Err(CloneError::Model("a voice's tone is missing".into()));
        }
        let spec = spectrogram(&resample(pcm, rate, RATE), N_FFT, HOP);
        if spec.is_empty() {
            return Err(CloneError::Model("the recording is too short".into()));
        }
        if self.convert_plan.is_none() {
            self.convert_plan =
                Some(plan(&CONVERTER.path_in(&self.dir), &[vec![1, BINS, WINDOW], vec![1, 192, WINDOW], vec![1, TONE_SIZE, 1], vec![1, TONE_SIZE, 1]])?);
        }
        let p = self.convert_plan.as_ref().expect("loaded");
        let tone = |t: &[f32]| tract_ndarray::Array3::from_shape_vec((1, TONE_SIZE, 1), t.to_vec()).map(|a| a.into_tensor());
        let (src, tgt) = (tone(from).map_err(|e| CloneError::Model(e.to_string()))?, tone(to).map_err(|e| CloneError::Model(e.to_string()))?);
        let wins = windows(spec.len(), WINDOW, OVERLAP);
        let mut parts = Vec::new();
        for (k, (a, b)) in wins.iter().enumerate() {
            // [1, 513, T]: bins first.
            let flat = padded(&spec[*a..*b]);
            let spec_t = tract_ndarray::Array3::from_shape_fn((1, BINS, WINDOW), |(_, bin, f)| flat[f * BINS + bin]);
            let z = tract_ndarray::Array3::from_shape_vec((1, 192, WINDOW), noise(k as u64 + 1, 192 * WINDOW)).map_err(|e| CloneError::Model(e.to_string()))?;
            let out = p.run(tvec![spec_t.into_tensor().into(), z.into_tensor().into(), src.clone().into(), tgt.clone().into()]).map_err(err)?;
            let wav = out[0].cast_to::<f32>().map_err(err)?;
            let v: Vec<f32> = wav.to_plain_array_view::<f32>().map_err(err)?.iter().take((b - a) * HOP).copied().collect();
            parts.push((a * HOP, v));
            if !progress((k + 1) as f32 / wins.len() as f32) {
                return Err(CloneError::Cancelled);
            }
        }
        let mut out = join_windows(&parts, OVERLAP * HOP);
        out.truncate(resample(pcm, rate, RATE).len().max(1));
        Ok((out, RATE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_are_averaged_by_how_much_sound_each_window_had() {
        let mut a = vec![0.0; TONE_SIZE];
        a[0] = 1.0;
        let mut b = vec![0.0; TONE_SIZE];
        b[0] = 4.0;
        let m = mean_tone(&[(a, 3), (b, 1)]);
        assert!((m[0] - 1.75).abs() < 1e-6);
        assert_eq!(mean_tone(&[]), vec![0.0; TONE_SIZE]);
    }

    #[test]
    fn windows_are_padded_to_the_fixed_size() {
        let spec = vec![vec![1.0; BINS]; 3];
        let flat = padded(&spec);
        assert_eq!(flat.len(), WINDOW * BINS);
        assert_eq!(flat[3 * BINS - 1], 1.0);
        assert_eq!(flat[3 * BINS], 0.0);
        // Pinned to the export's revision.
        assert!(FILES.iter().all(|f| f.url.contains("OpenVoiceV2-ONNX") && f.url.contains("/resolve/1be2e319a10a88ff2d268eb1ec2977740df729f2/")));
    }
}
