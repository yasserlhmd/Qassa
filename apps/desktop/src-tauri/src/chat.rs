//! Chat with Qassa: a typed request becomes steps the editor runs. The word
//! rules answer at once; when they cannot place part of a request, the
//! person's own AI service or the built-in model (if downloaded) tries,
//! with the same list of steps to choose from. Only the request's words
//! are sent, never the video.

use qassa_director::chat::{rules_plan_with, Plan};
use qassa_director::diagnose::{all_topics, rules_topics, Topics};
use qassa_director::Thinker;
use serde::Serialize;
use tauri::AppHandle;
use tauri::Manager;

#[tauri::command]
pub async fn chat_plan(app: AppHandle, request: String) -> Result<Plan, String> {
    let request: String = request.chars().take(2000).collect();
    tauri::async_runtime::spawn_blocking(move || plan(&app, &request)).await.map_err(|e| e.to_string())
}

/// Debug mode: which parts of the video to investigate for a described problem.
#[tauri::command]
pub async fn chat_diagnose(app: AppHandle, symptom: String) -> Result<Topics, String> {
    let symptom: String = symptom.chars().take(2000).collect();
    tauri::async_runtime::spawn_blocking(move || diagnose(&app, &symptom)).await.map_err(|e| e.to_string())
}

fn diagnose(app: &AppHandle, symptom: &str) -> Topics {
    let rules = rules_topics(symptom);
    if !rules.topics.is_empty() || crate::shorts::fake() {
        return if rules.topics.is_empty() { all_topics() } else { rules };
    }
    match thinker(app).map(|t| t.diagnose(symptom, &mut |_| true)) {
        Some(Ok(ai)) if !ai.topics.is_empty() => ai,
        _ => all_topics(),
    }
}

/// Points for a video, and where they come from.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaPoints {
    points: Vec<String>,
    /// Written by an AI for this subject; else they are Qassa's own common ones.
    by_ai: bool,
}

/// Points for a video about `topic`, written by the AI that is ready here,
/// else common ones for an everyday subject. None: the chat asks the person
/// for theirs.
#[tauri::command]
pub async fn idea_points_for(app: AppHandle, topic: String, arabic: bool) -> Result<IdeaPoints, String> {
    let topic: String = topic.chars().take(300).collect();
    tauri::async_runtime::spawn_blocking(move || {
        let ai = if crate::shorts::fake() { None } else { thinker(&app) };
        let points = ai.and_then(|t| t.points(&topic, arabic, &mut |_| true).ok()).unwrap_or_default();
        match points.is_empty() {
            true => IdeaPoints { points: qassa_director::tips::common_points(&topic, arabic), by_ai: false },
            false => IdeaPoints { points, by_ai: true },
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// The person's own service, else the built-in model if it is downloaded.
fn thinker(app: &AppHandle) -> Option<Thinker> {
    if let Some(remote) = crate::models::own_service(app) {
        return Some(Thinker::remote(remote));
    }
    let (helper, dir) = (crate::shorts::helper()?, crate::captions::models_dir(app)?);
    let model = crate::models::language_model(app);
    model.is_ready_in(&dir).then(|| Thinker::new(helper, model.path_in(&dir)).with_gpu(crate::shorts::gpu_helper()))
}

fn plan(app: &AppHandle, request: &str) -> Plan {
    let has_scene = app
        .try_state::<std::sync::Mutex<qassa_engine::Engine>>()
        .is_some_and(|e| !e.lock().unwrap_or_else(std::sync::PoisonError::into_inner).timeline().stages.is_empty());
    let rules = rules_plan_with(request, has_scene);
    if rules.unknown.is_empty() || crate::shorts::fake() {
        return rules;
    }
    let Some(thinker) = thinker(app) else { return rules };
    match thinker.plan(request, &mut |_| true) {
        Ok(ai) if !ai.steps.is_empty() => ai,
        _ => rules,
    }
}
