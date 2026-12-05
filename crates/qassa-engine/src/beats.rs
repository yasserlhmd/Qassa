//! Finding the beat of a song: where the hits are (rises in loudness), the
//! steady pulse they share (tempo), and where that pulse falls in time.
//! Then cutting a video so its cuts land on that pulse.

use crate::{Engine, EngineError, EngineResult};
use qassa_timeline::{AssetKind, Clip, Op, Time, TrackKind};

/// Onsets are looked at 100 times a second.
const FPS: f64 = 100.0;
/// Tempos Qassa looks for.
const MIN_BPM: f64 = 60.0;
const MAX_BPM: f64 = 180.0;

/// The beat of a song.
#[derive(Clone, Debug, PartialEq)]
pub struct Beats {
    pub bpm: f64,
    /// In seconds from the start of the samples.
    pub times: Vec<f64>,
}

/// How much louder each 10 ms got than the one before (never negative):
/// drums and plucks show as sharp peaks.
pub fn onsets(mono: &[f32], rate: u32) -> Vec<f32> {
    let hop = (rate as f64 / FPS).round().max(1.0) as usize;
    let frames = mono.len() / hop;
    let mut energy: Vec<f32> = (0..frames)
        .map(|i| {
            let s = &mono[i * hop..((i + 1) * hop).min(mono.len())];
            // High notes count more than low rumble: the change from sample to
            // sample stands for the bright part of the sound.
            let e: f32 = s.windows(2).map(|w| (w[1] - w[0]) * (w[1] - w[0])).sum::<f32>() + s.iter().map(|x| x * x).sum::<f32>() * 0.1;
            (1.0 + 1000.0 * e / s.len().max(1) as f32).ln()
        })
        .collect();
    if energy.is_empty() {
        return energy;
    }
    let mut out = vec![0.0f32; energy.len()];
    for i in 1..energy.len() {
        out[i] = (energy[i] - energy[i - 1]).max(0.0);
    }
    // Take away the local average so steady loudness doesn't count.
    let w = 8;
    let avg: Vec<f32> = (0..out.len())
        .map(|i| {
            let r = &out[i.saturating_sub(w)..(i + w + 1).min(out.len())];
            r.iter().sum::<f32>() / r.len() as f32
        })
        .collect();
    for (o, a) in out.iter_mut().zip(avg) {
        *o = (*o - a).max(0.0);
    }
    energy.clear();
    out
}

