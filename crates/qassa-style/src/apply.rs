//! Applying a style: the recipe becomes the timeline's own commands (the
//! same ones the buttons and the assistant use), at a strength, for the
//! parts of the style card left on. [`apply`] runs them, plus the music,
//! the cut on the beat and the whooshes, as one undo step.

use crate::describe::PARTS;
use crate::recipe::{Shape, StyleRecipe};
use crate::StyleError;
use qassa_engine::Engine;
use qassa_timeline::{
    AssetKind, CaptionLook, CaptionStyle, Command, CutReason, Editor, Id, Look, Settings, Time, Timeline, Title, TitleLook, TitleMotion, TrackKind, Transition,
    MAX_TRANSITION,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// How strongly a style is applied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Strength {
    /// A hint of it: gentler colour, fewer and smaller zooms, looser cuts.
    Light,
    /// As measured.
    #[default]
    Match,
    /// More of it.
    Strong,
}

impl Strength {
    /// How much of the colour and zoom amounts go in.
    fn amount(self) -> f32 {
        match self {
            Strength::Light => 0.5,
            Strength::Match => 1.0,
            Strength::Strong => 1.35,
        }
    }

    /// Longer waits (zooms, pauses kept) when light, shorter when strong.
    fn spacing(self) -> f32 {
        match self {
            Strength::Light => 1.4,
            Strength::Match => 1.0,
            Strength::Strong => 0.75,
        }
    }
}

/// The undo label of an applied style.
pub const APPLY_LABEL: &str = "Apply style";
/// How long the hook title stays.
const HOOK_SECONDS: f64 = 2.0;

fn on(parts: &[impl AsRef<str>], id: &str) -> bool {
    parts.iter().any(|p| p.as_ref() == id)
}

/// A fresh id with `prefix` that `taken` says nothing uses yet.
fn fresh(prefix: &str, taken: impl Fn(&Id) -> bool) -> Id {
    let first = Id(prefix.to_string());
    if !taken(&first) {
        return first;
    }
    (2..).map(|n| Id(format!("{prefix}-{n}"))).find(|id| !taken(id)).expect("some id is free")
}

/// The picture clips a style changes: on unlocked video tracks.
fn picture_clips(tl: &Timeline) -> Vec<Id> {
    tl.tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.locked)
        .flat_map(|t| t.clips.iter())
        .filter(|c| tl.assets.get(&c.asset).is_some_and(|a| a.kind != AssetKind::Audio))
        .map(|c| c.id.clone())
        .collect()
}

/// Clips that come straight after a clip of another recording on the same
/// track: the real cuts, not the jump cuts left by taking pauses out.
fn cut_ins(tl: &Timeline) -> Vec<(Id, Time)> {
    let mut out = Vec::new();
    for t in tl.tracks.iter().filter(|t| t.kind == TrackKind::Video && !t.locked) {
        let mut clips: Vec<_> = t.clips.iter().collect();
        clips.sort_by_key(|c| c.start);
        for w in clips.windows(2) {
            let touching = (w[1].start - w[0].end()).0.abs() <= Time::from_seconds(0.05).0;
            if touching && w[0].asset != w[1].asset {
                out.push((w[1].id.clone(), w[0].duration.min(w[1].duration)));
            }
        }
    }
    out
}

/// The look a style gives, at a strength.
pub fn look_at(recipe: &StyleRecipe, strength: Strength) -> Look {
    let k = strength.amount();
    let l = &recipe.look;
    let s = |v: f32| ((v * k).clamp(-1.0, 1.0) * 100.0).round() / 100.0;
    Look {
        preset: Some("style".into()),
        light: s(l.light),
        contrast: s(l.contrast),
        colour: s(l.colour),
        warmth: s(l.warmth),
        fade: s(l.fade).max(0.0),
        ..Default::default()
    }
}

/// The words of the hook: the video's first sentence (up to seven words),
/// or a line to change when there are no words yet.
fn hook_text(tl: &Timeline, recipe: &StyleRecipe) -> String {
    let words = tl.timed_words();
    if !words.is_empty() {
        let mut picked = Vec::new();
        for w in words.iter().take(7) {
            picked.push(w.text.trim());
            if w.text.trim_end().ends_with(['.', '!', '?', '؟']) {
                break;
            }
        }
        let text: String = picked.join(" ").chars().take(80).collect();
        if !text.trim().is_empty() {
            return text;
        }
    }
    let arabic = recipe.language.as_deref() == Some("ar") || (recipe.language.is_none() && tl.is_arabic());
    if arabic {
        "تابع للنهاية".into()
    } else {
        "Watch till the end".into()
    }
}

