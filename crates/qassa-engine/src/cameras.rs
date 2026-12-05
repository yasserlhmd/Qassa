//! Podcast cameras: recordings of the same talk lined up by their sound, then
//! a cut that shows whoever is talking.
//!
//! Each camera (or its own microphone) hears its own person loudest. The
//! sound of every camera is measured 50 times a second; the recordings are
//! lined up where their loudness rises and falls together; then, moment by
//! moment, the picture goes to the camera whose sound stands out most from
//! its own quiet. Shots are never shorter than two seconds, so the cut feels
//! calm, and when two people talk at once a wide shot (if there is one) shows
//! them both.

use crate::{Engine, EngineError, EngineResult};
use qassa_timeline::{AssetKind, Clip, Id, Op, Time, Timeline, Track, TrackKind};

/// Loudness is measured this many times a second.
pub const FPS: f64 = 50.0;
/// Sound is read at this rate: plenty for loudness, light to decode.
const RATE: u32 = 8_000;
/// How far apart two recordings may have started, at most.
const MOST_LAG: f64 = 60.0;
/// How much sound is compared to line recordings up.
const SYNC_SPAN: f64 = 300.0;
/// The shortest shot.
pub const SHORTEST_SHOT: f64 = 2.0;
/// Cameras looked at, at most.
pub const MOST_CAMERAS: usize = 4;

/// Loudness in dB, [`FPS`] times a second, of `mono` at `rate`.
pub fn levels(mono: &[f32], rate: u32) -> Vec<f32> {
    let hop = (rate as f64 / FPS).round().max(1.0) as usize;
    mono.chunks(hop)
        .map(|s| {
            let e = s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32;
            10.0 * (e + 1e-10).log10()
        })
        .collect()
}

/// How many frames `b` lags `a`: the same sound is at frame `i` in `a` and
/// at frame `i - lag` in `b`. Also how sure the match is (0 to 1): how far
/// the best match stands above the next best one elsewhere.
pub fn find_lag(a: &[f32], b: &[f32], most: usize) -> (i64, f32) {
    // Who is loud differs per microphone, but every microphone hears words
    // start at the same moments: compare those rises.
    let za = standard(&rises(a));
    let zb = standard(&rises(b));
    let most = most as i64;
    // Overlaps shorter than this say too little (5 s, less for short clips).
    let least = ((FPS as usize) * 5).min(za.len().min(zb.len()) / 2).max(1);
    let mut scores = Vec::with_capacity((2 * most + 1) as usize);
    for lag in -most..=most {
        // a[i] against b[i - lag].
        let from = lag.max(0) as usize;
        let to = za.len().min((zb.len() as i64 + lag).max(0) as usize);
        if to < from + least {
            scores.push(f32::MIN);
            continue;
        }
        let s: f32 = (from..to).map(|i| za[i] * zb[(i as i64 - lag) as usize]).sum();
        scores.push(s / (to - from) as f32);
    }
    let (best, top) = scores.iter().enumerate().fold((most as usize, f32::MIN), |m, (i, &s)| if s > m.1 { (i, s) } else { m });
    if top == f32::MIN {
        return (0, 0.0);
    }
    // The best score half a second or more away from the winner.
    let near = (FPS / 2.0) as usize;
    let runner = scores.iter().enumerate().filter(|(i, _)| i.abs_diff(best) > near).map(|(_, &s)| s).fold(f32::MIN, f32::max);
    let sure = if top <= 0.0 { 0.0 } else { ((top - runner.max(0.0)) / top).clamp(0.0, 1.0) };
    (best as i64 - most, sure)
}

/// How much louder each frame got than the one before (never negative), on
/// loudness kept within 50 dB of the loudest so digital silence doesn't swamp.
fn rises(x: &[f32]) -> Vec<f32> {
    let top = x.iter().copied().fold(f32::MIN, f32::max);
    let floor = top - 50.0;
    let mut out = vec![0.0; x.len()];
    for i in 1..x.len() {
        out[i] = (x[i].max(floor) - x[i - 1].max(floor)).max(0.0);
    }
    out
}

