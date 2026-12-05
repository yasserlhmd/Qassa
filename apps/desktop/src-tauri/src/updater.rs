//! Updates: Qassa checks GitHub for a newer signed release and, when the
//! person says yes, downloads it, installs it and restarts.
//!
//! Only where Qassa updates itself: the Windows installer, the macOS app and
//! the AppImage. Stores and package managers (Microsoft Store, Snap, Flatpak,
//! AUR, Homebrew, .deb/.rpm) update it themselves, so the check stays off
//! there. A build without the public key (QASSA_UPDATER_PUBKEY at build time)
//! never checks. Phones never do: the APK or the store updates them.

use serde::Serialize;
use tauri::AppHandle;
#[cfg(desktop)]
use tauri::Emitter;
#[cfg(desktop)]
use tauri_plugin_updater::UpdaterExt;

/// The minisign public key the releases are signed with, set by CI.
pub const PUBKEY: Option<&str> = option_env!("QASSA_UPDATER_PUBKEY");
#[cfg(desktop)]
const ENDPOINT: &str = "https://github.com/yasserlhmd/Qassa/releases/latest/download/latest.json";

/// Why this copy of Qassa does or doesn't update itself.
fn can_update(pubkey: Option<&str>, no_update: bool, appimage: bool, store: bool) -> bool {
    if pubkey.is_none_or(|k| k.trim().is_empty()) || no_update {
        return false;
    }
    if cfg!(target_os = "linux") {
        appimage
    } else {
        !store
    }
}

fn this_copy_updates() -> bool {
    if cfg!(mobile) {
        return false;
    }
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    // Microsoft Store apps live under WindowsApps; Homebrew can update the cask too,
    // but the cask allows the app's own updates.
    let store = exe.contains("\\WindowsApps\\");
    can_update(PUBKEY, std::env::var_os("QASSA_NO_UPDATE").is_some_and(|v| v == "1"), std::env::var_os("APPIMAGE").is_some(), store)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(mobile, allow(dead_code))]
pub struct UpdateInfo {
    version: String,
    current: String,
    notes: Option<String>,
}

#[cfg(desktop)]
fn updater(app: &AppHandle) -> Result<tauri_plugin_updater::Updater, String> {
    let url = ENDPOINT.parse().map_err(|e| format!("{e}"))?;
    app.updater_builder().pubkey(PUBKEY.unwrap_or_default()).endpoints(vec![url]).map_err(|e| e.to_string())?.build().map_err(|e| e.to_string())
}

/// A newer version, if there is one and this copy updates itself.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    if !this_copy_updates() {
        return Ok(None);
    }
    check(&app).await
}

#[cfg(desktop)]
async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    let found = updater(app)?.check().await.map_err(|e| e.to_string())?;
    Ok(found.map(|u| UpdateInfo { version: u.version.clone(), current: u.current_version.clone(), notes: u.body.clone() }))
}

#[cfg(mobile)]
async fn check(_app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    Ok(None)
}

/// Downloads and installs the newer version (progress as "update-progress",
/// 0 to 1), then restarts Qassa.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    if !this_copy_updates() {
        return Err("This copy of Qassa is updated by the store or package manager it came from.".into());
    }
    install(app).await
}

#[cfg(mobile)]
async fn install(_app: AppHandle) -> Result<(), String> {
    Err("On a phone, Qassa is updated by the store or APK it came from.".into())
}

#[cfg(desktop)]
async fn install(app: AppHandle) -> Result<(), String> {
    let Some(update) = updater(&app)?.check().await.map_err(|e| e.to_string())? else {
        return Err("Qassa is already up to date.".into());
    };
    let mut got = 0usize;
    let progress = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                got += chunk;
                if let Some(total) = total.filter(|t| *t > 0) {
                    let _ = progress.emit("update-progress", (got as f64 / total as f64).min(1.0));
                }
            },
            || {},
        )
        .await
        .map_err(|e| format!("The update could not be installed: {e}"))?;
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::can_update;

    #[test]
    fn only_signed_builds_that_update_themselves_check() {
        let key = Some("RWQkey");
        assert!(!can_update(None, false, true, false), "no key, no check");
        assert!(!can_update(Some(" "), false, true, false));
        assert!(!can_update(key, true, true, false), "QASSA_NO_UPDATE=1 turns it off");
        if cfg!(target_os = "linux") {
            assert!(can_update(key, false, true, false), "the AppImage updates itself");
            assert!(!can_update(key, false, false, false), ".deb, .rpm, Flatpak, Snap and AUR don't");
        } else {
            assert!(can_update(key, false, false, false));
            assert!(!can_update(key, false, false, true), "the Microsoft Store updates its copy");
        }
    }
}
