//! Editing by text: the words on the timeline as a document, cutting the words
//! someone deletes, and one-click clean-up of pauses and filler words.

use std::sync::PoisonError;
use crate::{snapshot, Shared, Snapshot};
use qassa_timeline::{is_filler, AssetCuts, Command, CutEffect, CutReason, Id};
use serde::Serialize;

/// One word as the text panel shows it, in timeline order.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextWord {
    asset: Id,
    /// Index in the asset's transcript.
    index: usize,
    text: String,
    start: i64,
    end: i64,
    filler: bool,
}

#[tauri::command]
pub fn transcript_words(engine: Shared) -> Vec<TextWord> {
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    engine
        .timeline()
        .timed_words()
        .into_iter()
        .map(|w| TextWord {
            filler: is_filler(&w.text),
            asset: w.asset,
            index: w.index,
            text: w.text,
            start: w.start.0,
            end: w.end.0,
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cleanup {
    pauses: CutEffect,
    fillers: CutEffect,
    takes: CutEffect,
    /// Where each clean-up would cut, in timeline time, to show before clicking.
    pauses_at: Vec<(i64, i64)>,
    fillers_at: Vec<(i64, i64)>,
    takes_at: Vec<(i64, i64)>,
}

/// What the clean-up buttons would do, so they can say it before anyone clicks.
#[tauri::command]
pub fn cleanup_summary(engine: Shared) -> Cleanup {
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let tl = engine.timeline();
    let (pauses, fillers, takes) = (tl.pause_cuts(), tl.filler_cuts(), tl.take_cuts());
    let at = |cuts: &[AssetCuts]| tl.cuts_on_timeline(cuts).into_iter().map(|(a, b)| (a.0, b.0)).collect();
    Cleanup {
        pauses: tl.cut_effect(&pauses),
        fillers: tl.cut_effect(&fillers),
        pauses_at: at(&pauses),
        fillers_at: at(&fillers),
        takes: tl.cut_effect(&takes),
        takes_at: at(&takes),
    }
}

fn cut(engine: Shared, cuts: impl FnOnce(&qassa_timeline::Timeline) -> Vec<AssetCuts>, reason: CutReason) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let cuts = cuts(engine.timeline());
    if engine.timeline().cut_effect(&cuts).count == 0 {
        return Err("There is nothing to cut.".into());
    }
    engine.execute(&Command::CutSource { cuts, reason }).map_err(|e| e.to_string())?;
    Ok(snapshot(&engine))
}

#[tauri::command]
pub fn remove_pauses(engine: Shared) -> Result<Snapshot, String> {
    cut(engine, |tl| tl.pause_cuts(), CutReason::Pauses)
}

#[tauri::command]
pub fn remove_fillers(engine: Shared) -> Result<Snapshot, String> {
    cut(engine, |tl| tl.filler_cuts(), CutReason::Fillers)
}

/// Cuts the earlier tries of lines said more than once.
#[tauri::command]
pub fn remove_takes(engine: Shared) -> Result<Snapshot, String> {
    cut(engine, |tl| tl.take_cuts(), CutReason::Takes)
}

/// Cuts the given words (file and word number) out of the video.
#[tauri::command]
pub fn cut_words(engine: Shared, words: Vec<(Id, usize)>) -> Result<Snapshot, String> {
    cut(engine, |tl| tl.word_cuts(&words), CutReason::Words)
}