/// The beat in `mono` (one channel at `rate`), or `None` when there is no
/// steady pulse to follow (speech, silence, free-flowing music).
pub fn find_beats(mono: &[f32], rate: u32) -> Option<Beats> {
    let env = onsets(mono, rate);
    let n = env.len();
    // The real frame rate: a whole number of samples per frame.
    let fps = rate as f64 / (rate as f64 / FPS).round().max(1.0);
    let min_lag = (fps * 60.0 / MAX_BPM).floor() as usize;
    let max_lag = (fps * 60.0 / MIN_BPM).ceil() as usize;
    if n < max_lag * 4 {
        return None;
    }
    let total: f32 = env.iter().map(|x| x * x).sum();
    if total <= 1e-6 {
        return None;
    }
    // How well the hits line up with themselves `lag` frames later; tempos
    // near 120 are a little preferred, as most songs sit there.
    let acf = |lag: usize| -> f32 { env[..n - lag].iter().zip(&env[lag..]).map(|(a, b)| a * b).sum() };
    let weight = |lag: usize| -> f32 {
        let bpm = 60.0 * fps / lag as f64;
        (-0.5 * ((bpm / 120.0).log2() / 0.9).powi(2)).exp() as f32
    };
    let scores: Vec<f32> = (min_lag..=max_lag).map(|l| acf(l) * weight(l)).collect();
    let (best_i, &best) = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    // A real pulse stands out from the other tempos; noise lines up with
    // itself about as well at any of them.
    let raw: Vec<f32> = (min_lag..=max_lag).map(acf).collect();
    let mean = raw.iter().sum::<f32>() / raw.len() as f32;
    if raw[best_i] < mean * 2.0 || raw[best_i] / total < 0.05 {
        return None;
    }
    // Between whole frames, for a steadier tempo over a long song.
    let lag = best_i + min_lag;
    let refine = if best_i > 0 && best_i + 1 < scores.len() {
        let (a, b, c) = (scores[best_i - 1], best, scores[best_i + 1]);
        let d = a - 2.0 * b + c;
        if d.abs() > 1e-9 {
            (0.5 * (a - c) / d).clamp(-0.5, 0.5) as f64
        } else {
            0.0
        }
    } else {
        0.0
    };
    let coarse = lag as f64 + refine;
    // Where the pulse sits: the period (within 2% of the guess) and offset
    // whose grid catches the most hits. Searching both together keeps a
    // tempo a hair off from sliding the grid away from the hits.
    let near = |pos: f64| -> f32 {
        let i = pos.round() as isize;
        (i - 1..=i + 1).filter(|&k| k >= 0 && (k as usize) < n).map(|k| env[k as usize]).fold(0.0, f32::max)
    };
    let mut best_fit = (coarse, 0.0, f32::MIN);
    for step in -20..=20 {
        let period = coarse * (1.0 + step as f64 * 0.001);
        let offsets = (period * 4.0).ceil() as usize;
        for s in 0..offsets {
            let o = s as f64 * period / offsets as f64;
            let mut sum = 0.0;
            let mut pos = o;
            while pos < n as f64 {
                sum += near(pos);
                pos += period;
            }
            if sum > best_fit.2 {
                best_fit = (period, o, sum);
            }
        }
    }
    let (period, offset, _) = best_fit;
    let mut times = Vec::new();
    let mut pos = offset;
    while pos < n as f64 {
        // Each beat moves onto its own hit when one is within 20 ms.
        let i = pos.round() as isize;
        let hit = (i - 2..=i + 2).filter(|&k| k >= 0 && (k as usize) < n).max_by(|a, b| env[*a as usize].total_cmp(&env[*b as usize]));
        let at = match hit {
            Some(k) if env[k as usize] > 0.0 => k as f64,
            _ => pos,
        };
        times.push(at / fps);
        // Follow the song: the next beat is a period after this one's hit,
        // so a tempo a hair off doesn't drift away over a long song.
        pos = at + period;
    }
    Some(Beats { bpm: 60.0 * fps / period, times })
}

/// One clip to fit: how long it is now, and the longest it can be (`None`
/// for a picture, which can be any length). Times in seconds.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub length: f64,
    pub longest: Option<f64>,
}

/// New lengths for clips laid end to end from `start`, so every cut lands on
/// a beat. Each clip ends on the beat nearest its own end, at least `shortest`
/// long and never longer than it can be; a clip that can't reach any beat
/// keeps its length (cut down to the longest it can be).
pub fn fit_to_beats(start: f64, pieces: &[Piece], beats: &[f64], shortest: f64) -> Vec<f64> {
    let mut at = start;
    pieces
        .iter()
        .map(|p| {
            let wanted = at + p.length;
            let fits = |b: f64| b - at >= shortest - 1e-9 && p.longest.is_none_or(|l| b - at <= l + 1e-9);
            let end = beats
                .iter()
                .copied()
                .filter(|&b| fits(b))
                .min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))
                .unwrap_or_else(|| p.longest.map_or(wanted, |l| wanted.min(at + l)));
            let length = end - at;
            at = end;
            length
        })
        .collect()
}

/// What [`Engine::cut_to_beats`] did.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct BeatCut {
    pub bpm: f64,
    /// How many clips were fitted to the beat.
    pub clips: usize,
}

/// Music is read at this rate to find its beat: plenty for drums and bass.
const BEAT_RATE: u32 = 22_050;
/// Clips are never cut shorter than this.
const SHORTEST: f64 = 0.5;
/// Only this much music is read: beats keep their pace, and longer songs
/// would cost time for nothing.
const MOST_MUSIC: f64 = 600.0;

impl Engine {
    /// Lays the clips of the main video track end to end so every cut falls
    /// on a beat of the music. Each clip ends on the beat nearest its own end,
    /// never shorter than half a second and never longer than its recording.
    /// One undo step.
    pub fn cut_to_beats(&mut self) -> EngineResult<BeatCut> {
        let beats = music_beats(self.timeline())?;
        self.cut_on_beats(&beats)
    }

