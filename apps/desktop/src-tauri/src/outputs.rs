//! Export choices: one click makes the video at the size asked for, in more
//! shapes if wanted (each following the speaker's face), plus the sound
//! alone, a short GIF, a cover picture and a captions file.

use crate::{Exporting, Shared};
use qassa_engine::{export, export_audio, export_gif, export_still, export_to_size, ExportError, ExportOptions};
use qassa_timeline::{SubtitleFormat, Time, Timeline};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::PoisonError;
use tauri::{AppHandle, Emitter, State};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPlan {
    /// The video in the project's own shape.
    #[serde(default = "yes")]
    pub video: bool,
    /// Pixels on the short side: 720, 1080 or 2160. None keeps the project's size.
    pub size: Option<u32>,
    /// More shapes to make as well: "9:16", "1:1", "16:9".
    #[serde(default)]
    pub shapes: Vec<String>,
    #[serde(default)]
    pub audio: bool,
    #[serde(default)]
    pub gif: bool,
    #[serde(default)]
    pub cover: bool,
    #[serde(default)]
    pub captions: bool,
    /// Each video at most this many megabytes (for email, Discord, …).
    #[serde(default)]
    pub target_mb: Option<f32>,
    /// The playhead: where the GIF starts and which frame is the cover.
    #[serde(default)]
    pub at: Time,
    /// Try two hooks: with two or more, the video is made once per hook,
    /// "name (Hook A).mp4", "name (Hook B).mp4"…, the same after the opening.
    #[serde(default)]
    pub hooks: Vec<HookPlan>,
}

/// One hook to try: its words (empty keeps the video's own) and an opening clip.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookPlan {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub opening: Option<String>,
    /// The letter the app showed for this try ("C"): the file is named
    /// with it, so an empty try left out in between shifts nothing.
    #[serde(default)]
    pub letter: Option<String>,
}

/// "Hook C" from the letter the app sent, or from the try's place.
fn tag_for(h: &HookPlan, i: usize) -> String {
    match h.letter.as_deref().map(str::trim) {
        Some(l) if l.len() == 1 && l.chars().all(|c| c.is_ascii_uppercase()) => format!("Hook {l}"),
        _ => qassa_timeline::hooks::hook_tag(i),
    }
}

/// The versions to make, each with its file mark ("Hook A"), or just the
/// video itself when fewer than two hooks are tried.
pub fn hook_versions(timeline: &Timeline, hooks: &[HookPlan]) -> Result<Vec<(String, Timeline)>, String> {
    if hooks.len() < 2 {
        return Ok(vec![(String::new(), timeline.clone())]);
    }
    hooks
        .iter()
        .take(qassa_timeline::hooks::MAX_TRIES)
        .enumerate()
        .map(|(i, h)| {
            let opening = match h.opening.as_deref().filter(|p| !p.trim().is_empty()) {
                Some(p) => Some(qassa_media::asset_from_file("opening", p).map_err(|e| format!("hook-opening:{p}|{e}"))?),
                None => None,
            };
            Ok((tag_for(h, i), qassa_timeline::hooks::with_hook(timeline, &h.text, opening.as_ref())))
        })
        .collect()
}

fn yes() -> bool {
    true
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    /// The main file (the video when there is one), for "Show in folder".
    path: String,
    files: Vec<String>,
    error: Option<String>,
    cancelled: bool,
    /// Where the phone's gallery shows the video ("Movies/Qassa/Trip.mp4" on Android).
    place: Option<String>,
}

/// Width and height for a shape ("9:16") with `short` pixels on its short side.
pub fn shape_size(shape: &str, short: u32) -> Option<(u32, u32)> {
    let long = (short as u64 * 16 / 9) as u32 / 2 * 2;
    match shape {
        "9:16" => Some((short, long)),
        "1:1" => Some((short, short)),
        "16:9" => Some((long, short)),
        "4:5" => Some((short, (short as u64 * 5 / 4) as u32 / 2 * 2)),
        _ => None,
    }
}

/// The project's own size scaled so its short side is `short`.
pub fn scaled(w: u32, h: u32, short: u32) -> (u32, u32) {
    let k = short as f64 / w.min(h).max(1) as f64;
    let even = |v: f64| ((v.round() as u32) / 2 * 2).max(2);
    (even(w as f64 * k), even(h as f64 * k))
}

fn shape_of(w: u32, h: u32) -> &'static str {
    let r = w as f64 / h.max(1) as f64;
    if (r - 1.0).abs() < 0.05 {
        "1:1"
    } else if r < 1.0 {
        "9:16"
    } else {
        "16:9"
    }
}

