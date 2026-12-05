//! Studying a reference video: one pass over small frames (about 160
//! pixels wide) for shots, zooms, colour and words on screen, a short
//! pass back over each cut to place it on the exact frame, a few bigger
//! frames for faces, then the sound. Frames live in memory only while they
//! are measured; nothing is written to disk and only numbers come out.

use crate::colour::{look_of, measure, FrameColour};
use crate::motion::{push_ins, scale_between, zoom_rhythm};
use crate::recipe::{OnBeat, Shape, StyleCaptions, StyleFraming, StyleMusic, StyleRecipe, StyleTransition};
use crate::shots::{classify, find_cuts, find_gradual, hist_distance, histogram, pace, score, Luma, Sample};
use crate::sound::{hear, share_on_beat, share_with_hits, Hearing, RATE};
use crate::text::{find_text, summarise, FrameText};
use crate::{Signals, StyleError};
use qassa_media::{AudioDecoder, MediaError, VideoDecoder};
use qassa_music::Mood;
use qassa_timeline::{AssetKind, CaptionAnimation, CaptionPlace, Time, TransitionKind};
use std::collections::BTreeMap;
use std::path::Path;

/// Width of the frames looked at.
const WIDTH: u32 = 160;
/// Small frames looked at each second, at most.
const LOOKS_PER_SECOND: f64 = 12.0;
/// Only this much of a long reference is studied: a style shows well before.
const MOST_SECONDS: f64 = 600.0;
/// Colour and words on screen are looked at every this many small frames.
const EVERY: usize = 6;
/// Cuts placed on their exact frame, at most.
const MOST_REFINED: usize = 300;

/// What studying a video found: its recipe, and what kind of video it is
/// (for suggesting presets).
#[derive(Clone, Debug, PartialEq)]
pub struct Study {
    pub recipe: StyleRecipe,
    pub signals: Signals,
}

fn unreadable(e: MediaError) -> StyleError {
    match e {
        MediaError::NoVideo(_) => StyleError::NoVideo,
        e => StyleError::Unreadable(e.to_string()),
    }
}

/// Learns the editing style of the video at `path`. `progress` gets 0..1
/// and returns false to stop.
pub fn analyse(path: impl AsRef<Path>, progress: impl FnMut(f32) -> bool) -> Result<StyleRecipe, StyleError> {
    Ok(study(path, progress)?.recipe)
}

