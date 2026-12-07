//! The AI models screen: what each AI job uses, which files are on this
//! computer, a lighter choice for weaker computers, and deleting a model to
//! free space. Nothing downloads here: a model is fetched the first time its
//! job runs, as before.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// One AI job ("captions", "shorts", "background") and a model it can use.
pub struct Choice {
    pub id: &'static str,
    pub job: &'static str,
    pub file: &'static str,
    pub bytes: u64,
    /// The size name the device tiers pick by ("base", "small", "turbo",
    /// "0.6b", "1.7b", "4b").
    pub size: &'static str,
    /// A second file the model needs (a vision projector), or "".
    pub projector: &'static str,
    /// False when only a rounded size is published: the file is checked by
    /// SHA-256 when it downloads, and `bytes` is only for showing.
    pub exact: bool,
}

pub const CHOICES: &[Choice] = &[
    Choice {
        id: "whisper-turbo",
        job: "captions",
        file: qassa_speech::TURBO.file,
        bytes: qassa_speech::TURBO.bytes,
        size: "turbo",
        projector: "",
        exact: true,
    },
    Choice {
        id: "whisper-small",
        job: "captions",
        file: qassa_speech::SMALL.file,
        bytes: qassa_speech::SMALL.bytes,
        size: "small",
        projector: "",
        exact: true,
    },
    Choice { id: "whisper-base", job: "captions", file: qassa_speech::BASE.file, bytes: qassa_speech::BASE.bytes, size: "base", projector: "", exact: true },
    Choice {
        id: "qwen3-4b",
        job: "shorts",
        file: qassa_director::QWEN3_4B.file,
        bytes: qassa_director::QWEN3_4B.bytes,
        size: "4b",
        projector: "",
        exact: true,
    },
    Choice {
        id: "qwen3-1.7b",
        job: "shorts",
        file: qassa_director::QWEN3_1_7B.file,
        bytes: qassa_director::QWEN3_1_7B.bytes,
        size: "1.7b",
        projector: "",
        exact: true,
    },
    Choice {
        id: "qwen3-0.6b",
        job: "shorts",
        file: qassa_director::QWEN3_0_6B.file,
        bytes: qassa_director::QWEN3_0_6B.bytes,
        size: "0.6b",
        projector: "",
        exact: true,
    },
    Choice {
        id: "qwen3-vl-4b",
        job: "photos",
        file: qassa_director::QWEN3_VL_4B.model.file,
        bytes: 2_950_000_000,
        size: "vl-4b",
        projector: qassa_director::QWEN3_VL_4B.projector.file,
        exact: false,
    },
    Choice {
        id: "qwen3-vl-2b",
        job: "photos",
        file: qassa_director::QWEN3_VL_2B.model.file,
        bytes: 1_560_000_000,
        size: "vl-2b",
        projector: qassa_director::QWEN3_VL_2B.projector.file,
        exact: false,
    },
    Choice {
        id: "rvm",
        job: "background",
        file: qassa_matte::RVM_MOBILENET.file,
        bytes: qassa_matte::RVM_MOBILENET.bytes,
        size: "rvm",
        projector: "",
        exact: true,
    },
];

/// The size the device's tier suggests for a job.
fn suggested_size(app: &AppHandle, job: &str) -> &'static str {
    let tier = crate::device::tier(app);
    match job {
        "captions" => qassa_engine::device::whisper_for(tier),
        "shorts" => qassa_engine::device::llm_for(tier),
        // The bigger one reads labels better; only where the 4B writer fits.
        "photos" => {
            if qassa_engine::device::llm_for(tier) == "4b" {
                "vl-4b"
            } else {
                "vl-2b"
            }
        }
        _ => "rvm",
    }
}

/// The size in use for a job ("own" for the person's own service).
pub fn chosen_size(app: &AppHandle, job: &str) -> &'static str {
    if job == "shorts" && settings(app).shorts.as_deref() == Some(OWN) && settings(app).service.is_some() {
        return "own";
    }
    let id = chosen_id(app, job);
    CHOICES.iter().find(|c| c.id == id).map_or("", |c| c.size)
}

