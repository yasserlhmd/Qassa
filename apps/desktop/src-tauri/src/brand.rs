//! The brand kit: the creator's logo, handle and accent colour, set once and
//! put on every new video. Kept as `brand.json` next to a copy of the logo,
//! so moving or deleting the original picture does not break old videos.

use crate::{snapshot, Shared, Snapshot};
use qassa_timeline::{Brand, Command};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use tauri::{AppHandle, Manager};

/// `QASSA_PROJECTS_DIR` (tests) keeps the kit beside the test library.
pub(crate) fn kit_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = match std::env::var_os("QASSA_PROJECTS_DIR") {
        Some(d) => PathBuf::from(d).join(".brand"),
        None => app.path().app_config_dir().map_err(|e| e.to_string())?.join("brand"),
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// The saved kit, if the person has made one.
pub fn saved(app: &AppHandle) -> Option<Brand> {
    let dir = kit_dir(app).ok()?;
    let text = std::fs::read_to_string(dir.join("brand.json")).ok()?;
    let mut brand: Brand = serde_json::from_str(&text).ok()?;
    brand.logo = brand.logo.map(|l| local_logo(&dir, &l));
    Some(brand)
}

/// A kit synced from another device names the logo by that device's path;
/// the same file sits in this device's kit folder, so point there.
fn local_logo(dir: &Path, logo: &str) -> String {
    let src = Path::new(logo);
    if src.is_file() {
        return logo.to_owned();
    }
    // Either separator: the kit may come from Windows or from Linux/macOS.
    let name = logo.rsplit(['/', '\\']).next().unwrap_or(logo);
    let here = dir.join(name);
    if !name.is_empty() && here.is_file() {
        here.display().to_string()
    } else {
        logo.to_owned()
    }
}

/// Copies a logo into the kit folder under a new name (so a changed logo is
/// never mistaken for the old one), unless it is already there.
fn keep_logo(dir: &Path, logo: &str) -> Result<String, String> {
    let logo = &local_logo(dir, logo);
    let src = Path::new(logo);
    if src.parent() == Some(dir) {
        return Ok(logo.to_owned());
    }
    if !src.is_file() {
        return Err(format!("could not find the picture {logo}"));
    }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let dst = dir.join(format!("logo-{stamp}.{ext}"));
    std::fs::copy(src, &dst).map_err(|e| format!("could not copy the logo: {e}"))?;
    Ok(dst.display().to_string())
}

#[tauri::command]
pub fn get_brand(app: AppHandle) -> Option<Brand> {
    saved(&app)
}

/// Saves the kit for every new video and, when `apply` is set, puts it on
/// the open video too (one undo step).
#[tauri::command]
pub fn save_brand(app: AppHandle, engine: Shared, brand: Brand, apply: bool) -> Result<Snapshot, String> {
    brand.validate()?;
    let dir = kit_dir(&app)?;
    let mut brand = brand;
    brand.logo = match brand.logo.as_deref().filter(|l| !l.is_empty()) {
        Some(l) => Some(keep_logo(&dir, l)?),
        None => None,
    };
    // `show` is per video; the saved kit always starts shown.
    let kit = Brand { show: true, ..brand.clone() };
    let json = serde_json::to_string_pretty(&kit).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("brand.json"), json).map_err(|e| format!("could not save the brand kit: {e}"))?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    if apply && engine.timeline().brand.as_ref() != Some(&brand) {
        engine.execute(&Command::SetBrand { brand: Some(brand) }).map_err(|e| e.to_string())?;
    }
    Ok(snapshot(&engine))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_logo_path_from_another_device_points_at_the_kit_folder_here() {
        let dir = std::env::temp_dir().join(format!("qassa-brand-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("logo-1.png"), b"png").unwrap();
        let here = dir.join("logo-1.png").display().to_string();
        assert_eq!(local_logo(&dir, "/home/other/.config/qassa/brand/logo-1.png"), here);
        assert_eq!(local_logo(&dir, "C:\\Users\\Sam\\AppData\\brand\\logo-1.png"), here);
        assert_eq!(keep_logo(&dir, "/home/other/brand/logo-1.png").unwrap(), here, "saving again keeps it, no error");
        assert_eq!(local_logo(&dir, "/nowhere/missing.png"), "/nowhere/missing.png");
        let _ = std::fs::remove_dir_all(dir);
    }
}
