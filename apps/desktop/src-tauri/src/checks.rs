//! The clip check (after import, or asked for) and the ready-to-post check
//! (before export). Both copy what they need under the engine lock and do
//! the work after letting go of it, so editing never waits; progress comes
//! as "clip-check-progress" and "post-check-progress" events (0 to 1).

use crate::{snapshot, Shared, Snapshot};
use qassa_checks::post::{placement_for, post_check as run_post_check, safe_area as safe_frac, Frac, PostInput, PostReport};
use qassa_checks::{check_clip, measure_post, ClipReport};
use qassa_engine::Engine;
use qassa_engine::EngineError;
use qassa_timeline::{AssetKind, Command, Id};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::PoisonError;
use tauri::{AppHandle, Emitter};

/// Each new run of a check stops the one before it (a newer import, a newer
/// change to the video).
static CLIP_RUN: AtomicU64 = AtomicU64::new(0);
static POST_RUN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClipProgress {
    progress: f32,
    /// The file being looked at.
    name: String,
}

/// Looks at these files (all video files in the project when empty) and
/// says what is worth fixing in each. Files that can't be read are skipped.
#[tauri::command(async)]
pub fn clip_check(app: AppHandle, engine: Shared, assets: Vec<Id>) -> Result<Vec<ClipReport>, String> {
    let run = CLIP_RUN.fetch_add(1, Ordering::SeqCst) + 1;
    let (list, project) = {
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        let tl = engine.timeline();
        let list: Vec<_> = tl.assets.values().filter(|a| a.kind == AssetKind::Video && (assets.is_empty() || assets.contains(&a.id))).cloned().collect();
        (list, (tl.settings.width, tl.settings.height))
    };
    let mut out = Vec::new();
    let n = list.len().max(1) as f32;
    for (i, asset) in list.iter().enumerate() {
        let name = std::path::Path::new(&asset.path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let mut progress = |p: f32| {
            let _ = app.emit("clip-check-progress", ClipProgress { progress: (i as f32 + p) / n, name: name.clone() });
            CLIP_RUN.load(Ordering::SeqCst) == run
        };
        match check_clip(asset, project, &mut progress) {
            Ok(r) => out.push(r),
            Err(EngineError::Cancelled) => return Err("stopped".into()),
            Err(e) => eprintln!("clip check skipped {}: {e}", asset.path),
        }
    }
    Ok(out)
}

/// The checklist and the project's revision it was made from: its fixes
/// are worked out from that version, so the app offers them only while the
/// project is still at it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostReportAt {
    #[serde(flatten)]
    report: PostReport,
    revision: u64,
}

/// The checklist before export. `where_to` is the export's "Where is it
/// going?" choice (tiktok, reels, shorts, youtube or any).
#[tauri::command(async)]
pub fn post_check(app: AppHandle, engine: Shared, where_to: String) -> Result<PostReportAt, String> {
    let run = POST_RUN.fetch_add(1, Ordering::SeqCst) + 1;
    let (tl, revision) = {
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        (engine.timeline().clone(), engine.editor().revision())
    };
    let facts = measure_post(&tl, &mut |p| {
        let _ = app.emit("post-check-progress", p);
        POST_RUN.load(Ordering::SeqCst) == run
    })
    .map_err(|e| e.to_string())?;
    let input = PostInput { placement: placement_for(&where_to), wide_target: where_to == "youtube", loudness: facts.loudness, seen: facts.seen };
    // Files made with AI count as such even if the project lost their marks.
    let tl = crate::make::seen(&app, &tl);
    Ok(PostReportAt { report: run_post_check(&tl, &input), revision })
}

/// The part of the frame no app button covers, as shares of the frame
/// (None for wide and square videos), for the preview's overlay.
#[tauri::command]
pub fn safe_area(where_to: String, width: u32, height: u32) -> Option<Frac> {
    if where_to == "youtube" {
        return None;
    }
    safe_frac(placement_for(&where_to), width, height)
}

/// Runs several commands as one undo step named `label` (a check's fix).
/// With `revision` (the one the fix was worked out at), a project changed
/// since is left alone and "checks:stale" comes back: the fix would put
/// back older text or places over the newer edit.
#[tauri::command]
pub(crate) fn execute_all(engine: Shared, label: String, commands: Vec<Command>, revision: Option<u64>) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    run_fix(&mut engine, &label, &commands, revision)?;
    Ok(snapshot(&engine))
}

fn run_fix(engine: &mut Engine, label: &str, commands: &[Command], revision: Option<u64>) -> Result<(), String> {
    if revision.is_some_and(|r| r != engine.editor().revision()) {
        return Err("checks:stale".into());
    }
    engine.execute_all(label, commands).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::{Op, Time, Title, TitleLook, TitleMotion};

    fn titled(text: &str) -> Vec<Title> {
        vec![Title {
            id: Id::new("t1"),
            text: text.into(),
            start: Time::ZERO,
            duration: Time::from_seconds(2.0),
            look: TitleLook::Banner,
            motion: TitleMotion::Pop,
            pin: Default::default(),
        }]
    }

    #[test]
    fn a_fix_from_an_older_check_does_not_undo_a_newer_edit() {
        let mut engine = Engine::default();
        engine.apply_ops("Title", vec![Op::SetTitles { titles: titled("Hello ,world") }]).unwrap();
        let checked_at = engine.editor().revision();
        // The fix the check worked out: the whole title with the comma moved.
        let fix = vec![Command::EditTitle { title: titled("Hello, world").remove(0) }];
        // Meanwhile the person typed a new title.
        engine.apply_ops("Title", vec![Op::SetTitles { titles: titled("Brand new words") }]).unwrap();
        assert_eq!(run_fix(&mut engine, "Fix punctuation", &fix, Some(checked_at)).unwrap_err(), "checks:stale");
        assert_eq!(engine.timeline().titles[0].text, "Brand new words");
        // A fix from a check of the current version runs, as one step.
        let now = engine.editor().revision();
        run_fix(&mut engine, "Fix punctuation", &fix, Some(now)).unwrap();
        assert_eq!(engine.timeline().titles[0].text, "Hello, world");
        assert!(engine.undo());
        assert_eq!(engine.timeline().titles[0].text, "Brand new words");
    }
}
