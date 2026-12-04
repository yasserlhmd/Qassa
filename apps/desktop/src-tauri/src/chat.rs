//! Chat with Qassa: a typed request becomes steps the editor runs. The word
//! rules answer at once; when they cannot place part of a request, the
//! person's own AI service or the built-in model (if downloaded) tries,
//! with the same list of steps to choose from. Only the request's words
//! are sent, never the video.

use qassa_director::chat::{rules_plan, Plan};
use qassa_director::Thinker;
use tauri::AppHandle;

#[tauri::command]
pub async fn chat_plan(app: AppHandle, request: String) -> Result<Plan, String> {
    let request: String = request.chars().take(2000).collect();
    tauri::async_runtime::spawn_blocking(move || plan(&app, &request)).await.map_err(|e| e.to_string())
}

fn plan(app: &AppHandle, request: &str) -> Plan {
    let rules = rules_plan(request);
    if rules.unknown.is_empty() || std::env::var_os("QASSA_FAKE_THINK").is_some() {
        return rules;
    }
    let thinker = if let Some(remote) = crate::models::own_service(app) {
        Thinker::remote(remote)
    } else {
        let (Some(helper), Some(dir)) = (crate::shorts::helper(), crate::captions::models_dir(app)) else { return rules };
        let model = crate::models::language_model(app);
        if !model.is_ready_in(&dir) {
            return rules;
        }
        Thinker::new(helper, model.path_in(&dir)).with_gpu(crate::shorts::gpu_helper())
    };
    match thinker.plan(request, &mut |_| true) {
        Ok(ai) if !ai.steps.is_empty() => ai,
        _ => rules,
    }
}
