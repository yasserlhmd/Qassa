//! 3D scenes: the ready scenes, characters and objects to pick from, scenes
//! from plain words (the 3D panel and Ask Qassa use the same rules), a
//! character from a photo, and "Open in Blender" for people who have it.

use crate::basics::{made_dir, stamp};
use crate::Shared;
use qassa_stage::{blender, photo, places, props, ready, words};
use qassa_timeline::{FigureKind, FigureLook, Id, Stage, StageStyle, Time};
use serde::Serialize;
use std::sync::PoisonError;
use tauri::AppHandle;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    id: &'static str,
    en: &'static str,
    ar: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalogue {
    scenes: &'static [ready::ReadyScene],
    figures: Vec<ready::ReadyFigure>,
    places: Vec<Named>,
    props: Vec<Named>,
    styles: Vec<StageStyle>,
    skins: &'static [&'static str],
    hairs: &'static [&'static str],
    cloths: &'static [&'static str],
    /// Where Blender is, when installed (desktop only).
    blender: Option<String>,
}

/// Everything the 3D panel offers.
#[tauri::command(async)]
pub fn stage_catalogue() -> Catalogue {
    Catalogue {
        scenes: ready::SCENES,
        figures: ready::figures(),
        places: places::PLACES.iter().map(|p| Named { id: p.id, en: p.en, ar: p.ar }).collect(),
        props: props::PROPS.iter().filter(|p| p.id != "pedestal").map(|p| Named { id: p.id, en: p.en, ar: p.ar }).collect(),
        styles: StageStyle::ALL.to_vec(),
        skins: ready::SKIN_SWATCHES,
        hairs: ready::HAIR_SWATCHES,
        cloths: ready::CLOTH_SWATCHES,
        blender: blender::find().map(|b| b.label()),
    }
}

/// Ready scene `ready_id` as a new scene `id`, from `at` for `seconds`.
#[tauri::command(async)]
pub fn stage_ready_scene(ready_id: String, id: String, at: i64, seconds: f64) -> Result<Stage, String> {
    ready::scene(&ready_id, &id, Time(at), seconds).ok_or_else(|| format!("no ready scene {ready_id}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Understood {
    stage: Stage,
    unknown: Vec<String>,
    changed: bool,
}

/// Changes `stage` (or a new scene `id` from `at` for `seconds`) as `text` asks.
#[tauri::command(async)]
pub fn stage_understand(text: String, stage: Option<Stage>, id: String, at: i64, seconds: f64) -> Understood {
    let start = stage.unwrap_or_else(|| words::empty_stage(&id, Time(at), seconds));
    let u = words::understand(&text, &start);
    Understood { stage: u.stage, unknown: u.unknown, changed: u.changed }
}

/// A character looking like the person in a photo or a video (at `seconds`).
/// The app asks for the person's consent first; the look is marked for the AI label.
#[tauri::command(async)]
pub fn stage_from_photo(path: String, kind: FigureKind, seconds: Option<f64>) -> Result<FigureLook, String> {
    let mut d = qassa_media::VideoDecoder::open(&path).map_err(|e| e.to_string())?;
    let frame = d.frame_at(Time::from_seconds(seconds.unwrap_or(0.0)), 1280, 1280).map_err(|e| e.to_string())?;
    let face = qassa_engine::faces::FaceFinder::new()
        .face_boxes(&frame)
        .into_iter()
        .next()
        .ok_or("No face was found in this picture. Try one where the face is clear and facing the camera.")?;
    Ok(photo::look_from_photo(&frame.data, frame.width, frame.height, face, kind))
}

/// Whether a 3D file can be used (glTF, GLB or VRM), with the reason when not.
#[tauri::command(async)]
pub fn stage_check_model(path: String) -> Result<(), String> {
    qassa_stage::Model::open(std::path::Path::new(&path)).map(|_| ()).map_err(|e| e.to_string())
}

/// Saves scene `id` as it looks at `at` to a GLB file and opens it in Blender.
/// Returns the file, so the person can find it again.
#[tauri::command(async)]
pub fn stage_open_in_blender(app: AppHandle, engine: Shared, id: Id, at: i64) -> Result<String, String> {
    let b = blender::find().ok_or("Blender is not installed on this computer. It is free from blender.org.")?;
    let stage = {
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        engine.timeline().stages.iter().find(|s| s.id == id).cloned().ok_or("That 3D scene is gone.")?
    };
    let mut inputs = qassa_stage::Inputs::default();
    for file in stage.props.iter().filter_map(|p| p.model.clone()) {
        if let Ok(m) = qassa_stage::Model::open(std::path::Path::new(&file)) {
            inputs.models.insert(file, std::sync::Arc::new(m));
        }
    }
    let t = ((Time(at) - stage.start).as_seconds() as f32).clamp(0.0, stage.duration.as_seconds() as f32);
    let parts = qassa_stage::scene::parts(&stage, t, &inputs);
    let file = made_dir(&app, "scenes")?.join(format!("scene-{}.glb", stamp()));
    std::fs::write(&file, qassa_stage::model::to_glb(&parts)).map_err(|e| e.to_string())?;
    b.open_command(&file).spawn().map_err(|e| format!("Blender did not start: {e}"))?;
    Ok(file.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_has_both_languages() {
        let c = stage_catalogue();
        assert!(c.scenes.len() >= 10 && c.figures.len() >= 10 && c.props.len() >= 30 && c.places.len() >= 10);
        assert!(c.props.iter().all(|p| !p.ar.is_empty()));
        assert!(!c.props.iter().any(|p| p.id == "pedestal"), "stands come by themselves");
    }

    #[test]
    fn words_make_a_new_scene_or_change_one() {
        let u = stage_understand("a robot waving in space".into(), None, "stage1".into(), 0, 5.0);
        assert!(u.changed && u.stage.place == "space" && u.stage.figures.len() == 1);
        let again = stage_understand("make it neon".into(), Some(u.stage.clone()), "ignored".into(), 0, 5.0);
        assert_eq!(again.stage.id, Id::new("stage1"));
        assert_eq!(again.stage.style, StageStyle::Neon);
    }
}
