//! Voice clean-up: a copy of a file's sound with background noise taken out
//! (DeepFilterNet 3, MIT/Apache-2.0, model built in and run in pure Rust;
//! RNNoise through nnnoiseless if it can't start), shaped by a preset
//! (Studio, Natural, Podcast: filters and a gentle compressor) and its
//! loudness evened out to what phones expect (EBU R128). The copy is made
//! once per preset, kept in a cache folder, and played in place of the
//! original by any clip that has clean-up turned on. Nothing is downloaded.

use crate::{EngineError, EngineResult};
use nnnoiseless::DenoiseState;
use qassa_media::AudioDecoder;
use qassa_timeline::{Asset, VoicePreset};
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
    CACHE.get_or_init(|| std::env::temp_dir().join("qassa-voice"))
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
pub fn cleaned_path(asset: &Asset, preset: VoicePreset) -> PathBuf {
    let mut h = fnv(asset.path.as_bytes(), 0xcbf2_9ce4_8422_2325);
    h = fnv(preset.name().as_bytes(), h);
    if let Ok(meta) = std::fs::metadata(&asset.path) {
        h = fnv(&meta.len().to_le_bytes(), h);
        if let Ok(m) = meta.modified().map(|m| m.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()) {
            h = fnv(&m.to_le_bytes(), h);
        }
    }
    cache_dir().join(format!("{h:016x}.wav"))
}

pub fn is_ready(asset: &Asset, preset: VoicePreset) -> bool {
    cleaned_path(asset, preset).exists()
}

/// The file to play for an asset: the cleaned copy when asked for and made.
pub fn playback_path(asset: &Asset, clean: bool, preset: VoicePreset) -> String {
    if clean {
        let p = cleaned_path(asset, preset);
        if p.exists() {
            return p.to_string_lossy().into_owned();
        }
    }
    asset.path.clone()
}