    /// The edit of [`Engine::cut_to_beats`] with beats found before (for
    /// finding them without holding the engine).
    pub fn cut_on_beats(&mut self, beats: &MusicBeats) -> EngineResult<BeatCut> {
        let (ops, clips) = beat_cut_ops(self.timeline(), beats)?;
        self.editor.apply("Cut to the beat", ops)?;
        Ok(BeatCut { bpm: beats.bpm, clips })
    }
}

/// The ops of [`Engine::cut_on_beats`] on `tl`, and how many clips they fit.
pub fn beat_cut_ops(tl: &qassa_timeline::Timeline, beats: &MusicBeats) -> EngineResult<(Vec<Op>, usize)> {
    let on_timeline = &beats.on_timeline;
    let track = tl
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.locked)
        .max_by_key(|t| t.clips.len())
        .filter(|t| t.clips.len() >= 2)
        .ok_or_else(|| EngineError::Invalid("add two or more clips first".into()))?;
    let room = |c: &Clip| -> Option<Time> {
        let a = tl.assets.get(&c.asset)?;
        a.is_bounded().then(|| c.unscaled(a.duration - c.source_in).max(c.duration))
    };
    let pieces: Vec<Piece> = track.clips.iter().map(|c| Piece { length: c.duration.as_seconds(), longest: room(c).map(Time::as_seconds) }).collect();
    let first = track.clips[0].start;
    let lengths = fit_to_beats(first.as_seconds(), &pieces, on_timeline, SHORTEST);

    let mut ops: Vec<Op> = track.clips.iter().map(|c| Op::RemoveClip { clip: c.id.clone() }).collect();
    let mut end = first.as_seconds();
    let mut at = first;
    for (c, len) in track.clips.iter().zip(lengths) {
        end += len;
        let mut n = c.clone();
        n.start = at;
        n.duration = (Time::from_seconds(end) - at).max(Time(1));
        if let Some(most) = room(c) {
            n.duration = n.duration.min(most);
        }
        at = n.end();
        ops.push(Op::InsertClip { track: track.id.clone(), clip: n });
    }
    Ok((ops, track.clips.len()))
}

/// The beats of the project's music, in timeline seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct MusicBeats {
    pub bpm: f64,
    pub on_timeline: Vec<f64>,
}

/// Reads the longest music clip and finds its beats. Slow (it decodes up to
/// ten minutes of sound), so callers run it on a copy of the timeline.
pub fn music_beats(tl: &qassa_timeline::Timeline) -> EngineResult<MusicBeats> {
    let music = tl
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Audio)
        .flat_map(|t| &t.clips)
        .filter(|c| tl.assets.get(&c.asset).is_some_and(|a| a.kind == AssetKind::Audio))
        .max_by_key(|c| c.duration)
        .ok_or_else(|| EngineError::Invalid("add music first".into()))?;
    let asset = &tl.assets[&music.asset];
    let seconds = (music.source_out() - music.source_in).as_seconds().clamp(0.0, MOST_MUSIC);
    let mono = read_mono(asset, music.source_in, seconds)?;
    let beats = find_beats(&mono, BEAT_RATE).ok_or_else(|| EngineError::Invalid("no clear beat in the music".into()))?;
    let on_timeline = beats
        .times
        .iter()
        .map(|&t| music.timeline_at(music.source_in + Time::from_seconds(t)))
        .filter(|&t| t >= music.start && t <= music.end())
        .map(Time::as_seconds)
        .collect();
    Ok(MusicBeats { bpm: beats.bpm, on_timeline })
}

/// The beats of a music file, as if it starts at the timeline's start. Slow
/// like [`music_beats`]: run it before taking the engine.
pub fn file_beats(path: &std::path::Path) -> EngineResult<MusicBeats> {
    let asset = qassa_media::asset_from_file("beats", path)?;
    let seconds = asset.duration.as_seconds().clamp(0.0, MOST_MUSIC);
    let mono = read_mono(&asset, Time::ZERO, seconds)?;
    let beats = find_beats(&mono, BEAT_RATE).ok_or_else(|| EngineError::Invalid("no clear beat in the music".into()))?;
    Ok(MusicBeats { bpm: beats.bpm, on_timeline: beats.times })
}