/// Forgets the person's model picks (not their own service).
pub fn reset_choices(app: &AppHandle) -> Result<(), String> {
    let mut s = settings(app);
    s.captions = None;
    if s.shorts.as_deref() != Some(OWN) {
        s.shorts = None;
    }
    save(app, &s)
}

/// Which model each job uses, saved for every video.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    pub captions: Option<String>,
    /// A model id, or "own" for the person's own AI service.
    pub shorts: Option<String>,
    /// The model that reads product photos (ad maker).
    pub photos: Option<String>,
    /// The own service's address and model (the key is in the keychain).
    pub service: Option<qassa_director::Remote>,
}

/// `QASSA_PROJECTS_DIR` (tests) keeps the settings beside the test library.
fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    match std::env::var_os("QASSA_PROJECTS_DIR") {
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
    let total = crate::sysfacts::total_memory();
    (total > 0).then_some(total as f32 / 1_073_741_824.0)
}

fn chosen_id(app: &AppHandle, job: &str) -> &'static str {
    let s = settings(app);
    let pick = match job {
        "captions" => s.captions,
        "shorts" => s.shorts,
        "photos" => s.photos,
        _ => None,
    };
    let fits = |c: &&Choice| c.job == job;
    let pick = pick.filter(|p| p != OWN);
    if let Some(c) = pick.and_then(|p| CHOICES.iter().filter(fits).find(|c| c.id == p)) {
        return c.id;
    }
    // Not chosen yet: the size this device's tier suggests.
    let size = suggested_size(app, job);
    CHOICES.iter().filter(fits).find(|c| c.size == size).or_else(|| CHOICES.iter().find(|c| c.job == job)).map(|c| c.id).unwrap_or("")
}

pub fn speech_model(app: &AppHandle) -> qassa_speech::SpeechModel {
    match chosen_id(app, "captions") {
        "whisper-small" => qassa_speech::SMALL,
        "whisper-base" => qassa_speech::BASE,
        _ => qassa_speech::TURBO,
    }
}

pub fn vision_model(app: &AppHandle) -> qassa_director::VisionModel {
    match chosen_id(app, "photos") {
        "qwen3-vl-2b" => qassa_director::QWEN3_VL_2B,
        _ => qassa_director::QWEN3_VL_4B,
    }
}

/// Whether a model's files are all here and whole.
fn is_ready(c: &Choice, size_of: &dyn Fn(&str) -> u64) -> bool {
    if c.exact {
        size_of(c.file) == c.bytes
    } else {
        size_of(c.file) > 0 && (c.projector.is_empty() || size_of(c.projector) > 0)
    }
}