/// "name (1x1).mp4" next to "name.mp4".
fn beside(main: &Path, tag: &str, ext: &str) -> PathBuf {
    let stem = main.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "video".into());
    let name = if tag.is_empty() { format!("{stem}.{ext}") } else { format!("{stem} ({tag}).{ext}") };
    main.with_file_name(name)
}

/// The shapes made besides the video's own, in order.
fn extra_shapes<'a>(timeline: &Timeline, plan: &'a ExportPlan) -> Vec<&'a str> {
    let s = &timeline.settings;
    let own = shape_of(s.width, s.height);
    let short = plan.size.unwrap_or(s.width.min(s.height)).clamp(240, 4320);
    plan.shapes.iter().map(String::as_str).filter(|x| *x != own && shape_size(x, short).is_some()).collect()
}

/// Every file [`make_all`] may write for `main`.
pub fn planned_files(timeline: &Timeline, main: &Path, plan: &ExportPlan) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if plan.video {
        if plan.hooks.len() < 2 {
            out.push(main.to_path_buf());
        } else {
            out.extend(plan.hooks.iter().take(qassa_timeline::hooks::MAX_TRIES).enumerate().map(|(i, h)| beside(main, &tag_for(h, i), "mp4")));
        }
    }
    out.extend(extra_shapes(timeline, plan).into_iter().map(|shape| beside(main, &shape.replace(':', "x"), "mp4")));
    for (on, tag, ext) in [(plan.audio, "", "mp3"), (plan.gif, "", "gif"), (plan.cover, "cover", "png"), (plan.captions, "", "srt")] {
        if on {
            out.push(beside(main, tag, ext));
        }
    }
    out
}

/// `main`, or "name 2.mp4", "name 3.mp4"… when any file the export would
/// write is already there: with hooks on, "name.mp4" itself is never made,
/// so checking it alone would let "name (Hook A).mp4" be written over.
pub fn free_main(timeline: &Timeline, main: &Path, plan: &ExportPlan) -> PathBuf {
    let stem = main.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "My video".into());
    let ext = main.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "mp4".into());
    std::iter::once(main.to_path_buf())
        .chain((2..).map(|n| main.with_file_name(format!("{stem} {n}.{ext}"))))
        .find(|m| !planned_files(timeline, m, plan).iter().any(|p| p.exists()))
        .expect("some name is free")
}

#[tauri::command]
pub fn export_many(app: AppHandle, engine: Shared, exporting: State<Exporting>, path: String, plan: ExportPlan) -> Result<(), String> {
    if let Some(why) = crate::still_working(&app, &engine.lock().unwrap_or_else(PoisonError::into_inner)) {
        return Err(why.into());
    }
    if !(plan.video || plan.audio || plan.gif || plan.cover || plan.captions || !plan.shapes.is_empty()) {
        return Err("Pick at least one thing to export.".into());
    }
    if exporting.0.swap(true, Ordering::SeqCst) {
        return Err("An export is already running.".into());
    }
    let timeline = engine.lock().unwrap_or_else(PoisonError::into_inner).timeline().clone();
    let running = exporting.0.clone();
    std::thread::spawn(move || {
        let path = free_main(&timeline, Path::new(&path), &plan).display().to_string();
        let mut files = Vec::new();
        let result = crate::crash::guard(|| {
            make_all(&timeline, Path::new(&path), &plan, &mut files, &mut |p| {
                let _ = app.emit("export-progress", p);
                running.load(Ordering::SeqCst)
            })
        });
        running.store(false, Ordering::SeqCst);
        let main = files.first().cloned().unwrap_or(path);
        let done = match result {
            Ok(()) => {
                // Each file that holds AI-made things gets its note.
                crate::make::notes_for(&app, &timeline, &files);
                let place = crate::phone::keep_export(&app, &files).place;
                Done { path: main, files, error: None, cancelled: false, place }
            }
            Err(e) if e == "cancelled" => Done { path: main, files, error: None, cancelled: true, place: None },
            Err(e) => Done { path: main, files, error: Some(e), cancelled: false, place: None },
        };
        let _ = app.emit("export-done", done);
    });
    Ok(())
}