/// `seconds` of a file's sound from `from`, as one channel at [`BEAT_RATE`].
fn read_mono(asset: &qassa_timeline::Asset, from: Time, seconds: f64) -> EngineResult<Vec<f32>> {
    let mut decoder = qassa_media::AudioDecoder::for_asset(asset, BEAT_RATE)?;
    let total = (seconds * BEAT_RATE as f64) as usize;
    let start = (from.as_seconds() * BEAT_RATE as f64).round() as i64;
    let mut mono = Vec::with_capacity(total);
    let mut chunk = vec![0.0f32; BEAT_RATE as usize * 2];
    while mono.len() < total {
        let frames = (total - mono.len()).min(BEAT_RATE as usize);
        let buf = &mut chunk[..frames * 2];
        decoder.read(start + mono.len() as i64, buf)?;
        mono.extend(buf.as_chunks::<2>().0.iter().map(|s| (s[0] + s[1]) * 0.5));
    }
    Ok(mono)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click track: short bright clicks every beat, over soft noise.
    fn clicks(bpm: f64, first: f64, seconds: f64, rate: u32) -> Vec<f32> {
        let mut out = vec![0.0f32; (seconds * rate as f64) as usize];
        let mut seed = 7u32;
        for s in out.iter_mut() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *s = ((seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5) * 0.02;
        }
        let mut t = first;
        while t < seconds {
            let at = (t * rate as f64) as usize;
            for k in 0..(rate as usize / 50).min(out.len().saturating_sub(at)) {
                let decay = (-(k as f32) / (rate as f32 / 400.0)).exp();
                out[at + k] += (k as f32 * 0.9).sin() * 0.8 * decay;
            }
            t += 60.0 / bpm;
        }
        out
    }

    #[test]
    fn finds_the_tempo_and_where_the_beats_fall() {
        let rate = 22050;
        for (bpm, first) in [(120.0, 0.3), (92.0, 0.11), (140.0, 0.05)] {
            let b = find_beats(&clicks(bpm, first, 20.0, rate), rate).unwrap_or_else(|| panic!("no beat at {bpm}"));
            assert!((b.bpm - bpm).abs() < 1.5, "{bpm}: got {}", b.bpm);
            let period = 60.0 / bpm;
            for &t in b.times.iter().take(30) {
                let off = ((t - first) / period).fract();
                let off = off.min(1.0 - off) * period;
                assert!(off < 0.025, "{bpm}: beat at {t} is {off} s off; all {:?}", &b.times[..30.min(b.times.len())]);
            }
            assert!(b.times.len() as f64 >= 20.0 / period - 2.0);
        }
    }

    #[test]
    fn cuts_land_on_the_nearest_beat_that_fits() {
        let beats: Vec<f64> = (0..40).map(|i| i as f64 * 0.5).collect();
        let pieces = [
            Piece { length: 1.2, longest: None },       // 1.0 is nearer than 1.5
            Piece { length: 2.3, longest: Some(10.0) }, // 1.0 + 2.3 = 3.3, nearest beat 3.5
            Piece { length: 0.1, longest: None },       // at least 0.5 long, so 4.0
            Piece { length: 3.0, longest: Some(0.3) },  // no beat within 0.3: as long as it can be
        ];
        let got = fit_to_beats(0.0, &pieces, &beats, 0.5);
        assert_eq!(&got[..3], &[1.0, 2.5, 0.5]);
        assert!((got[3] - 0.3).abs() < 1e-9, "{got:?}");
    }

    #[test]
    fn no_beat_in_silence_or_noise() {
        assert!(find_beats(&vec![0.0; 22050 * 10], 22050).is_none());
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..22050 * 10)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5) * 0.3
            })
            .collect();
        assert!(find_beats(&noise, 22050).is_none());
        assert!(find_beats(&[0.1; 100], 22050).is_none());
    }
}