pub fn language_model(app: &AppHandle) -> qassa_director::LanguageModel {
    match chosen_id(app, "shorts") {
        "qwen3-1.7b" => qassa_director::QWEN3_1_7B,
        "qwen3-0.6b" => qassa_director::QWEN3_0_6B,
        _ => qassa_director::QWEN3_4B,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRow {
    id: &'static str,
    job: &'static str,
    bytes: u64,
    size: &'static str,
    /// What this device's tier suggests.
    suggested: bool,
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
    tier: qassa_engine::device::Tier,
    /// Where the files are kept.
    folder: Option<String>,
    /// The person's own AI service, if set up (never the key itself).
    service: Option<ServiceState>,
    /// Shorts use the own service.
    own_chosen: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceState {
    base_url: String,
    model: String,
    has_key: bool,
    local: bool,
}

#[tauri::command]
pub fn ai_models(app: AppHandle) -> ModelsState {
    let dir = crate::captions::models_dir(&app);
    let memory = memory_gb();
    let models = CHOICES
        .iter()
        .map(|c| {
            let size = |name: &str| dir.as_ref().and_then(|d| std::fs::metadata(d.join(name)).ok()).map(|m| m.len()).unwrap_or(0);
            ModelRow {
                id: c.id,
                job: c.job,
                bytes: c.bytes,
                size: c.size,
                suggested: c.size == suggested_size(&app, c.job),
                ready: is_ready(c, &size),
                partial: size(&format!("{}.part", c.file)) + if c.projector.is_empty() { 0 } else { size(&format!("{}.part", c.projector)) },
                chosen: c.job == "background" || chosen_id(&app, c.job) == c.id,
            }
        })
        .collect();
    let set = settings(&app);
    let service = set.service.as_ref().map(|r| ServiceState {
        base_url: r.base_url.clone(),
        model: r.model.clone(),
        has_key: load_key(&app).is_some(),
        local: r.is_local(),
    });
    ModelsState {
        models,
        memory_gb: memory,
        tier: crate::device::tier(&app),
        folder: dir.map(|d| d.display().to_string()),
        own_chosen: set.service.is_some() && set.shorts.as_deref() == Some(OWN),
        service,
    }
}

#[tauri::command]
pub fn ai_use(app: AppHandle, id: String) -> Result<ModelsState, String> {
    let mut s = settings(&app);
    if id == OWN {
        if s.service.is_none() {
            return Err("Set up your AI service first.".into());
        }
        s.shorts = Some(id);
        save(&app, &s)?;
        return Ok(ai_models(app));
    }
    let c = CHOICES.iter().find(|c| c.id == id).ok_or_else(|| format!("unknown model {id}"))?;
    match c.job {
        "captions" => s.captions = Some(id),
        "shorts" => s.shorts = Some(id),
        "photos" => s.photos = Some(id),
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
    let mut names = vec![c.file.to_owned(), format!("{}.part", c.file)];
    if !c.projector.is_empty() {
        names.extend([c.projector.to_owned(), format!("{}.part", c.projector)]);
    }
    for name in names {
        let p = dir.join(name);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("could not delete {}: {e}", p.display()))?;
        }
    }
    Ok(ai_models(app))
}

/// The choice id for "use my own AI service" (Shorts picks and hooks).
pub const OWN: &str = "own";

// Computers and iPhones keep the key in the system keychain; Android phones
// in a private file that backups leave out.
#[cfg_attr(target_os = "android", allow(dead_code))]
const KEYCHAIN_SERVICE: &str = "Qassa";
#[cfg_attr(target_os = "android", allow(dead_code))]
const KEYCHAIN_USER: &str = "ai-service-key";

/// In tests (`QASSA_PROJECTS_DIR`) the key is kept in a file beside the
/// library, since there is no keychain there.
fn test_key_file() -> Option<PathBuf> {
    std::env::var_os("QASSA_PROJECTS_DIR").map(|d| PathBuf::from(d).join(".ai-key"))
}

/// Android has no system keychain Qassa can reach: the key is kept in the
/// app's private folder, which other apps cannot read, in its no_backup
/// part, which Android never puts in a backup or moves to a new phone.
#[cfg(target_os = "android")]
static PHONE_KEY_FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Where Android keeps the key: `<data>/no_backup/.ai-key` (the folder
/// Context.getNoBackupFilesDir() names).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn no_backup_key_file(data_dir: &Path) -> PathBuf {
    data_dir.join("no_backup").join(".ai-key")
}

/// A key saved by an older Qassa in a place backups copy: moved to `to`
/// (or into the keychain when `to` is None), and the old file removed.
#[cfg_attr(desktop, allow(dead_code))]
fn move_old_key(old: &Path, to: Option<&Path>) {
    let Ok(key) = std::fs::read_to_string(old) else { return };
    let kept = match to {
        _ if key.is_empty() => true,
        Some(new) if new.exists() => true,
        Some(new) => new.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(new, &key).is_ok(),
        None => keychain_store(Some(&key)).is_ok(),
    };
    if kept {
        let _ = std::fs::remove_file(old);
    }
}

/// At start-up on a phone: where the own-key setting keeps the key, and a
/// key an older Qassa kept in a backed-up file moved out of it.
pub fn set_key_dir(app: &AppHandle) {
    #[cfg(mobile)]
    let old = app.path().app_config_dir().ok().map(|d| d.join(".ai-key"));
    #[cfg(target_os = "android")]
    if let Ok(dir) = app.path().data_dir() {
        let file = no_backup_key_file(&dir);
        if let Some(old) = &old {
            move_old_key(old, Some(&file));
        }
        let _ = PHONE_KEY_FILE.set(file);
    }
    // iOS: the keychain, which iCloud does not sync for Qassa's item.
    #[cfg(target_os = "ios")]
    if let Some(old) = &old {
        if test_key_file().is_none() {
            move_old_key(old, None);
        }
    }
    let _ = app;
}

fn key_file() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    if let Some(f) = PHONE_KEY_FILE.get() {
        return Some(test_key_file().unwrap_or_else(|| f.clone()));
    }
    test_key_file()
}

fn load_key(_app: &AppHandle) -> Option<String> {
    if let Some(f) = key_file() {
        return std::fs::read_to_string(f).ok().filter(|k| !k.is_empty());
    }
    keychain_load()
}

#[cfg(target_os = "android")]
fn keychain_load() -> Option<String> {
    None
}

#[cfg(target_os = "ios")]
fn keychain_load() -> Option<String> {
    keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_USER).ok()?.get_password().ok().filter(|k| !k.is_empty())
}

