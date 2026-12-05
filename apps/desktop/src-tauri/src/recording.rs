//! Saves a teleprompter recording made in the window into the library.

use tauri::ipc::{InvokeBody, Request};
use tauri::AppHandle;

/// Writes the recorded bytes as "Recording N.<ext>" (the next free N) in the
/// library's Recordings folder, and gives back where. The bytes come as the
/// raw body (no JSON, so long recordings stay quick); the file ending comes
/// in the `ext` header.
#[tauri::command(async)]
pub fn save_recording(app: AppHandle, request: Request<'_>) -> Result<String, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("The recording did not arrive.".into());
    };
    let ext = request.headers().get("ext").and_then(|v| v.to_str().ok()).unwrap_or("webm").to_string();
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

/// Lets the window use the camera and microphone on Linux (WebKitGTK keeps
/// them off by default and asks no one). Only camera and microphone asks are
/// allowed; anything else stays refused.
pub fn allow_camera(app: &tauri::App) {
    #[cfg(target_os = "linux")]
    {
        use tauri::Manager;
        use webkit2gtk::{glib::prelude::ObjectExt, PermissionRequestExt, SettingsExt, UserMediaPermissionRequest, WebViewExt};
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.with_webview(|wv| {
                let view = wv.inner();
                if let Some(settings) = WebViewExt::settings(&view) {
                    settings.set_enable_media_stream(true);
                    settings.set_enable_mediasource(true);
                }
                view.connect_permission_request(|_, request| {
                    if request.is::<UserMediaPermissionRequest>() {
                        request.allow();
                        return true;
                    }
                    false
                });
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = app;
}