/// The commands that give `tl` the style, at `strength`, for the parts of
/// the style card that are on (ids from [`crate::describe`]). Each command
/// is planned on the timeline the ones before it leave, and a command that
/// would fail is left out, so running them in order always works. The
/// music, cutting on the beat and whooshes need files and the engine:
/// [`apply`] adds them.
pub fn plan_apply(tl: &Timeline, recipe: &StyleRecipe, strength: Strength, parts: &[impl AsRef<str>]) -> Vec<Command> {
    let mut scratch = Editor::new(tl.clone());
    let mut out = Vec::new();
    let mut push = |scratch: &mut Editor, c: Command| {
        if scratch.execute(&c).is_ok() {
            out.push(c);
        }
    };
    // Pauses first, so everything after sees the clips as they end up.
    if on(parts, "pace") {
        let gap = (recipe.pause_threshold * strength.spacing()).clamp(0.2, 5.0);
        let cuts = scratch.timeline().pause_cuts_over(Time::from_seconds(gap as f64));
        if scratch.timeline().cut_effect(&cuts).count > 0 {
            push(&mut scratch, Command::CutSource { cuts, reason: CutReason::Pauses });
        }
    }
    if on(parts, "look") && !recipe.look.is_plain() {
        let clips = picture_clips(scratch.timeline());
        if !clips.is_empty() {
            push(&mut scratch, Command::SetLook { clips, look: Some(look_at(recipe, strength)), each: vec![] });
        }
    }
    if let (true, Some(t)) = (on(parts, "transition"), &recipe.transition) {
        let k = match strength {
            Strength::Light => 0.8,
            Strength::Match => 1.0,
            Strength::Strong => 1.2,
        };
        let want = Time::from_seconds((t.seconds * k).clamp(0.1, 2.0) as f64);
        // Grouped by length, so a short clip gets a transition that fits it.
        let mut by_length: Vec<(Time, Vec<Id>)> = Vec::new();
        for (clip, shorter) in cut_ins(scratch.timeline()) {
            let d = want.min(Time(shorter.0 / 2)).min(MAX_TRANSITION);
            if d.0 <= 0 {
                continue;
            }
            match by_length.iter_mut().find(|(l, _)| *l == d) {
                Some((_, ids)) => ids.push(clip),
                None => by_length.push((d, vec![clip])),
            }
        }
        for (duration, clips) in by_length {
            push(&mut scratch, Command::SetTransition { clips, transition: Some(Transition { kind: t.kind, duration }) });
        }
    }
    if let (true, Some(c)) = (on(parts, "captions"), &recipe.captions) {
        let now = &scratch.timeline().captions;
        let size = match strength {
            Strength::Light => 1.0 + (c.size - 1.0) * 0.5,
            Strength::Match => c.size,
            Strength::Strong => 1.0 + (c.size - 1.0) * 1.25,
        };
        let style = CaptionStyle {
            enabled: true,
            look: if c.highlight.is_some() { CaptionLook::Pop } else { now.look },
            place: c.place,
            size: ((size * 100.0).round() / 100.0).clamp(0.4, 3.0),
            animation: c.animation,
            keywords: c.highlight.is_some() || now.keywords,
            font: c.font.clone().or_else(|| now.font.clone()),
            ..now.clone()
        };
        if &style != now {
            push(&mut scratch, Command::SetCaptionStyle { style });
        }
    }
    if on(parts, "hook") && recipe.hook_title {
        let tl = scratch.timeline();
        let length = tl.duration();
        let early = tl.titles.iter().any(|t| t.start < Time::from_seconds(3.0));
        if length > Time::ZERO && !early {
            let id = fresh("style-hook", |id| tl.titles.iter().any(|t| &t.id == id));
            let motion = if recipe.shot_seconds < 2.5 { TitleMotion::Pop } else { TitleMotion::Slide };
            let title = Title {
                id,
                text: hook_text(tl, recipe),
                start: Time::ZERO,
                duration: Time::from_seconds(HOOK_SECONDS).min(length),
                look: TitleLook::Hook,
                motion,
                pin: Default::default(),
            };
            push(&mut scratch, Command::AddTitle { title });
        }
    }
    if let (true, Some(item)) = (on(parts, "ending"), &recipe.ending) {
        let tl = scratch.timeline();
        let already = tl.overlays.iter().any(|o| crate::library::is_ending(&o.item) && o.end() >= tl.duration() - Time::from_seconds(0.5));
        let lang = if recipe.language.as_deref() == Some("ar") || tl.is_arabic() { "ar" } else { "en" };
        if !already && tl.duration() > Time::ZERO {
            let id = fresh("style-ending", |id| tl.overlays.iter().any(|o| &o.id == id));
            if let Some(overlay) = crate::library::ending_overlay(tl, item, id, lang) {
                push(&mut scratch, Command::AddOverlay { overlay });
            }
        }
    }
    if on(parts, "framing") {
        let s = &scratch.timeline().settings;
        let shape = recipe.framing.shape;
        if Shape::nearest(s.width, s.height) != shape {
            let (width, height) = shape.size();
            let settings = Settings { width, height, ..s.clone() };
            push(&mut scratch, Command::Reframe { settings, framing: vec![] });
        }
    }
    if let (true, Some(m)) = (on(parts, "music"), &recipe.music) {
        let tl = scratch.timeline();
        let music: Vec<Id> = tl
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Audio && !t.duck && !t.clips.is_empty())
            .filter(|t| t.clips.iter().all(|c| tl.assets.get(&c.asset).is_some_and(|a| a.kind == AssetKind::Audio)) && !t.name.starts_with("Sound effects"))
            .map(|t| t.id.clone())
            .collect();
        if m.duck && !music.is_empty() {
            push(&mut scratch, Command::DuckTracks { tracks: music, duck: true });
        }
    }
    if let (true, Some(z)) = (on(parts, "zoom"), &recipe.zoom) {
        let gap = (z.every_seconds * strength.spacing()) as f64;
        let scale = 1.0 + (z.scale - 1.0) * strength.amount();
        push(&mut scratch, Command::AutoZoomEvery { gap, scale });
    }
    out
}