#[cfg(desktop)]
fn keychain_load() -> Option<String> {
    if let Some(k) = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_USER).ok()?.get_password().ok().filter(|k| !k.is_empty()) {
        return Some(k);
    }
    // Kept before the app was renamed: move it under the new name.
    let old = keyring::Entry::new(crate::legacy::OLD_KEYCHAIN_SERVICE, KEYCHAIN_USER).ok()?;
    let k = old.get_password().ok().filter(|k| !k.is_empty())?;
    if store_key(Some(&k)).is_ok() {
        let _ = old.delete_credential();
    }
    Some(k)
}

fn store_key(key: Option<&str>) -> Result<(), String> {
    if let Some(f) = key_file() {
        return match key {
            Some(k) => {
                if let Some(dir) = f.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                }
                std::fs::write(f, k).map_err(|e| e.to_string())
            }
            None => {
                let _ = std::fs::remove_file(f);
                Ok(())
            }
        };
    }
    keychain_store(key)
}

#[cfg(target_os = "android")]
fn keychain_store(_key: Option<&str>) -> Result<(), String> {
    Err("This phone could not keep the key.".into())
}

#[cfg(target_os = "ios")]
fn keychain_store(key: Option<&str>) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_USER).map_err(|e| e.to_string())?;
    match key {
        Some(k) => entry.set_password(k).map_err(|e| format!("This phone could not keep the key ({e}).")),
        None => match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        },
    }
}

#[cfg(desktop)]
fn keychain_store(key: Option<&str>) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_USER).map_err(|e| e.to_string())?;
    match key {
        Some(k) => entry.set_password(k).map_err(|e| {
            format!("Your system keychain could not keep the key ({e}). On Linux, a keyring such as KWallet or GNOME Keyring needs to be running.")
        }),
        None => match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        },
    }
}

/// Another key of the person's own, kept the same way as the AI service's
/// (the system keychain; a private file on Android; a file in tests),
/// under its own name ("pexels-key", "pixabay-key").
pub fn named_key(user: &str) -> Option<String> {
    if let Some(f) = named_key_file(user) {
        return std::fs::read_to_string(f).ok().map(|k| k.trim().to_owned()).filter(|k| !k.is_empty());
    }
    named_keychain_load(user)
}

/// Saves (or, with None, forgets) one of the person's own keys.
pub fn set_named_key(user: &str, key: Option<&str>) -> Result<(), String> {
    if let Some(f) = named_key_file(user) {
        return match key {
            Some(k) => {
                if let Some(dir) = f.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                }
                std::fs::write(f, k).map_err(|e| e.to_string())
            }
            None => {
                let _ = std::fs::remove_file(f);
                Ok(())
            }
        };
    }
    named_keychain_store(user, key)
}

#[cfg(target_os = "android")]
fn named_keychain_load(_user: &str) -> Option<String> {
    None
}

#[cfg(not(target_os = "android"))]
fn named_keychain_load(user: &str) -> Option<String> {
    keyring::Entry::new(KEYCHAIN_SERVICE, user).ok()?.get_password().ok().filter(|k| !k.is_empty())
}

