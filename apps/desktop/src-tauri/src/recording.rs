//! Saves a teleprompter recording made in the window into the library.

use tauri::AppHandle;

/// Writes the recorded bytes as "Recording N.<ext>" (the next free N) in the
/// library's Recordings folder, and gives back where.
#[tauri::command(async)]
pub fn save_recording(app: AppHandle, bytes: Vec<u8>, ext: String) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("The recording is empty.".into());
    }
    let ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    let ext = if ext.is_empty() { "webm".to_string() } else { ext.to_ascii_lowercase() };
    let dir = crate::projects::projects_dir(&app)?.join("Recordings");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut n = 1;
    let path = loop {
        let path = dir.join(format!("Recording {n}.{ext}"));
        if !path.exists() {
            break path;
        }
        n += 1;
    };
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}