/// Every part of the style card that is on.
pub fn parts_on(lines: &[crate::StyleLine]) -> Vec<String> {
    lines.iter().filter(|l| l.on).map(|l| l.id.clone()).collect()
}

/// Files the engine-side parts of a style need, made by the app beforehand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ApplyFiles {
    /// Music written for the style's mood (a `qassa-music-*` file).
    pub music: Option<PathBuf>,
    /// A whoosh, and how far into it its hit is (seconds).
    pub whoosh: Option<(PathBuf, f64)>,
    /// The beats to cut on, found beforehand without holding the engine:
    /// those of `music` when it is given (it starts at the timeline's
    /// start), otherwise those of the project's own music.
    pub beats: Option<qassa_engine::beats::MusicBeats>,
}

/// What [`apply`] did.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub commands: usize,
    pub music: bool,
    pub on_beat: bool,
    pub whooshes: usize,
}

/// Applies the style to the engine's project as ONE undo step labelled
/// "Apply style": the planned commands, then the music (when "music" is on
/// and a file is given), the cut on the beat (when "beat" is on and there
/// is music with a beat) and a whoosh on each cut (when "sfx" is on and a
/// file is given). Nothing changes when any of it fails.
pub fn apply(engine: &mut Engine, recipe: &StyleRecipe, strength: Strength, parts: &[impl AsRef<str>], files: &ApplyFiles) -> Result<Applied, StyleError> {
    let commands = plan_apply(engine.timeline(), recipe, strength, parts);
    let (mut ops, mut scratch) = engine.editor().ops_for_all(&commands).map_err(|e| StyleError::Edit(e.to_string()))?;
    let mut done = Applied { commands: commands.len(), ..Applied::default() };
    let add = |scratch: &mut Timeline, more: Vec<qassa_timeline::Op>, ops: &mut Vec<qassa_timeline::Op>| -> Result<(), StyleError> {
        for op in &more {
            op.clone().apply(scratch).map_err(|e| StyleError::Edit(e.to_string()))?;
        }
        ops.extend(more);
        Ok(())
    };
    let edit = |e: qassa_engine::EngineError| StyleError::Edit(e.to_string());
    let mut music_length = None;
    if let (true, Some(_), Some(path)) = (on(parts, "music"), &recipe.music, &files.music) {
        let (more, clip) = engine.music_ops(&scratch, path).map_err(edit)?;
        add(&mut scratch, more, &mut ops)?;
        music_length = scratch.find_clip(&clip).map(|(t, c)| scratch.tracks[t].clips[c].duration.as_seconds());
        done.music = true;
    }
    if let (true, true, Some(beats)) = (on(parts, "beat"), recipe.on_beat.on, &files.beats) {
        // New music is cut to the video's length: only its beats that play.
        let mut beats = beats.clone();
        if let Some(most) = music_length {
            beats.on_timeline.retain(|&t| t <= most);
        }
        // No clear beat or a single clip: nothing to line up.
        if let Ok((more, _)) = qassa_engine::beats::beat_cut_ops(&scratch, &beats) {
            add(&mut scratch, more, &mut ops)?;
            done.on_beat = true;
        }
    }
    if let (true, true, Some((path, hit))) = (on(parts, "sfx"), recipe.sfx_on_cuts, &files.whoosh) {
        let placed: Vec<(PathBuf, Time)> = scratch
            .sound_effect_spots()
            .into_iter()
            .filter(|(name, _)| *name == "whoosh")
            .map(|(_, t)| (path.clone(), Time((t - Time::from_seconds(*hit)).0.max(0))))
            .collect();
        if !placed.is_empty() {
            let (more, n) = engine.sound_effect_ops(&scratch, &placed).map_err(edit)?;
            add(&mut scratch, more, &mut ops)?;
            done.whooshes = n;
        }
    }
    if !ops.is_empty() {
        engine.apply_ops(APPLY_LABEL, ops).map_err(edit)?;
    }
    Ok(done)
}

/// All parts, for applying a whole style.
pub fn all_parts() -> Vec<&'static str> {
    PARTS.to_vec()
}