#[cfg(target_os = "android")]
fn named_keychain_store(_user: &str, _key: Option<&str>) -> Result<(), String> {
    Err("This phone could not keep the key.".into())
}

#[cfg(not(target_os = "android"))]
fn named_keychain_store(user: &str, key: Option<&str>) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYCHAIN_SERVICE, user).map_err(|e| e.to_string())?;
    match key {
        Some(k) => entry.set_password(k).map_err(|e| format!("Your system keychain could not keep the key ({e}).")),
        None => match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        },
    }
}

/// Where a named key is kept as a file: beside the AI key on Android and in
/// tests; None where the keychain keeps it.
fn named_key_file(user: &str) -> Option<PathBuf> {
    let name: String = user.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    key_file().and_then(|f| f.parent().map(|d| d.join(format!(".{name}"))))
}

/// The own AI service with its key, when Shorts are set to use it.
pub fn own_service(app: &AppHandle) -> Option<qassa_director::Remote> {
    let s = settings(app);
    if s.shorts.as_deref() != Some(OWN) {
        return None;
    }
    let mut r = s.service?;
    r.key = load_key(app).unwrap_or_default();
    Some(r)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceForm {
    base_url: String,
    model: String,
    /// None keeps the saved key; an empty string removes it.
    key: Option<String>,
}

fn form_remote(app: &AppHandle, f: &ServiceForm) -> qassa_director::Remote {
    let key = match &f.key {
        Some(k) => k.trim().to_owned(),
        None => load_key(app).unwrap_or_default(),
    };
    qassa_director::Remote { base_url: f.base_url.trim().to_owned(), key, model: f.model.trim().to_owned() }
}

/// Sends one tiny question to check the address, key and model. Runs off
/// the main thread, since a slow service can take a while.
#[tauri::command]
pub async fn ai_service_test(app: AppHandle, form: ServiceForm) -> Result<(), String> {
    let remote = form_remote(&app, &form);
    tauri::async_runtime::spawn_blocking(move || remote.check().map_err(|e| e.to_string())).await.map_err(|e| e.to_string())?
}

/// Saves the service (key to the keychain) and uses it for Shorts.
#[tauri::command]
pub fn ai_service_save(app: AppHandle, form: ServiceForm) -> Result<ModelsState, String> {
    let remote = form_remote(&app, &form);
    if remote.base_url.is_empty() || remote.model.is_empty() {
        return Err("Fill in the address and the model name.".into());
    }
    if let Some(k) = &form.key {
        store_key(if k.trim().is_empty() { None } else { Some(k.trim()) })?;
    }
    let mut s = settings(&app);
    s.service = Some(qassa_director::Remote { key: String::new(), ..remote });
    s.shorts = Some(OWN.into());
    save(&app, &s)?;
    Ok(ai_models(app))
}

/// Forgets the service and its key; Shorts go back to the built-in model.
#[tauri::command]
pub fn ai_service_forget(app: AppHandle) -> Result<ModelsState, String> {
    store_key(None)?;
    let mut s = settings(&app);
    s.service = None;
    if s.shorts.as_deref() == Some(OWN) {
        s.shorts = None;
    }
    save(&app, &s)?;
    Ok(ai_models(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_keeps_the_key_where_backups_never_look() {
        assert_eq!(no_backup_key_file(Path::new("/data/user/0/org.qassa.editor")), PathBuf::from("/data/user/0/org.qassa.editor/no_backup/.ai-key"));
    }

    #[test]
    fn a_key_in_a_backed_up_file_moves_out_of_it() {
        let dir = std::env::temp_dir().join(format!("qassa-key-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = dir.join("org.qassa.editor/.ai-key");
        let new = no_backup_key_file(&dir);
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "sk-test").unwrap();
        move_old_key(&old, Some(&new));
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "sk-test");
        assert!(!old.exists(), "the backed-up copy is gone");
        // A key saved since wins over an older copy, which is still removed.
        std::fs::write(&old, "sk-old").unwrap();
        move_old_key(&old, Some(&new));
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "sk-test");
        assert!(!old.exists());
        // Nothing to move: nothing happens.
        move_old_key(&old, Some(&new));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