/// [`analyse`], also saying what kind of video it is.
pub fn study(path: impl AsRef<Path>, mut progress: impl FnMut(f32) -> bool) -> Result<Study, StyleError> {
    let path = path.as_ref();
    let info = qassa_media::probe(path).map_err(|e| match e {
        MediaError::NoStreams(_) => StyleError::NoVideo,
        e => unreadable(e),
    })?;
    if info.kind != AssetKind::Video || info.width == 0 || info.height == 0 {
        return Err(StyleError::NoVideo);
    }
    let duration = info.duration.as_seconds();
    if duration < 1.0 {
        return Err(StyleError::TooShort);
    }
    let seconds = duration.min(MOST_SECONDS);
    let fps = info.fps.map(|r| r.num as f64 / r.den.max(1) as f64).filter(|f| f.is_finite() && *f > 1.0 && *f < 241.0);
    let dt = 1.0 / LOOKS_PER_SECOND.min(fps.unwrap_or(LOOKS_PER_SECOND));
    let small = |w: u32, h: u32| {
        let h = ((WIDTH as f64 * h as f64 / w.max(1) as f64 / 2.0).round() as u32 * 2).clamp(16, 400);
        (WIDTH, h)
    };

    // One pass over small frames.
    let mut decoder = VideoDecoder::open(path).map_err(unreadable)?;
    let mut samples: Vec<Sample> = Vec::new();
    let mut lumas: Vec<Luma> = Vec::new();
    let mut moves: Vec<(usize, f32)> = Vec::new();
    let mut colours: Vec<FrameColour> = Vec::new();
    let mut texts: Vec<(f64, FrameText)> = Vec::new();
    let mut i = 0usize;
    loop {
        let t = i as f64 * dt;
        if t >= seconds {
            break;
        }
        let frame = decoder.frame_sized(Time::from_seconds(t), small).map_err(unreadable)?;
        let luma = Luma::from_rgba(frame.width, frame.height, &frame.data);
        let hist = histogram(&frame.data);
        let step = match (samples.last(), lumas.last()) {
            (Some(prev), Some(pl)) => score(luma.difference(pl), hist_distance(&prev.hist, &hist)),
            _ => 0.0,
        };
        if i >= 2 && i.is_multiple_of(2) {
            moves.push((i, scale_between(&lumas[0], &luma)));
        }
        if i.is_multiple_of(EVERY) {
            colours.push(measure(&frame.data));
            texts.push((t, find_text(frame.width, frame.height, &frame.data)));
        }
        samples.push(Sample { t, score: step, far: 0.0, luma: luma.mean(), smear: luma.smear(), hist });
        // Only the last two small pictures are kept, for zooms.
        lumas.push(luma);
        if lumas.len() > 2 {
            lumas.remove(0);
        }
        i += 1;
        if !progress((0.7 * t / seconds) as f32) {
            return Err(StyleError::Cancelled);
        }
    }
    drop(lumas);
    for j in 3..samples.len().saturating_sub(3) {
        samples[j].far = hist_distance(&samples[j - 3].hist, &samples[j + 3].hist);
    }
    let cuts = find_cuts(&samples, dt);
    let gradual = find_gradual(&samples, &cuts);

    // Each cut on its exact frame: the biggest change between frames
    // between the two small frames it fell between.
    let mut boundaries: Vec<f64> = Vec::new();
    let frame_step = fps.map(|f| 1.0 / f).filter(|s| *s * 1.5 < dt);
    let mut exact = VideoDecoder::open(path).map_err(unreadable)?;
    for (n, &c) in cuts.iter().enumerate() {
        let (from, to) = (samples[c - 1].t, samples[c].t);
        let mut at = to - dt / 2.0;
        if let (Some(step), true) = (frame_step, n < MOST_REFINED) {
            let mut prev: Option<Luma> = None;
            let mut best = 0f32;
            let mut t = from;
            while t <= to + step * 0.5 {
                let f = exact.frame_sized(Time::from_seconds(t), small).map_err(unreadable)?;
                let l = Luma::from_rgba(f.width, f.height, &f.data);
                if let Some(p) = &prev {
                    let d = l.difference(p);
                    if d > best {
                        best = d;
                        at = f.time.as_seconds();
                    }
                }
                prev = Some(l);
                t += step;
            }
        }
        boundaries.push(at);
        if !progress(0.7 + 0.1 * n as f32 / cuts.len() as f32) {
            return Err(StyleError::Cancelled);
        }
    }
    boundaries.extend(gradual.iter().map(|&(g, _)| samples[g].t));
    boundaries.sort_by(|a, b| a.total_cmp(b));
    let (shot, per_minute) = pace(&boundaries, seconds);

    // How the cuts look.
    let mut kinds: BTreeMap<&'static str, (TransitionKind, Vec<f32>)> = BTreeMap::new();
    let marks = cuts.iter().map(|&c| (c, None)).chain(gradual.iter().map(|&(g, span)| (g, Some(span))));
    for (c, span) in marks {
        if let Some((kind, secs)) = classify(&samples, c, span, dt) {
            kinds.entry(kind_key(kind)).or_insert((kind, Vec::new())).1.push(secs);
        }
    }
    let total = boundaries.len();
    let transition = kinds
        .values()
        .max_by_key(|(_, v)| v.len())
        .filter(|(_, v)| v.len() >= 2 && v.len() * 100 >= total * 35)
        .map(|(kind, v)| StyleTransition { kind: *kind, seconds: round(crate::shots::median(&mut v.clone()), 20.0) });

    // Zooms, never across a shot change.
    let changes: Vec<usize> = cuts.iter().copied().chain(gradual.iter().flat_map(|&(g, span)| g.saturating_sub(span)..=g + span)).collect();
    let steps: Vec<(f64, Option<f32>)> = moves.iter().map(|&(j, s)| (samples[j - 2].t, (!changes.iter().any(|&c| c > j - 2 && c <= j)).then_some(s))).collect();
    let zoom = zoom_rhythm(&push_ins(&steps), seconds);

    let words = summarise(&texts);
    let ending = ending_of(&texts, &boundaries, seconds, words.captions);

    // Faces, on a few bigger frames.
    let mut faces = qassa_engine::faces::FaceFinder::new();
    let looks = 8usize;
    let mut heights = Vec::new();
    let mut with_face = 0;
    for k in 0..looks {
        let t = seconds * (k as f64 + 0.5) / looks as f64;
        let frame = exact.frame_at(Time::from_seconds(t), 480, 480).map_err(unreadable)?;
        if let Some(h) = faces.biggest_face_height(&frame) {
            heights.push(h);
            with_face += 1;
        }
        if !progress(0.8 + 0.05 * k as f32 / looks as f32) {
            return Err(StyleError::Cancelled);
        }
    }
    drop(exact);
    drop(decoder);
    let tight = crate::shots::median(&mut heights) >= 0.3;

    let hearing = if info.has_audio { listen(path, seconds, &mut progress)? } else { Hearing::default() };

    let share = share_on_beat(&boundaries, &hearing.beats, 0.07);
    let on_beat = OnBeat { on: hearing.music && boundaries.len() >= 4 && share >= 0.6, share: round(share, 100.0) };
    let music = hearing.music.then(|| {
        let mood = match hearing.bpm {
            Some(b) if b >= 110.0 => Mood::Upbeat,
            Some(b) if b >= 85.0 => Mood::Inspiring,
            Some(_) if !hearing.speech => Mood::Chill,
            _ => Mood::Calm,
        };
        StyleMusic { mood, bpm: round(hearing.bpm.unwrap_or(mood_tempo(mood)).clamp(30.0, 240.0), 1.0), duck: hearing.speech }
    });
    let sfx_on_cuts = !on_beat.on && boundaries.len() >= 3 && share_with_hits(&boundaries, &hearing.onsets) >= 0.5;
    let pause_threshold = match hearing.pause {
        Some(p) => round((p + 0.1).clamp(0.3, 1.5), 20.0),
        None => round((shot * 0.25).clamp(0.35, 1.0), 20.0),
    };
    let captions = words.captions.map(|band| StyleCaptions {
        place: [CaptionPlace::Top, CaptionPlace::Middle, CaptionPlace::Bottom][band],
        size: round((words.height / 0.06).clamp(0.6, 2.0), 10.0),
        highlight: words.yellow.then(|| "#ffd60a".to_string()),
        animation: if words.lively { CaptionAnimation::Pop } else { CaptionAnimation::None },
        font: None,
    });
    let recipe = StyleRecipe {
        shot_seconds: round(shot.clamp(0.1, 120.0), 10.0),
        cuts_per_minute: round(per_minute.clamp(0.0, 600.0), 10.0),
        on_beat,
        zoom,
        transition,
        captions,
        hook_title: words.hook,
        look: look_of(&colours),
        framing: StyleFraming { shape: Shape::nearest(info.width, info.height), tight },
        music,
        sfx_on_cuts,
        pause_threshold,
        ending,
        ..StyleRecipe::default()
    };
    recipe.validate().map_err(StyleError::Unreadable)?;
    let signals = Signals { speech: hearing.speech, face: with_face * 2 >= looks, product: false };
    progress(1.0);
    Ok(Study { recipe, signals })
}

