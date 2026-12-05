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
    if !asset.audio.is_default_pick() {
        h = fnv(format!("{}:{:?}", asset.audio.track, asset.audio.ears).as_bytes(), h);
    }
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
/// returns false to stop. Works a second at a time, so an hour-long podcast
/// needs no more memory than a short clip: the cleaned sound goes to a
/// scratch file while its loudness is measured, then is levelled into the copy.
pub fn prepare(asset: &Asset, preset: VoicePreset, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<PathBuf> {
    let out = cleaned_path(asset, preset);
    if out.exists() {
        return Ok(out);
    }
    std::fs::create_dir_all(cache_dir()).map_err(|e| io(&out, e))?;
    let scratch = out.with_extension("raw.part");
    let result = prepare_into(asset, preset, &out, &scratch, progress);
    let _ = std::fs::remove_file(&scratch);
    result.map(|_| out)
}

fn prepare_into(asset: &Asset, preset: VoicePreset, out: &Path, scratch: &Path, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<()> {
    use std::io::{BufReader, BufWriter, Read};
    let total = qassa_engine_samples(asset);
    let mut decoder = AudioDecoder::for_asset(asset, VOICE_RATE)?;
    let mut chain = Chain::new(preset);
    let mut meter =
        ebur128::EbuR128::new(1, VOICE_RATE, ebur128::Mode::I).map_err(|e| EngineError::File { path: asset.path.clone(), message: e.to_string() })?;
    let mut raw = BufWriter::new(std::fs::File::create(scratch).map_err(|e| io(scratch, e))?);
    let mut written = 0usize;
    let mut keep = |samples: &[f32], raw: &mut BufWriter<std::fs::File>, written: &mut usize| -> EngineResult<()> {
        let room = if total > 0 { total.saturating_sub(*written) } else { samples.len() };
        let samples = &samples[..samples.len().min(room)];
        let _ = meter.add_frames_f32(samples);
        for v in samples {
            raw.write_all(&v.to_le_bytes()).map_err(|e| io(scratch, e))?;
        }
        *written += samples.len();
        Ok(())
    };
    let chunk = VOICE_RATE as usize; // a second at a time
    let mut stereo = vec![0.0f32; chunk * 2];
    let mut mono = Vec::with_capacity(chunk);
    let mut cleaned = Vec::with_capacity(chunk * 2);
    let mut read = 0usize;
    let mut pos = 0i64;
    while (read < total || total == 0) && !decoder.at_end() {
        decoder.read(pos, &mut stereo)?;
        pos += chunk as i64;
        mono.clear();
        mono.extend(stereo.as_chunks::<2>().0.iter().map(|p| (p[0] + p[1]) * 0.5));
        if total > 0 {
            mono.truncate(total - read);
        }
        read += mono.len();
        cleaned.clear();
        chain.push(&mono, &mut cleaned);
        keep(&cleaned, &mut raw, &mut written)?;
        if !progress(0.9 * read as f32 / total.max(1) as f32) {
            return Err(EngineError::Cancelled);
        }
    }
    cleaned.clear();
    chain.finish(&mut cleaned);
    keep(&cleaned, &mut raw, &mut written)?;
    raw.flush().map_err(|e| io(scratch, e))?;
    drop(raw);
    let gain = meter.loudness_global().ok().filter(|l| l.is_finite()).map(|now| gain_for(now, TARGET_LUFS));

    // Second pass: level and write the copy.
    let tmp = out.with_extension("part");
    let mut wav = BufWriter::new(std::fs::File::create(&tmp).map_err(|e| io(&tmp, e))?);
    write_wav_header(&mut wav, written, VOICE_RATE).map_err(|e| io(&tmp, e))?;
    let mut src = BufReader::new(std::fs::File::open(scratch).map_err(|e| io(scratch, e))?);
    let mut four = [0u8; 4];
    for i in 0..written {
        src.read_exact(&mut four).map_err(|e| io(scratch, e))?;
        let v = f32::from_le_bytes(four);
        let v = gain.map_or(v, |g| soft_limit(v * g));
        wav.write_all(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).map_err(|e| io(&tmp, e))?;
        if i % (VOICE_RATE as usize * 10) == 0 && !progress(0.9 + 0.1 * i as f32 / written.max(1) as f32) {
            return Err(EngineError::Cancelled);
        }
    }
    wav.flush().map_err(|e| io(&tmp, e))?;
    drop(wav);
    std::fs::rename(&tmp, out).map_err(|e| io(out, e))
}

fn io(path: &Path, e: std::io::Error) -> EngineError {
    EngineError::File { path: path.display().to_string(), message: e.to_string() }
}

/// The whole chain for a preset on sound in memory: noise out, shape, even
/// out, level. (Files go through [`prepare`], a second at a time.)
pub fn polish(mono: &[f32], preset: VoicePreset, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<Vec<f32>> {
    let mut chain = Chain::new(preset);
    let mut out = Vec::with_capacity(mono.len() + VOICE_RATE as usize);
    for (i, part) in mono.chunks(VOICE_RATE as usize).enumerate() {
        chain.push(part, &mut out);
        if !progress(i as f32 * VOICE_RATE as f32 / mono.len().max(1) as f32) {
            return Err(EngineError::Cancelled);
        }
    }
    chain.finish(&mut out);
    out.truncate(mono.len());
    level(&mut out, TARGET_LUFS);
    Ok(out)
}

/// Takes noise out a piece at a time: DeepFilterNet, or RNNoise if it can't
/// start. Output lines up with the input (the look-ahead is dropped).
enum Denoiser {
    Deep { df: Box<df::tract::DfTract>, hop: usize, latency: usize, delay: usize, pending: Vec<f32>, enh: Vec<f32> },
    Rn { state: Box<DenoiseState<'static>>, delay: usize, pending: Vec<f32> },
}

impl Denoiser {
    fn new(limit_db: Option<f32>) -> Denoiser {
        use df::tract::{DfParams, DfTract, RuntimeParams};
        let rp = RuntimeParams::default_with_ch(1).with_atten_lim(limit_db.unwrap_or(100.0));
        let deep = std::panic::catch_unwind(DfParams::default).ok().and_then(|p| DfTract::new(p, &rp).ok()).filter(|d| d.sr == VOICE_RATE as usize);
        match deep {
            Some(df) => {
                let hop = df.hop_size;
                let delay = df.fft_size - hop + df.lookahead * hop;
                Denoiser::Deep { df: Box::new(df), hop, latency: delay, delay, pending: Vec::new(), enh: vec![0.0; hop] }
            }
            None => Denoiser::Rn { state: DenoiseState::new(), delay: DenoiseState::FRAME_SIZE, pending: Vec::new() },
        }
    }

    /// Feeds sound in; whatever is ready comes out into `out`.
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        match self {
            Denoiser::Deep { df, hop, delay, pending, enh, .. } => {
                use ndarray::{ArrayView2, ArrayViewMut2};
                pending.extend_from_slice(input);
                let mut used = 0;
                while pending.len() - used >= *hop {
                    let frame = &pending[used..used + *hop];
                    let noisy = ArrayView2::from_shape((1, *hop), frame).expect("one channel");
                    let clean = ArrayViewMut2::from_shape((1, *hop), &mut enh[..]).expect("one channel");
                    if df.process(noisy, clean).is_err() {
                        enh.copy_from_slice(frame);
                    }
                    let skip = (*delay).min(*hop);
                    out.extend_from_slice(&enh[skip..]);
                    *delay -= skip;
                    used += *hop;
                }
                pending.drain(..used);
            }
            Denoiser::Rn { state, delay, pending } => {
                const N: usize = DenoiseState::FRAME_SIZE;
                pending.extend_from_slice(input);
                let mut used = 0;
                let (mut fin, mut fout) = ([0.0f32; N], [0.0f32; N]);
                while pending.len() - used >= N {
                    for (d, s) in fin.iter_mut().zip(&pending[used..used + N]) {
                        *d = s * 32768.0;
                    }
                    state.process_frame(&mut fout, &fin);
                    let skip = (*delay).min(N);
                    out.extend(fout[skip..].iter().map(|s| s / 32768.0));
                    *delay -= skip;
                    used += N;
                }
                pending.drain(..used);
            }
        }
    }

    /// Runs on past the end so the last of the sound comes out.
    fn finish(&mut self, out: &mut Vec<f32>) {
        let tail = match self {
            // Enough zeros to push the look-ahead through and fill the last frame.
            Denoiser::Deep { hop, latency, pending, .. } => *latency + *hop * 2 - pending.len() % *hop,
            Denoiser::Rn { pending, .. } => DenoiseState::FRAME_SIZE * 2 - pending.len() % DenoiseState::FRAME_SIZE,
        };
        self.push(&vec![0.0; tail], out);
    }
}

/// Noise out, then the preset's filters and compressor, a piece at a time.
struct Chain {
    denoiser: Denoiser,
    filters: Vec<Biquad>,
    squash: Option<Compressor>,
    fed: usize,
    given: usize,
}

impl Chain {
    fn new(preset: VoicePreset) -> Chain {
        let r = VOICE_RATE as f32;
        let filters = match preset {
            VoicePreset::Natural => vec![Biquad::high_pass(60.0, r)],
            VoicePreset::Studio => vec![Biquad::high_pass(80.0, r), Biquad::peak(300.0, -2.0, 1.0, r), Biquad::peak(4500.0, 3.0, 0.8, r)],
            VoicePreset::Podcast => {
                vec![Biquad::high_pass(70.0, r), Biquad::low_shelf(160.0, 2.5, r), Biquad::peak(350.0, -1.5, 1.0, r), Biquad::peak(3500.0, 2.0, 0.9, r)]
            }
        };
        let squash = match preset {
            VoicePreset::Natural => None,
            VoicePreset::Studio => Some(Compressor::new(-24.0, 2.5)),
            VoicePreset::Podcast => Some(Compressor::new(-28.0, 4.0)),
        };
        let keep_room_db = if preset == VoicePreset::Natural { Some(15.0) } else { None };
        Chain { denoiser: Denoiser::new(keep_room_db), filters, squash, fed: 0, given: 0 }
    }

    fn shape(&mut self, from: usize, out: &mut [f32]) {
        for s in out[from..].iter_mut() {
            let mut v = *s;
            for f in self.filters.iter_mut() {
                v = f.run(v);
            }
            if let Some(c) = self.squash.as_mut() {
                v = c.run(v);
            }
            *s = v;
        }
    }

    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.fed += input.len();
        let from = out.len();
        self.denoiser.push(input, out);
        self.given += out.len() - from;
        self.shape(from, out);
    }

    /// The rest, up to exactly as much as went in.
    fn finish(&mut self, out: &mut Vec<f32>) {
        let from = out.len();
        self.denoiser.finish(out);
        let want = self.fed.saturating_sub(self.given);
        out.truncate(from + want);
        out.resize(from + want, 0.0);
        self.given += want;
        self.shape(from, out);
    }
}

/// DeepFilterNet on mono 48 kHz sound, lined up with the input. With
/// `limit_db`, noise is turned down by at most that much (keeps the room).
/// None if the model could not start (the caller falls back to RNNoise).
pub fn denoise_deep(input: &[f32], limit_db: Option<f32>, progress: &mut dyn FnMut(f32) -> bool) -> EngineResult<Option<Vec<f32>>> {
    let mut d = Denoiser::new(limit_db);
    if matches!(d, Denoiser::Rn { .. }) {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(input.len() + VOICE_RATE as usize);
    for (i, part) in input.chunks(VOICE_RATE as usize).enumerate() {
        d.push(part, &mut out);
        if !progress(i as f32 * VOICE_RATE as f32 / input.len().max(1) as f32) {
            return Err(EngineError::Cancelled);
        }
    }
    d.finish(&mut out);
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
struct Compressor {
    threshold: f32,
    ratio: f32,
    attack: f32,
    release: f32,
    env: f32,
}

impl Compressor {
    fn new(threshold: f32, ratio: f32) -> Compressor {
        let r = VOICE_RATE as f32;
        Compressor { threshold, ratio, attack: (-1.0 / (0.005 * r)).exp(), release: (-1.0 / (0.15 * r)).exp(), env: 0.0 }
    }
    fn run(&mut self, s: f32) -> f32 {
        let x = s.abs();
        let k = if x > self.env { self.attack } else { self.release };
        self.env = k * self.env + (1.0 - k) * x;
        let db = 20.0 * self.env.max(1e-6).log10();
        if db > self.threshold {
            s * 10f32.powf(-(db - self.threshold) * (1.0 - 1.0 / self.ratio) / 20.0)
        } else {
            s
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
    let gain = gain_for(now, target);
    samples.iter_mut().for_each(|s| *s = soft_limit(*s * gain));
}

fn gain_for(now: f64, target: f64) -> f32 {
    10f64.powf((target - now) / 20.0).clamp(0.1, 10.0) as f32
}

/// Straight up to 80 % of the ceiling, then a smooth knee below it.
fn soft_limit(v: f32) -> f32 {
    let knee = CEILING * 0.8;
    if v.abs() <= knee {
        v
    } else {
        let over = (v.abs() - knee) / (CEILING - knee);
        v.signum() * (knee + (CEILING - knee) * over.tanh())
    }
}

fn write_wav_header(f: &mut impl Write, samples: usize, rate: u32) -> std::io::Result<()> {
    let data = (samples * 2) as u32;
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
    f.write_all(&data.to_le_bytes())
}