/// Mean taken away and scaled to one: loud and quiet microphones compare.
fn standard(x: &[f32]) -> Vec<f32> {
    let n = x.len().max(1) as f32;
    let mean = x.iter().sum::<f32>() / n;
    let sd = (x.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n).sqrt().max(1e-3);
    x.iter().map(|v| (v - mean) / sd).collect()
}

/// One shot of the cut: a camera from `from` to `to` (frames).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shot {
    pub from: usize,
    pub to: usize,
    pub camera: usize,
}

/// Who is talking, moment by moment. `levels[c]` is camera `c`'s loudness
/// on the shared clock (`None` where the camera has no recording). `wide`
/// is a camera that films everyone, shown when two talk at once. The first
/// camera is shown before anyone talks.
pub fn who_speaks(levels: &[Vec<Option<f32>>], wide: Option<usize>, shortest: usize) -> Vec<Shot> {
    let frames = levels.iter().map(Vec::len).max().unwrap_or(0);
    if frames == 0 || levels.is_empty() {
        return Vec::new();
    }
    // Each camera against its own quiet and its own talking: 0 is the
    // room, 1 is the person talking into it.
    let raw: Vec<Vec<f32>> = levels.iter().map(|l| scaled(l)).collect();
    let talk: Vec<Vec<f32>> = raw.iter().map(|l| smooth(l, (FPS * 0.4) as usize)).collect();
    let speakers: Vec<usize> = (0..levels.len()).filter(|&c| Some(c) != wide).collect();
    let mut pick = Vec::with_capacity(frames);
    let mut current = wide.unwrap_or(speakers.first().copied().unwrap_or(0));
    let mut waiting: Option<(usize, usize)> = None;
    let settle = (FPS * 0.3) as usize;
    for f in 0..frames {
        let at = |c: usize| talk[c].get(f).copied().unwrap_or(-1.0);
        let mut ranked: Vec<usize> = speakers.iter().copied().filter(|&c| at(c) >= 0.0).collect();
        ranked.sort_by(|&x, &y| at(y).total_cmp(&at(x)));
        let want = match ranked.as_slice() {
            [] => wide.unwrap_or(current),
            [one] => {
                if at(*one) > 0.35 {
                    *one
                } else {
                    current
                }
            }
            [first, second, ..] => {
                let (a, b) = (at(*first), at(*second));
                if a < 0.35 {
                    // Nobody is talking: stay.
                    current
                } else if wide.is_some() && b > 0.45 && b > a * 0.75 {
                    wide.unwrap_or(current)
                } else if a > b + 0.15 {
                    *first
                } else {
                    current
                }
            }
        };
        let want = if levels[want].get(f).copied().flatten().is_none() { current } else { want };
        // A change must hold a moment before the picture follows.
        if want != current {
            match waiting {
                Some((c, since)) if c == want => {
                    if f - since >= settle {
                        current = want;
                        waiting = None;
                    }
                }
                _ => waiting = Some((want, f)),
            }
        } else {
            waiting = None;
        }
        pick.push(current);
    }
    let mut shots: Vec<Shot> = Vec::new();
    for (f, &c) in pick.iter().enumerate() {
        match shots.last_mut() {
            Some(s) if s.camera == c => s.to = f + 1,
            _ => shots.push(Shot { from: f, to: f + 1, camera: c }),
        }
    }
    // Smoothing and waiting make a change late: move each cut back to where
    // the new person's first words began (up to a second and a bit).
    let back = (FPS * 1.2) as usize;
    for i in 1..shots.len() {
        let (old, new) = (shots[i - 1].camera, shots[i].camera);
        let f = shots[i].from;
        let at = |c: usize, k: usize| raw[c].get(k).copied().unwrap_or(-1.0);
        let mut cut = f;
        for k in (f.saturating_sub(back).max(shots[i - 1].from + 1)..f).rev() {
            if at(new, k) > 0.35 && at(new, k) > at(old, k) + 0.15 {
                cut = k;
            } else if at(old, k) > 0.35 && at(old, k) > at(new, k) + 0.15 {
                break;
            }
        }
        if levels[new].get(cut).copied().flatten().is_some() {
            shots[i - 1].to = cut;
            shots[i].from = cut;
        }
    }
    // Short shots join the one before (or after, at the start).
    let mut i = 0;
    while i < shots.len() {
        if shots[i].to - shots[i].from < shortest && shots.len() > 1 {
            let s = shots.remove(i);
            if i > 0 {
                shots[i - 1].to = s.to;
            } else {
                shots[0].from = s.from;
            }
            // Neighbours of the same camera become one shot.
            if i > 0 && i < shots.len() && shots[i - 1].camera == shots[i].camera {
                let next = shots.remove(i);
                shots[i - 1].to = next.to;
            }
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    shots
}

/// 0 at the camera's quiet (its 20th percentile), 1 at its talking (its
/// 95th percentile); -1 where it has no recording.
fn scaled(l: &[Option<f32>]) -> Vec<f32> {
    let mut known: Vec<f32> = l.iter().flatten().copied().collect();
    if known.is_empty() {
        return vec![-1.0; l.len()];
    }
    known.sort_by(f32::total_cmp);
    let q = |p: f64| known[((known.len() - 1) as f64 * p).round() as usize];
    let (quiet, loud) = (q(0.2), q(0.95));
    let span = (loud - quiet).max(6.0);
    l.iter().map(|v| v.map(|v| ((v - quiet) / span).clamp(0.0, 1.5)).unwrap_or(-1.0)).collect()
}

/// Moving average over `w` frames each side, leaving gaps (-1) alone.
fn smooth(x: &[f32], w: usize) -> Vec<f32> {
    let mut sum = vec![0.0f64; x.len() + 1];
    let mut count = vec![0usize; x.len() + 1];
    for (i, &v) in x.iter().enumerate() {
        sum[i + 1] = sum[i] + if v >= 0.0 { v as f64 } else { 0.0 };
        count[i + 1] = count[i] + usize::from(v >= 0.0);
    }
    (0..x.len())
        .map(|i| {
            if x[i] < 0.0 {
                return -1.0;
            }
            let (a, b) = (i.saturating_sub(w), (i + w + 1).min(x.len()));
            let n = count[b] - count[a];
            if n == 0 {
                -1.0
            } else {
                ((sum[b] - sum[a]) / n as f64) as f32
            }
        })
        .collect()
}

/// A camera of the cut: its clip, and where it starts once lined up.
#[derive(Clone, Debug)]
pub struct Camera {
    pub track: Id,
    pub clip: Clip,
    /// Where the clip goes so its sound lines up with the first camera's.
    pub start: Time,
    /// How sure the lining up is (1 for the first camera).
    pub sure: f32,
}

/// What [`plan_cameras`] found, to apply with [`Engine::switch_cameras`].
#[derive(Clone, Debug)]
pub struct CameraPlan {
    pub revision: u64,
    pub cameras: Vec<Camera>,
    /// In frames from the first camera's start.
    pub shots: Vec<Shot>,
    pub wide: Option<usize>,
}

impl CameraPlan {
    /// Whether some camera could not be lined up surely.
    pub fn unsure(&self) -> bool {
        self.cameras.iter().any(|c| c.sure < 0.08)
    }
}

/// The cameras of a project: the longest clip with sound on each unlocked,
/// shown picture track, the bottom track first. Two to four.
pub fn cameras_of(tl: &Timeline) -> EngineResult<Vec<(Id, Clip)>> {
    let mut out: Vec<(Id, Clip)> = tl
        .tracks
        .iter()
        .rev()
        .filter(|t| t.kind == TrackKind::Video && !t.locked && !t.hidden)
        .filter_map(|t| {
            t.clips
                .iter()
                .filter(|c| tl.assets.get(&c.asset).is_some_and(|a| a.kind == AssetKind::Video && a.has_audio))
                .max_by_key(|c| c.duration)
                .map(|c| (t.id.clone(), c.clone()))
        })
        .collect();
    out.truncate(MOST_CAMERAS);
    if out.len() < 2 {
        return Err(EngineError::Invalid("add a second camera first".into()));
    }
    if out.iter().any(|(_, c)| (c.speed - 1.0).abs() > 1e-6) {
        return Err(EngineError::Invalid("set the cameras back to normal speed first".into()));
    }
    Ok(out)
}

/// Reads every camera's sound, lines them up and finds who talks when.
/// Slow (it decodes all the sound), so callers run it on a copy of the
/// timeline. `wide` is the track of the camera that films everyone.
pub fn plan_cameras(tl: &Timeline, revision: u64, wide: Option<&Id>) -> EngineResult<CameraPlan> {
    let found = cameras_of(tl)?;
    let mut sound: Vec<Vec<f32>> = Vec::with_capacity(found.len());
    for (_, c) in &found {
        let asset = &tl.assets[&c.asset];
        sound.push(read_levels(asset, c.source_in, c.duration.as_seconds())?);
    }
    let span = (SYNC_SPAN * FPS) as usize;
    let most = (MOST_LAG * FPS) as usize;
    let first = &found[0].1;
    let mut cameras = Vec::with_capacity(found.len());
    for (i, (track, clip)) in found.iter().enumerate() {
        let (start, sure) = if i == 0 {
            (clip.start, 1.0)
        } else {
            let (lag, sure) = find_lag(&sound[0][..sound[0].len().min(span + most)], &sound[i][..sound[i].len().min(span + most)], most);
            // Frame k of this camera lines up with frame k + lag of the first.
            let at = first.start.as_seconds() + lag as f64 / FPS;
            (Time::from_seconds(at), sure)
        };
        cameras.push(Camera { track: track.clone(), clip: clip.clone(), start, sure });
    }
    // Every camera's loudness on the first camera's clock.
    let t0 = first.start.as_seconds();
    let frames = (first.duration.as_seconds() * FPS) as usize;
    let on_clock: Vec<Vec<Option<f32>>> = cameras
        .iter()
        .zip(&sound)
        .map(|(cam, l)| {
            let shift = ((cam.start.as_seconds() - t0) * FPS).round() as i64;
            (0..frames as i64).map(|f| usize::try_from(f - shift).ok().and_then(|k| l.get(k).copied())).collect()
        })
        .collect();
    let wide = wide.and_then(|w| cameras.iter().position(|c| &c.track == w));
    let shots = who_speaks(&on_clock, wide, (SHORTEST_SHOT * FPS) as usize);
    Ok(CameraPlan { revision, cameras, shots, wide })
}

/// A file's loudness over `seconds` from `from`.
fn read_levels(asset: &qassa_timeline::Asset, from: Time, seconds: f64) -> EngineResult<Vec<f32>> {
    let mut decoder = qassa_media::AudioDecoder::for_asset(asset, RATE)?;
    let total = (seconds * RATE as f64) as usize;
    let start = (from.as_seconds() * RATE as f64).round() as i64;
    let hop = (RATE as f64 / FPS) as usize;
    let mut out = Vec::with_capacity(total / hop + 1);
    let mut chunk = vec![0.0f32; RATE as usize * 2 * 4];
    let mut done = 0usize;
    while done < total {
        let frames = (total - done).min(RATE as usize * 4);
        let buf = &mut chunk[..frames * 2];
        decoder.read(start + done as i64, buf)?;
        let mono: Vec<f32> = buf.as_chunks::<2>().0.iter().map(|s| (s[0] + s[1]) * 0.5).collect();
        out.extend(levels(&mono, RATE));
        done += frames;
    }
    Ok(out)
}

/// What [`Engine::switch_cameras`] did.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraCut {
    pub cameras: usize,
    pub shots: usize,
    /// Some camera's sound did not clearly match: check the result.
    pub unsure: bool,
}

impl Engine {
    /// Cuts between the cameras as `plan` found: the shots go on the first
    /// camera's track (their own sound off), each camera's full sound goes
    /// on a sound track of its own, lined up, and the other cameras' picture
    /// tracks go away when nothing else is on them. One undo step.
    pub fn switch_cameras(&mut self, plan: &CameraPlan) -> EngineResult<CameraCut> {
        if plan.revision != self.editor.revision() {
            return Err(EngineError::Invalid("the project changed meanwhile; try again".into()));
        }
        if plan.shots.is_empty() || plan.cameras.len() < 2 {
            return Err(EngineError::Invalid("nothing to cut".into()));
        }
        let tl = self.timeline().clone();
        let main = &plan.cameras[0];
        let mut ops: Vec<Op> = plan.cameras.iter().map(|c| Op::RemoveClip { clip: c.clip.id.clone() }).collect();
        // Picture tracks that held only a camera go.
        for cam in &plan.cameras[1..] {
            if let Some(t) = tl.tracks.iter().find(|t| t.id == cam.track) {
                if t.clips.len() == 1 {
                    ops.push(Op::RemoveTrack { track: t.id.clone() });
                }
            }
        }
        let t0 = main.clip.start;
        // The part of the timeline a camera's file can show.
        let covered = |cam: &Camera| (cam.start - cam.clip.source_in, cam.start + (cam.clip.source_out() - cam.clip.source_in));
        for shot in &plan.shots {
            let cam = &plan.cameras[shot.camera];
            let from = t0 + Time::from_seconds(shot.from as f64 / FPS);
            let to = if shot.to as f64 / FPS >= main.clip.duration.as_seconds() - 0.5 / FPS {
                main.clip.end()
            } else {
                t0 + Time::from_seconds(shot.to as f64 / FPS)
            };
            // A camera that started late or stopped early can't fill the
            // whole shot: the main camera fills what it misses.
            let (lo, hi) = covered(cam);
            let (a, b) = (from.max(lo), to.min(hi));
            let mut pieces = vec![];
            if a < b {
                pieces.push((shot.camera, a, b));
            }
            if shot.camera != 0 {
                if a >= b {
                    pieces.push((0, from, to));
                } else {
                    pieces.push((0, from, a));
                    pieces.push((0, b, to));
                }
            }
            for (k, from, to) in pieces {
                let cam = &plan.cameras[k];
                let (lo, hi) = covered(cam);
                let (from, to) = (from.max(lo), to.min(hi));
                if from >= to {
                    continue;
                }
                let mut c = cam.clip.clone();
                c.id = self.new_id("clip");
                c.source_in = cam.clip.source_in + (from - cam.start);
                c.start = from;
                c.duration = to - from;
                c.volume = 0.0;
                c.layout = None;
                c.transition = None;
                c.motion = None;
                ops.push(Op::InsertClip { track: main.track.clone(), clip: c });
            }
        }
        // Each camera's sound, whole and lined up.
        let removed = ops.iter().filter(|o| matches!(o, Op::RemoveTrack { .. })).count();
        let at = tl.tracks.len() - removed;
        for (i, cam) in plan.cameras.iter().enumerate() {
            let id = self.new_id("track");
            let mut t = Track::new(id.clone(), TrackKind::Audio);
            t.name = format!("Camera {} sound", i + 1);
            ops.push(Op::AddTrack { index: at + i, track: t });
            let mut c = cam.clip.clone();
            c.id = self.new_id("clip");
            c.layout = None;
            c.transition = None;
            c.motion = None;
            c.framing = None;
            c.look = None;
            c.start = cam.start;
            if c.start < Time::ZERO {
                let cut = Time::ZERO - c.start;
                c.source_in = c.source_in + cut;
                c.duration = c.duration - cut;
                c.start = Time::ZERO;
            }
            if c.duration > Time::ZERO {
                ops.push(Op::InsertClip { track: id, clip: c });
            }
        }
        self.editor.apply("Switch cameras", ops)?;
        Ok(CameraCut { cameras: plan.cameras.len(), shots: plan.shots.len(), unsure: plan.unsure() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up loudness line: talk in bursts with pauses.
    fn speech(frames: usize, seed: u32) -> Vec<f32> {
        let mut x = seed;
        (0..frames)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                if (x >> 16) % 7 < 4 {
                    -20.0 + ((x >> 8) % 10) as f32
                } else {
                    -60.0
                }
            })
            .collect()
    }

    #[test]
    fn finds_how_far_apart_two_recordings_started() {
        let a = speech(3000, 1);
        // b started 37 frames later: its frame k is a's frame k + 37.
        let b: Vec<f32> = a[37..].iter().map(|v| v - 12.0).collect();
        let (lag, sure) = find_lag(&a, &b, 200);
        assert_eq!(lag, 37);
        assert!(sure > 0.3, "{sure}");
        // And earlier.
        let mut c = vec![-60.0; 50];
        c.extend_from_slice(&a);
        assert_eq!(find_lag(&a, &c, 200).0, -50);
    }

    #[test]
    fn short_or_silent_sound_stays_where_it_is() {
        assert_eq!(find_lag(&[], &[], 100), (0, 0.0));
        let a = speech(120, 3);
        let (lag, _) = find_lag(&a, &a, 3000);
        assert_eq!(lag, 0);
    }

    fn talk(frames: usize, on: &[(usize, usize)]) -> Vec<Option<f32>> {
        (0..frames).map(|f| Some(if on.iter().any(|&(a, b)| f >= a && f < b) { -15.0 } else { -45.0 + (f % 3) as f32 })).collect()
    }

    #[test]
    fn shows_whoever_is_talking_and_never_flickers() {
        let s = |x: f64| (x * FPS) as usize;
        // A talks 0–5 s and 12–20 s, B 5–12 s, with a short "mm" from A at 8 s.
        let a = talk(s(20.0), &[(0, s(5.0)), (s(8.0), s(8.3)), (s(12.0), s(20.0))]);
        let b = talk(s(20.0), &[(s(5.0), s(12.0))]);
        let shots = who_speaks(&[a, b], None, s(SHORTEST_SHOT));
        let cams: Vec<usize> = shots.iter().map(|x| x.camera).collect();
        assert_eq!(cams, vec![0, 1, 0], "{shots:?}");
        let near = |f: usize, secs: f64| (f as f64 / FPS - secs).abs() < 0.8;
        assert!(near(shots[1].from, 5.0) && near(shots[2].from, 12.0), "{shots:?}");
        assert_eq!(shots.last().map(|x| x.to), Some(s(20.0)));
        assert!(shots.iter().all(|x| x.to - x.from >= s(SHORTEST_SHOT)));
    }

    #[test]
    fn the_wide_shot_shows_both_talking_at_once() {
        let s = |x: f64| (x * FPS) as usize;
        let a = talk(s(16.0), &[(0, s(10.0))]);
        let b = talk(s(16.0), &[(s(5.0), s(16.0))]);
        let wide = talk(s(16.0), &[(0, s(16.0))]);
        let shots = who_speaks(&[a, b, wide], Some(2), s(SHORTEST_SHOT));
        let cams: Vec<usize> = shots.iter().map(|x| x.camera).collect();
        assert_eq!(cams, vec![0, 2, 1], "{shots:?}");
    }

    #[test]
    fn a_camera_without_recording_is_not_shown() {
        let s = |x: f64| (x * FPS) as usize;
        let a = talk(s(10.0), &[(0, s(3.0))]);
        // B's recording starts at 5 s, though it is loud from 3 s on.
        let mut b = talk(s(10.0), &[(s(3.0), s(10.0))]);
        for v in b.iter_mut().take(s(5.0)) {
            *v = None;
        }
        let shots = who_speaks(&[a, b], None, s(1.0));
        assert_eq!(shots[0].camera, 0);
        assert!(shots.iter().all(|x| x.camera == 0 || x.from >= s(5.0)), "{shots:?}");
    }
}