/// Makes the cleaned copy if it isn't there yet. `progress` gets 0..1 and
/// returns false to stop.
pub fn prepare(asset: &Asset, preset: VoicePreset, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<PathBuf> {
    let out = cleaned_path(asset, preset);
    if out.exists() {
        return Ok(out);
    }
    let mono = decode_mono(asset, &mut |p| progress(p * 0.25))?;
    let clean = polish(&mono, preset, &mut |p| progress(0.25 + p * 0.75))?;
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
    let total = qassa_engine_samples(asset);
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

/// The whole chain for a preset: noise out, shape, even out, level.
pub fn polish(mono: &[f32], preset: VoicePreset, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<Vec<f32>> {
    let keep_room_db = if preset == VoicePreset::Natural { Some(15.0) } else { None };
    let mut out = match denoise_deep(mono, keep_room_db, progress)? {
        Some(v) => v,
        None => denoise(mono),
    };
    let r = VOICE_RATE as f32;
    let mut chain: Vec<Biquad> = match preset {
        VoicePreset::Natural => vec![Biquad::high_pass(60.0, r)],
        VoicePreset::Studio => vec![Biquad::high_pass(80.0, r), Biquad::peak(300.0, -2.0, 1.0, r), Biquad::peak(4500.0, 3.0, 0.8, r)],
        VoicePreset::Podcast => vec![Biquad::high_pass(70.0, r), Biquad::low_shelf(160.0, 2.5, r), Biquad::peak(350.0, -1.5, 1.0, r), Biquad::peak(3500.0, 2.0, 0.9, r)],
    };
    for f in chain.iter_mut() {
        out.iter_mut().for_each(|s| *s = f.run(*s));
    }
    match preset {
        VoicePreset::Natural => {}
        VoicePreset::Studio => compress(&mut out, -24.0, 2.5),
        VoicePreset::Podcast => compress(&mut out, -28.0, 4.0),
    }
    level(&mut out, TARGET_LUFS);
    Ok(out)
}

/// DeepFilterNet on mono 48 kHz sound, lined up with the input. With
/// `limit_db`, noise is turned down by at most that much (keeps the room).
/// None if the model could not start (the caller falls back to RNNoise).
pub fn denoise_deep(input: &[f32], limit_db: Option<f32>, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<Option<Vec<f32>>> {
    use df::tract::{DfParams, DfTract, RuntimeParams};
    use ndarray::{ArrayView2, ArrayViewMut2};
    let rp = RuntimeParams::default_with_ch(1).with_atten_lim(limit_db.unwrap_or(100.0));
    let Ok(params) = std::panic::catch_unwind(DfParams::default) else { return Ok(None) };
    let Ok(mut df) = DfTract::new(params, &rp) else { return Ok(None) };
    if df.sr != VOICE_RATE as usize {
        return Ok(None);
    }
    let hop = df.hop_size;
    // The model hears a little ahead; run on past the end and drop the delay.
    let delay = df.fft_size - hop + df.lookahead * hop;
    let frames = (input.len() + delay).div_ceil(hop);
    let mut out = Vec::with_capacity(frames * hop);
    let mut frame = vec![0.0f32; hop];
    let mut enh = vec![0.0f32; hop];
    for f in 0..frames {
        for (i, s) in frame.iter_mut().enumerate() {
            *s = input.get(f * hop + i).copied().unwrap_or(0.0);
        }
        let noisy = ArrayView2::from_shape((1, hop), &frame).expect("one channel");
        let clean = ArrayViewMut2::from_shape((1, hop), &mut enh).expect("one channel");
        if df.process(noisy, clean).is_err() {
            return Ok(None);
        }
        out.extend_from_slice(&enh);
        if f % 100 == 0 && !progress(f as f32 / frames as f32) {
            return Err(EngineError::Cancelled);
        }
    }
    out.drain(..delay.min(out.len()));
    out.truncate(input.len());
    out.resize(input.len(), 0.0);
    Ok(Some(out))
}

/// One second-order filter (RBJ cookbook), run sample by sample.
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn new(b: [f64; 3], a: [f64; 3]) -> Self {
        let n = |v: f64| (v / a[0]) as f32;
        Biquad { b: [n(b[0]), n(b[1]), n(b[2])], a: [n(a[1]), n(a[2])], z: [0.0; 2] }
    }
    fn parts(f: f32, q: f32, rate: f32) -> (f64, f64) {
        let w = std::f64::consts::TAU * f as f64 / rate as f64;
        (w.cos(), w.sin() / (2.0 * q as f64))
    }
    fn high_pass(f: f32, rate: f32) -> Self {
        let (c, al) = Self::parts(f, std::f32::consts::FRAC_1_SQRT_2, rate);
        Self::new([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    fn peak(f: f32, db: f32, q: f32, rate: f32) -> Self {
        let g = 10f64.powf(db as f64 / 40.0);
        let (c, al) = Self::parts(f, q, rate);
        Self::new([1.0 + al * g, -2.0 * c, 1.0 - al * g], [1.0 + al / g, -2.0 * c, 1.0 - al / g])
    }
    fn low_shelf(f: f32, db: f32, rate: f32) -> Self {
        let g = 10f64.powf(db as f64 / 40.0);
        let (c, al) = Self::parts(f, std::f32::consts::FRAC_1_SQRT_2, rate);
        let k = 2.0 * g.sqrt() * al;
        Self::new(
            [g * ((g + 1.0) - (g - 1.0) * c + k), 2.0 * g * ((g - 1.0) - (g + 1.0) * c), g * ((g + 1.0) - (g - 1.0) * c - k)],
            [(g + 1.0) + (g - 1.0) * c + k, -2.0 * ((g - 1.0) + (g + 1.0) * c), (g + 1.0) + (g - 1.0) * c - k],
        )
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// A gentle compressor: above `threshold` dB, level rises 1/`ratio` as fast.
/// Fast to catch, slow to let go, so words stay natural.
fn compress(samples: &mut [f32], threshold: f32, ratio: f32) {
    let r = VOICE_RATE as f32;
    let attack = (-1.0 / (0.005 * r)).exp();
    let release = (-1.0 / (0.15 * r)).exp();
    let mut env = 0.0f32;
    for s in samples.iter_mut() {
        let x = s.abs();
        let k = if x > env { attack } else { release };
        env = k * env + (1.0 - k) * x;
        let db = 20.0 * env.max(1e-6).log10();
        if db > threshold {
            let cut = (db - threshold) * (1.0 - 1.0 / ratio);
            *s *= 10f32.powf(-cut / 20.0);
        }
    }
}

fn qassa_engine_samples(asset: &Asset) -> usize {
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
