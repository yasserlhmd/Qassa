//! The brand kit: the creator's logo, handle and accent colour, set once and
//! put on every new video. Kept as `brand.json` next to a copy of the logo,
//! so moving or deleting the original picture does not break old videos.
//!
//! Brand profiles: someone who makes videos for several brands (their own,
//! a client's) keeps one kit per brand in `profiles.json` and switches with
//! one click. `brand.json` always holds the profile in use, so new videos
//! and older Qassa versions keep working. Both files sync between devices.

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
pub(crate) fn local_logo(dir: &Path, logo: &str) -> String {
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
    // The profile in use follows the kit.
    let mut profiles = Profiles::load(&dir, Some(kit.clone()));
    if let Some(x) = profiles.list.iter_mut().find(|x| Some(&x.id) == profiles.active.as_ref()) {
        x.brand = kit;
    }
    write_profiles(&dir, &profiles)?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    if apply && engine.timeline().brand.as_ref() != Some(&brand) {
        engine.execute(&Command::SetBrand { brand: Some(brand) }).map_err(|e| e.to_string())?;
    }
    Ok(snapshot(&engine))
}

/// One saved kit with a name.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub brand: Brand,
}

/// All profiles and which one is in use.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profiles {
    pub active: Option<String>,
    pub list: Vec<Profile>,
}

const MOST_PROFILES: usize = 30;

impl Profiles {
    /// Profiles as saved; an older kit (only `brand.json`) becomes the first profile.
    fn load(dir: &Path, current: Option<Brand>) -> Profiles {
        let mut p: Profiles = std::fs::read_to_string(dir.join("profiles.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        p.list.retain(|x| !x.id.is_empty() && x.brand.validate().is_ok());
        for x in &mut p.list {
            x.brand.logo = x.brand.logo.take().map(|l| local_logo(dir, &l));
        }
        if p.list.is_empty() {
            if let Some(b) = current {
                p.list.push(Profile { id: "p1".into(), name: String::new(), brand: b });
                p.active = Some("p1".into());
            }
        }
        if p.active.as_ref().is_none_or(|a| !p.list.iter().any(|x| &x.id == a)) {
            p.active = p.list.first().map(|x| x.id.clone());
        }
        p
    }

    fn new_id(&self) -> String {
        (1..).map(|n| format!("p{n}")).find(|id| !self.list.iter().any(|x| &x.id == id)).unwrap_or_default()
    }
}

fn write_profiles(dir: &Path, p: &Profiles) -> Result<(), String> {
    let json = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    let tmp = dir.join("profiles.json.part");
    std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, dir.join("profiles.json"))).map_err(|e| format!("could not save the brand profiles: {e}"))
}

fn write_kit(dir: &Path, brand: &Brand) -> Result<(), String> {
    let kit = Brand { show: true, ..brand.clone() };
    let json = serde_json::to_string_pretty(&kit).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("brand.json"), json).map_err(|e| format!("could not save the brand kit: {e}"))
}

#[tauri::command]
pub fn brand_profiles(app: AppHandle) -> Result<Profiles, String> {
    let dir = kit_dir(&app)?;
    Ok(Profiles::load(&dir, saved(&app)))
}

/// Saves a profile (a new one when `id` is empty), makes it the one in use,
/// and when `apply` is set puts it on the open video (one undo step).
#[tauri::command]
pub fn brand_profile_save(app: AppHandle, engine: Shared, id: String, name: String, brand: Brand, apply: bool) -> Result<(Profiles, Snapshot), String> {
    brand.validate()?;
    let name: String = name.trim().chars().take(40).collect();
    let dir = kit_dir(&app)?;
    let mut p = Profiles::load(&dir, saved(&app));
    let mut brand = brand;
    brand.logo = match brand.logo.as_deref().filter(|l| !l.is_empty()) {
        Some(l) => Some(keep_logo(&dir, l)?),
        None => None,
    };
    let id = if id.is_empty() || !p.list.iter().any(|x| x.id == id) {
        if p.list.len() >= MOST_PROFILES {
            return Err(format!("Qassa keeps up to {MOST_PROFILES} brands. Delete one first."));
        }
        let id = p.new_id();
        p.list.push(Profile { id: id.clone(), name, brand: Brand { show: true, ..brand.clone() } });
        id
    } else {
        let x = p.list.iter_mut().find(|x| x.id == id).expect("checked above");
        x.name = name;
        x.brand = Brand { show: true, ..brand.clone() };
        id
    };
    p.active = Some(id);
    write_profiles(&dir, &p)?;
    write_kit(&dir, &brand)?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    if apply && engine.timeline().brand.as_ref() != Some(&brand) {
        engine.execute(&Command::SetBrand { brand: Some(brand) }).map_err(|e| e.to_string())?;
    }
    Ok((p, snapshot(&engine)))
}

