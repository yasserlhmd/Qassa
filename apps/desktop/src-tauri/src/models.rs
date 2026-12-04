//! The AI models screen: what each AI job uses, which files are on this
//! computer, a lighter choice for weaker computers, and deleting a model to
//! free space. Nothing downloads here: a model is fetched the first time its
//! job runs, as before.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// One AI job ("captions", "shorts", "background") and a model it can use.
pub struct Choice {
    pub id: &'static str,
    pub job: &'static str,
    pub file: &'static str,
    pub bytes: u64,
    /// The smaller, faster, less accurate one.
    pub light: bool,
}

pub const CHOICES: &[Choice] = &[
    Choice { id: "whisper-turbo", job: "captions", file: sard_speech::TURBO.file, bytes: sard_speech::TURBO.bytes, light: false },
    Choice { id: "whisper-small", job: "captions", file: sard_speech::SMALL.file, bytes: sard_speech::SMALL.bytes, light: true },
    Choice { id: "qwen3-4b", job: "shorts", file: sard_director::QWEN3_4B.file, bytes: sard_director::QWEN3_4B.bytes, light: false },
    Choice { id: "qwen3-1.7b", job: "shorts", file: sard_director::QWEN3_1_7B.file, bytes: sard_director::QWEN3_1_7B.bytes, light: true },
    Choice { id: "rvm", job: "background", file: sard_matte::RVM_MOBILENET.file, bytes: sard_matte::RVM_MOBILENET.bytes, light: false },
];

/// Which model each job uses, saved for every video.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    pub captions: Option<String>,
    pub shorts: Option<String>,
}

/// `SARD_PROJECTS_DIR` (tests) keeps the settings beside the test library.
fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    match std::env::var_os("SARD_PROJECTS_DIR") {
        Some(d) => Some(PathBuf::from(d).join(".ai.json")),
        None => Some(app.path().app_config_dir().ok()?.join("ai.json")),
    }
}

pub fn settings(app: &AppHandle) -> AiSettings {
    settings_path(app).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(app: &AppHandle, s: &AiSettings) -> Result<(), String> {
    let path = settings_path(app).ok_or("no folder for settings")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(s).unwrap()).map_err(|e| format!("could not save the AI settings: {e}"))
}

/// Memory in GB, if the system says.
fn memory_gb() -> Option<f32> {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let total = sys.total_memory();
    (total > 0).then(|| total as f32 / 1_073_741_824.0)
}

/// Under this much memory the lighter models are suggested: the bigger
/// Shorts model alone needs about 4 GB while it runs.
const LIGHT_BELOW_GB: f32 = 11.5;

fn chosen_id(app: &AppHandle, job: &str) -> &'static str {
    let s = settings(app);
    let pick = match job {
        "captions" => s.captions,
        "shorts" => s.shorts,
        _ => None,
    };
    let fits = |c: &&Choice| c.job == job;
    if let Some(c) = pick.and_then(|p| CHOICES.iter().filter(fits).find(|c| c.id == p)) {
        return c.id;
    }
    // Not chosen yet: the lighter one on a computer with little memory.
    let light = memory_gb().is_some_and(|g| g < LIGHT_BELOW_GB);
    CHOICES.iter().filter(fits).find(|c| c.light == light).or_else(|| CHOICES.iter().find(|c| c.job == job)).map(|c| c.id).unwrap_or("")
}

pub fn speech_model(app: &AppHandle) -> sard_speech::SpeechModel {
    if chosen_id(app, "captions") == "whisper-small" {
        sard_speech::SMALL
    } else {
        sard_speech::TURBO
    }
}

pub fn language_model(app: &AppHandle) -> sard_director::LanguageModel {
    if chosen_id(app, "shorts") == "qwen3-1.7b" {
        sard_director::QWEN3_1_7B
    } else {
        sard_director::QWEN3_4B
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRow {
    id: &'static str,
    job: &'static str,
    bytes: u64,
    light: bool,
    /// The whole file is on this computer.
    ready: bool,
    /// Bytes of an unfinished download, kept to resume.
    partial: u64,
    chosen: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsState {
    models: Vec<ModelRow>,
    memory_gb: Option<f32>,
    suggest_light: bool,
    /// Where the files are kept.
    folder: Option<String>,
}

#[tauri::command]
pub fn ai_models(app: AppHandle) -> ModelsState {
    let dir = crate::captions::models_dir(&app);
    let memory = memory_gb();
    let models = CHOICES
        .iter()
        .map(|c| {
            let size = |name: String| dir.as_ref().and_then(|d| std::fs::metadata(d.join(name)).ok()).map(|m| m.len()).unwrap_or(0);
            ModelRow {
                id: c.id,
                job: c.job,
                bytes: c.bytes,
                light: c.light,
                ready: size(c.file.to_owned()) == c.bytes,
                partial: size(format!("{}.part", c.file)),
                chosen: c.job == "background" || chosen_id(&app, c.job) == c.id,
            }
        })
        .collect();
    ModelsState { models, memory_gb: memory, suggest_light: memory.is_some_and(|g| g < LIGHT_BELOW_GB), folder: dir.map(|d| d.display().to_string()) }
}

#[tauri::command]
pub fn ai_use(app: AppHandle, id: String) -> Result<ModelsState, String> {
    let c = CHOICES.iter().find(|c| c.id == id).ok_or_else(|| format!("unknown model {id}"))?;
    let mut s = settings(&app);
    match c.job {
        "captions" => s.captions = Some(id),
        "shorts" => s.shorts = Some(id),
        _ => {}
    }
    save(&app, &s)?;
    Ok(ai_models(app))
}

/// Deletes a model's file (and any unfinished download). It comes back by
/// itself the next time its job needs it.
#[tauri::command]
pub fn ai_delete(app: AppHandle, id: String) -> Result<ModelsState, String> {
    let c = CHOICES.iter().find(|c| c.id == id).ok_or_else(|| format!("unknown model {id}"))?;
    let dir = crate::captions::models_dir(&app).ok_or("no models folder")?;
    for name in [c.file.to_owned(), format!("{}.part", c.file)] {
        let p = dir.join(name);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("could not delete {}: {e}", p.display()))?;
        }
    }
    Ok(ai_models(app))
}
