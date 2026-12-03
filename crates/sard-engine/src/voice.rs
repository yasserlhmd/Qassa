//! Voice clean-up: a copy of a file's sound with background noise taken out
//! (RNNoise, through the pure-Rust nnnoiseless, model built in) and its
//! loudness evened out to what phones expect (EBU R128). The copy is made
//! once, kept in a cache folder, and played in place of the original by any
//! clip that has clean-up turned on. Nothing is downloaded.

use crate::{EngineError, EngineResult};
use nnnoiseless::DenoiseState;
use sard_media::AudioDecoder;
use sard_timeline::Asset;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Cleaned voices are this rate (what RNNoise works at), mono.
pub const VOICE_RATE: u32 = 48_000;
/// Loudness of cleaned voices: the level social apps normalise to.
pub const TARGET_LUFS: f64 = -16.0;
/// Samples never go louder than this after levelling.
const CEILING: f32 = 0.95;

static CACHE: OnceLock<PathBuf> = OnceLock::new();

/// Where cleaned copies are kept. Set once at start-up; defaults to a
/// folder in the system's temporary directory.
pub fn set_cache_dir(dir: impl Into<PathBuf>) {
    let _ = CACHE.set(dir.into());
}

fn cache_dir() -> &'static Path {
    CACHE.get_or_init(|| std::env::temp_dir().join("sard-voice"))
}

/// FNV-1a: a stable hash, so cache names survive program updates.
fn fnv(bytes: &[u8], mut h: u64) -> u64 {
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// The cleaned copy's file. Its name changes when the original changes.
pub fn cleaned_path(asset: &Asset) -> PathBuf {
    let mut h = fnv(asset.path.as_bytes(), 0xcbf2_9ce4_8422_2325);
    if let Ok(meta) = std::fs::metadata(&asset.path) {
        h = fnv(&meta.len().to_le_bytes(), h);
        if let Ok(m) = meta.modified().map(|m| m.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()) {
            h = fnv(&m.to_le_bytes(), h);
        }
    }
    cache_dir().join(format!("{h:016x}.wav"))
}

pub fn is_ready(asset: &Asset) -> bool {
    cleaned_path(asset).exists()
}

/// The file to play for an asset: the cleaned copy when asked for and made.
pub fn playback_path(asset: &Asset, clean: bool) -> String {
    if clean {
        let p = cleaned_path(asset);
        if p.exists() {
            return p.to_string_lossy().into_owned();
        }
    }
    asset.path.clone()
}

/// Makes the cleaned copy if it isn't there yet. `progress` gets 0..1 and
/// returns false to stop.
pub fn prepare(asset: &Asset, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<PathBuf> {
    let out = cleaned_path(asset);
    if out.exists() {
        return Ok(out);
    }
    let mono = decode_mono(asset, progress)?;
    let mut clean = denoise(&mono);
    level(&mut clean, TARGET_LUFS);
    std::fs::create_dir_all(cache_dir()).map_err(|e| io(&out, e))?;
    let tmp = out.with_extension("part");
    write_wav(&tmp, &clean, VOICE_RATE).map_err(|e| io(&tmp, e))?;
    std::fs::rename(&tmp, &out).map_err(|e| io(&out, e))?;
    Ok(out)
}

fn io(path: &Path, e: std::io::Error) -> EngineError {
    EngineError::File { path: path.display().to_string(), message: e.to_string() }
}

fn decode_mono(asset: &Asset, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<Vec<f32>> {
    let mut decoder = AudioDecoder::open(&asset.path, VOICE_RATE)?;
    let total = sard_engine_samples(asset);
    let chunk = VOICE_RATE as usize; // a second at a time
    let mut stereo = vec![0.0f32; chunk * 2];
    let mut mono = Vec::with_capacity(total);
    let mut pos = 0i64;
    while (mono.len() < total || total == 0) && !decoder.at_end() {
        decoder.read(pos, &mut stereo)?;
        mono.extend(stereo.chunks_exact(2).map(|p| (p[0] + p[1]) * 0.5));
        pos += chunk as i64;
        if !progress(0.8 * mono.len() as f32 / total.max(1) as f32) {
            return Err(EngineError::Cancelled);
        }
    }
    if total > 0 {
        mono.truncate(total);
    }
    Ok(mono)
}

fn sard_engine_samples(asset: &Asset) -> usize {
    crate::to_samples(asset.duration, VOICE_RATE).max(0) as usize
}

/// Takes the noise out of mono 48 kHz sound. Output lines up with input.
pub fn denoise(input: &[f32]) -> Vec<f32> {
    const N: usize = DenoiseState::FRAME_SIZE;
    let mut state = DenoiseState::new();
    let mut out = Vec::with_capacity(input.len() + N);
    let mut frame_in = [0.0f32; N];
    let mut frame_out = [0.0f32; N];
    // One extra frame flushes the denoiser's one-frame delay.
    let frames = input.len().div_ceil(N) + 1;
    for f in 0..frames {
        for (i, s) in frame_in.iter_mut().enumerate() {
            *s = input.get(f * N + i).copied().unwrap_or(0.0) * 32768.0;
        }
        state.process_frame(&mut frame_out, &frame_in);
        out.extend(frame_out.iter().map(|s| s / 32768.0));
    }
    // Drop the delay so the voice stays in sync with the picture.
    out.drain(..N.min(out.len()));
    out.truncate(input.len());
    out
}

/// Integrated loudness in LUFS of mono 48 kHz sound, or None for silence.
pub fn loudness(samples: &[f32]) -> Option<f64> {
    let mut meter = ebur128::EbuR128::new(1, VOICE_RATE, ebur128::Mode::I).ok()?;
    meter.add_frames_f32(samples).ok()?;
    meter.loudness_global().ok().filter(|l| l.is_finite())
}

/// Turns the sound up or down to `target` LUFS, softly holding peaks under
/// the ceiling. Near-silence is left alone rather than blown up.
pub fn level(samples: &mut [f32], target: f64) {
    let Some(now) = loudness(samples) else { return };
    let gain = 10f64.powf((target - now) / 20.0).clamp(0.1, 10.0) as f32;
    for s in samples.iter_mut() {
        let v = *s * gain;
        // Gentle limiting: straight up to 80 % of the ceiling, then a smooth knee.
        let knee = CEILING * 0.8;
        *s = if v.abs() <= knee {
            v
        } else {
            let over = (v.abs() - knee) / (CEILING - knee);
            v.signum() * (knee + (CEILING - knee) * over.tanh())
        };
    }
}

fn write_wav(path: &Path, samples: &[f32], rate: u32) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let data = (samples.len() * 2) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?; // PCM
    f.write_all(&1u16.to_le_bytes())?; // mono
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * 2).to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data.to_le_bytes())?;
    for s in samples {
        f.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    f.flush()
}