/// Switches to another profile for new videos and, with `apply`, the open one.
#[tauri::command]
pub fn brand_profile_use(app: AppHandle, engine: Shared, id: String, apply: bool) -> Result<(Profiles, Snapshot), String> {
    let dir = kit_dir(&app)?;
    let mut p = Profiles::load(&dir, saved(&app));
    let brand = p.list.iter().find(|x| x.id == id).map(|x| x.brand.clone()).ok_or("That brand is gone.")?;
    p.active = Some(id);
    write_profiles(&dir, &p)?;
    write_kit(&dir, &brand)?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    if apply {
        // Keep this video's own "show" choice.
        let show = engine.timeline().brand.as_ref().is_none_or(|b| b.show);
        let brand = Brand { show, ..brand };
        if engine.timeline().brand.as_ref() != Some(&brand) {
            engine.execute(&Command::SetBrand { brand: Some(brand) }).map_err(|e| e.to_string())?;
        }
    }
    Ok((p, snapshot(&engine)))
}

/// Deletes a profile (never the last one). Videos keep the brand they have.
#[tauri::command]
pub fn brand_profile_delete(app: AppHandle, id: String) -> Result<Profiles, String> {
    let dir = kit_dir(&app)?;
    let mut p = Profiles::load(&dir, saved(&app));
    if p.list.len() <= 1 {
        return Err("Keep at least one brand.".into());
    }
    p.list.retain(|x| x.id != id);
    if p.active.as_deref() == Some(id.as_str()) {
        p.active = p.list.first().map(|x| x.id.clone());
        if let Some(b) = p.list.first().map(|x| x.brand.clone()) {
            write_kit(&dir, &b)?;
        }
    }
    write_profiles(&dir, &p)?;
    Ok(p)
}

/// Three ready palettes from a picture (a logo, a product photo): each an
/// accent with a text colour that is easy to read on it.
#[tauri::command(async)]
pub fn brand_palettes(path: String) -> Result<Vec<qassa_engine::palette::Palette>, String> {
    let mut decoder = qassa_media::VideoDecoder::open(&path).map_err(|_| "Qassa could not read that picture. Try a PNG or JPG.".to_string())?;
    let frame = decoder.frame_at(qassa_timeline::Time::ZERO, 256, 256).map_err(|_| "Qassa could not read that picture. Try a PNG or JPG.".to_string())?;
    let found = qassa_engine::palette::palettes(&frame.data);
    if found.is_empty() {
        return Err("That picture has no colours to take (it is all see-through).".into());
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_kit_becomes_the_first_profile_and_ids_stay_unique() {
        let dir = std::env::temp_dir().join(format!("qassa-profiles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(dir.join("profiles.json"));
        assert_eq!(Profiles::load(&dir, None), Profiles::default());
        let mine = Brand { handle: "@me".into(), ..Brand::default() };
        let mut p = Profiles::load(&dir, Some(mine.clone()));
        assert_eq!(p.list.len(), 1);
        assert_eq!(p.active.as_deref(), Some("p1"));
        assert_eq!(p.new_id(), "p2");
        p.list.push(Profile { id: "p2".into(), name: "Client".into(), brand: Brand { accent: "#112233".into(), ..Brand::default() } });
        p.active = Some("gone".into());
        write_profiles(&dir, &p).unwrap();
        let back = Profiles::load(&dir, Some(mine));
        assert_eq!(back.list.len(), 2);
        assert_eq!(back.active.as_deref(), Some("p1"), "a missing active profile falls back to the first");
        let _ = std::fs::remove_dir_all(dir);
    }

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