fn round(v: f32, k: f32) -> f32 {
    (v * k).round() / k
}

fn kind_key(k: TransitionKind) -> &'static str {
    match k {
        TransitionKind::Fade => "fade",
        TransitionKind::Dip => "dip",
        TransitionKind::Flash => "flash",
        TransitionKind::ZoomPunch => "zoomPunch",
        TransitionKind::Shake => "shake",
        TransitionKind::Spin => "spin",
        TransitionKind::WhipPan => "whipPan",
        TransitionKind::Glitch => "glitch",
    }
}

/// The tempo Qassa's music plays a mood at.
fn mood_tempo(m: Mood) -> f32 {
    match m {
        Mood::Chill => 80.0,
        Mood::Upbeat => 116.0,
        Mood::Inspiring => 86.0,
        Mood::Arabic => 96.0,
        Mood::Calm => 68.0,
        Mood::Drums => 100.0,
    }
}

/// An end card: the last shot starts near the end and carries words; or
/// words show up in the last seconds where captions never sit (a button).
fn ending_of(texts: &[(f64, FrameText)], boundaries: &[f64], seconds: f64, captions: Option<usize>) -> Option<String> {
    if seconds < 8.0 {
        return None;
    }
    let last: Vec<&FrameText> = texts.iter().filter(|(t, _)| *t >= seconds - 3.0).map(|(_, f)| f).collect();
    if last.is_empty() {
        return None;
    }
    let shows = |b: usize| last.iter().filter(|f| f.bands[b] > 0.025).count() * 2 >= last.len();
    let new_shot = boundaries.last().is_some_and(|&b| b >= seconds - 5.0);
    if new_shot && shows(1) && captions != Some(1) {
        return Some("outro-follow-card".into());
    }
    let button = (0..3).find(|&b| shows(b) && captions != Some(b));
    button.map(|_| "cta-follow".into())
}

/// Reads the sound and listens to it.
fn listen(path: &Path, seconds: f64, progress: &mut impl FnMut(f32) -> bool) -> Result<Hearing, StyleError> {
    let mut decoder = match AudioDecoder::open(path, RATE) {
        Ok(d) => d,
        Err(MediaError::NoAudio(_)) => return Ok(Hearing::default()),
        Err(e) => return Err(unreadable(e)),
    };
    let total = (seconds * RATE as f64) as usize;
    let mut stereo = Vec::with_capacity(total * 2);
    let mut chunk = vec![0.0f32; RATE as usize * 2];
    while stereo.len() / 2 < total {
        let frames = (total - stereo.len() / 2).min(RATE as usize);
        let buf = &mut chunk[..frames * 2];
        decoder.read((stereo.len() / 2) as i64, buf).map_err(unreadable)?;
        stereo.extend_from_slice(buf);
        if !progress(0.85 + 0.1 * (stereo.len() / 2) as f32 / total as f32) {
            return Err(StyleError::Cancelled);
        }
        if decoder.at_end() {
            break;
        }
    }
    let mono: Vec<f32> = stereo.as_chunks::<2>().0.iter().map(|s| (s[0] + s[1]) * 0.5).collect();
    Ok(hear(&mono, &stereo))
}