/// Makes every output in turn. Progress is shared out by how long each takes.
pub fn make_all(timeline: &Timeline, main: &Path, plan: &ExportPlan, files: &mut Vec<String>, progress: &mut dyn FnMut(f32) -> bool) -> Result<(), String> {
    let s = &timeline.settings;
    let short = plan.size.unwrap_or(s.width.min(s.height)).clamp(240, 4320);
    let shapes = extra_shapes(timeline, plan);
    let versions = if plan.video { hook_versions(timeline, &plan.hooks)? } else { Vec::new() };
    // Work, in rough units of one video render.
    let mut jobs: Vec<(&str, f32)> = Vec::new();
    for _ in &versions {
        jobs.push(("video", 1.0));
    }
    if !shapes.is_empty() {
        jobs.push(("faces", 0.6));
    }
    for _ in &shapes {
        jobs.push(("shape", 1.0));
    }
    for (on, name, w) in [(plan.audio, "audio", 0.1), (plan.gif, "gif", 0.3), (plan.cover, "cover", 0.02), (plan.captions, "captions", 0.01)] {
        if on {
            jobs.push((name, w));
        }
    }
    let total: f32 = jobs.iter().map(|j| j.1).sum::<f32>().max(0.01);
    let mut before = 0.0f32;
    let mut stopped = false;
    let mut step = |weight: f32, before: f32, p: f32| -> bool {
        if !progress(((before + weight * p) / total).min(1.0)) {
            stopped = true;
        }
        !stopped
    };
    let cancelled = |e: ExportError| match e {
        ExportError::Cancelled => "cancelled".to_owned(),
        // The smallest of the offered sizes that fits; the app words it.
        ExportError::TooSmall(mb) => format!("too-small:{}", [10, 25, 50, 100].into_iter().find(|c| *c >= mb).unwrap_or(mb)),
        e => e.to_string(),
    };
    let size = plan.size.map(|short| scaled(s.width, s.height, short));
    let options = |size| ExportOptions { size, ..Default::default() };
    // Room for the subtitles added inside the main video afterwards.
    let subtitle_bytes: u64 = if plan.captions { 4096 + timeline.subtitle_cues().iter().map(|c| c.text.len() as u64 + 32).sum::<u64>() } else { 0 };
    let target = plan.target_mb.filter(|mb| *mb > 0.0).map(|mb| ((mb as f64 * 1_000_000.0) as u64).saturating_sub(subtitle_bytes));
    let video = |tl: &Timeline, path: &Path, size: Option<(u32, u32)>, progress: &mut dyn FnMut(f32) -> bool| -> Result<(), String> {
        match target {
            Some(bytes) => export_to_size(tl, path, options(size), bytes, progress).map(|_| ()),
            None => export(tl, path, options(size), progress),
        }
        .map_err(cancelled)
    };

    let mut videos: Vec<PathBuf> = Vec::new();
    for (tag, tl) in &versions {
        let path = if tag.is_empty() { main.to_path_buf() } else { beside(main, tag, "mp4") };
        video(tl, &path, size, &mut |p| step(1.0, before, p))?;
        files.push(path.display().to_string());
        videos.push(path);
        before += 1.0;
    }
    if !shapes.is_empty() {
        let framing = crate::reframe::face_framings(timeline, &mut |p| step(0.6, before, p))?;
        before += 0.6;
        for shape in shapes {
            let (w, h) = shape_size(shape, short).unwrap();
            let mut tl = timeline.clone();
            tl.reshape(w, h);
            for (clip, f) in &framing {
                if let Some(c) = tl.tracks.iter_mut().flat_map(|t| t.clips.iter_mut()).find(|c| &c.id == clip) {
                    c.framing = f.clone();
                }
            }
            let path = beside(main, &shape.replace(':', "x"), "mp4");
            video(&tl, &path, None, &mut |p| step(1.0, before, p))?;
            files.push(path.display().to_string());
            before += 1.0;
        }
    }
    if plan.audio {
        let path = export_audio(timeline, beside(main, "", "mp3"), |p| step(0.1, before, p)).map_err(cancelled)?;
        files.push(path.display().to_string());
        before += 0.1;
    }
    if plan.gif {
        let path = beside(main, "", "gif");
        export_gif(timeline, &path, plan.at, 5.0, 480, 12, |p| step(0.3, before, p)).map_err(cancelled)?;
        files.push(path.display().to_string());
        before += 0.3;
    }
    if plan.cover {
        let path = beside(main, "cover", "png");
        let tl = qassa_engine::resized(timeline, size);
        export_still(&tl, &path, plan.at).map_err(cancelled)?;
        files.push(path.display().to_string());
        before += 0.02;
    }
    if plan.captions {
        let text = timeline.subtitles(SubtitleFormat::Srt);
        if !text.trim().is_empty() {
            let path = beside(main, "", "srt");
            std::fs::write(&path, text).map_err(|e| e.to_string())?;
            files.push(path.display().to_string());
            // Also inside the video, as subtitles viewers can turn on.
            let cues: Vec<_> = timeline.subtitle_cues().into_iter().map(|c| (c.start, c.end, c.text)).collect();
            for v in &videos {
                qassa_media::add_soft_subtitles(v, &cues, timeline.shown_language().unwrap_or("und")).map_err(|e| e.to_string())?;
            }
        }
    }
    let _ = before;
    progress(1.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_for_each_shape() {
        assert_eq!(shape_size("9:16", 1080), Some((1080, 1920)));
        assert_eq!(shape_size("16:9", 2160), Some((3840, 2160)));
        assert_eq!(shape_size("1:1", 720), Some((720, 720)));
        assert_eq!(scaled(1080, 1920, 720), (720, 1280));
        assert_eq!(scaled(1920, 1080, 2160), (3840, 2160));
        assert_eq!(beside(Path::new("/x/My video.mp4"), "1x1", "mp4"), PathBuf::from("/x/My video (1x1).mp4"));
        assert_eq!(shape_of(1080, 1920), "9:16");
    }

    fn plan(hooks: usize) -> ExportPlan {
        ExportPlan {
            video: true,
            size: None,
            shapes: vec!["1:1".into()],
            audio: false,
            gif: false,
            cover: true,
            captions: false,
            target_mb: None,
            at: Time::ZERO,
            hooks: (0..hooks).map(|i| HookPlan { text: format!("hook {i}"), ..Default::default() }).collect(),
        }
    }

    #[test]
    fn a_new_export_never_writes_over_files_an_earlier_one_made() {
        let dir = std::env::temp_dir().join(format!("qassa-free-main-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tl = Timeline::default();
        let main = dir.join("Talk.mp4");
        let names =
            |p: &ExportPlan, m: &Path| planned_files(&tl, m, p).iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(names(&plan(2), &main), ["Talk (Hook A).mp4", "Talk (Hook B).mp4", "Talk (1x1).mp4", "Talk (cover).png"]);
        assert_eq!(names(&plan(0), &main), ["Talk.mp4", "Talk (1x1).mp4", "Talk (cover).png"]);
        // Nothing there yet: the name asked for.
        assert_eq!(free_main(&tl, &main, &plan(2)), main);
        // An earlier "Try 2 hooks" export made only the lettered files, never "Talk.mp4".
        std::fs::write(dir.join("Talk (Hook A).mp4"), "earlier").unwrap();
        assert!(!main.exists());
        assert_eq!(free_main(&tl, &main, &plan(2)), dir.join("Talk 2.mp4"));
        // Any of the extra files counts too.
        std::fs::remove_file(dir.join("Talk (Hook A).mp4")).unwrap();
        std::fs::write(dir.join("Talk (cover).png"), "earlier").unwrap();
        assert_eq!(free_main(&tl, &main, &plan(0)), dir.join("Talk 2.mp4"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_hooks_make_two_lettered_versions_and_one_makes_the_video_alone() {
        let tl = Timeline::default();
        let one = hook_versions(&tl, &[HookPlan { text: "Only one".into(), ..Default::default() }]).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].0, "");
        assert_eq!(one[0].1, tl);
        let two = hook_versions(&tl, &[HookPlan::default(), HookPlan { text: "Wait for it".into(), ..Default::default() }]).unwrap();
        let tags: Vec<&str> = two.iter().map(|v| v.0.as_str()).collect();
        assert_eq!(tags, vec!["Hook A", "Hook B"]);
        assert!(two[0].1.titles.is_empty());
        assert_eq!(two[1].1.titles[0].text, "Wait for it");
        assert_eq!(beside(Path::new("/x/Talk.mp4"), &two[1].0, "mp4"), PathBuf::from("/x/Talk (Hook B).mp4"));
        // The app's letters name the files: an empty try B left out leaves C as C.
        let sent =
            [HookPlan { letter: Some("A".into()), ..Default::default() }, HookPlan { text: "Third".into(), letter: Some("C".into()), ..Default::default() }];
        let tags: Vec<String> = hook_versions(&tl, &sent).unwrap().into_iter().map(|v| v.0).collect();
        assert_eq!(tags, vec!["Hook A", "Hook C"]);
        // Anything but one capital letter falls back to the place.
        let odd = [HookPlan { letter: Some("../x".into()), ..Default::default() }, HookPlan { text: "B".into(), ..Default::default() }];
        assert_eq!(hook_versions(&tl, &odd).unwrap()[0].0, "Hook A");
        let missing = hook_versions(&tl, &[HookPlan::default(), HookPlan { text: String::new(), opening: Some("/nowhere/x.mp4".into()), letter: None }]);
        assert!(missing.unwrap_err().starts_with("hook-opening:/nowhere/x.mp4"));
    }
}
