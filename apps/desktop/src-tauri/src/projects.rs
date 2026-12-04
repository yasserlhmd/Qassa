//! The "My videos" library: every project is a .sard file in one folder,
//! created and saved automatically, so people never see a save dialog.

use sard_engine::Engine;
use sard_timeline::{CaptionStyle, Rational, Settings, Time, Timeline};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tauri::{AppHandle, Manager};

/// `SARD_PROJECTS_DIR` overrides the folder (used by tests).
pub fn projects_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = match std::env::var_os("SARD_PROJECTS_DIR") {
        Some(d) => PathBuf::from(d),
        None => app
            .path()
            .video_dir()
            .or_else(|_| app.path().home_dir().map(|h| h.join("Videos")))
            .map_err(|e| e.to_string())?
            .join("Sard"),
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// What the person is making; decides size and frame rate.
pub fn settings_for(format: &str) -> Result<Settings, String> {
    let (width, height) = match format {
        "vertical" => (1080, 1920),
        "landscape" => (1920, 1080),
        "square" => (1080, 1080),
        other => return Err(format!("unknown format {other}")),
    };
    Ok(Settings { width, height, fps: Rational::new(30, 1), sample_rate: 48_000 })
}

/// A free file name like "My video 3.sard".
pub fn unused_path(dir: &Path, base: &str) -> PathBuf {
    let clean: String = base
        .chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_owned();
    let base = if clean.is_empty() { "My video".to_owned() } else { clean };
    let first = dir.join(format!("{base}.sard"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{base} {n}.sard")))
        .find(|p| !p.exists())
        .unwrap()
}

/// Makes and saves a new empty project in the library, with the saved
/// brand kit and, from a template, its caption look.
pub fn create(app: &AppHandle, format: &str, name: &str, captions: Option<CaptionStyle>) -> Result<Engine, String> {
    let dir = projects_dir(app)?;
    if let Some(c) = &captions {
        c.validate()?;
    }
    let timeline = Timeline {
        settings: settings_for(format)?,
        captions: captions.unwrap_or_default(),
        brand: crate::brand::saved(app),
        ..Timeline::default()
    };
    let mut engine = Engine::new(timeline);
    engine.save_as(unused_path(&dir, name)).map_err(|e| e.to_string())?;
    Ok(engine)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub path: String,
    pub name: String,
    /// Milliseconds since 1970, for "edited 5 minutes ago".
    pub modified: u64,
    pub duration: Time,
    pub width: u32,
    pub height: u32,
    pub clips: usize,
}

/// Library projects, most recently edited first. Damaged files are skipped.
pub fn list(app: &AppHandle) -> Result<Vec<ProjectSummary>, String> {
    let dir = projects_dir(app)?;
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("sard") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(tl) = Timeline::from_json(&text) else { continue };
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        out.push(ProjectSummary {
            name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            path: path.display().to_string(),
            modified,
            duration: tl.duration(),
            width: tl.settings.width,
            height: tl.settings.height,
            clips: tl.tracks.iter().map(|t| t.clips.len()).sum(),
        });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    Ok(out)
}

/// Gives the open project a new name by renaming its file.
pub fn rename(app: &AppHandle, engine: &mut Engine, name: &str) -> Result<(), String> {
    let old = engine.path().map(Path::to_owned);
    let dir = match &old {
        Some(p) => p.parent().map(Path::to_owned).unwrap_or(projects_dir(app)?),
        None => projects_dir(app)?,
    };
    let new = unused_path(&dir, name);
    engine.save_as(&new).map_err(|e| e.to_string())?;
    if let Some(old) = old {
        if old != new {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_never_collide_and_are_safe() {
        let dir = std::env::temp_dir().join(format!("sard-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unused_path(&dir, "Trip").file_name().unwrap(), "Trip.sard");
        std::fs::write(dir.join("Trip.sard"), "").unwrap();
        assert_eq!(unused_path(&dir, "Trip").file_name().unwrap(), "Trip 2.sard");
        assert_eq!(unused_path(&dir, "a/b:c").file_name().unwrap(), "a b c.sard");
        assert_eq!(unused_path(&dir, "  ").file_name().unwrap(), "My video.sard");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn formats_set_the_size() {
        assert_eq!((settings_for("vertical").unwrap().width, settings_for("vertical").unwrap().height), (1080, 1920));
        assert_eq!(settings_for("landscape").unwrap().width, 1920);
        assert!(settings_for("cinema").is_err());
    }
}

/// Saves a first-click test result next to the videos, in "click-tests",
/// where the person running the test can find and collect it.
#[tauri::command]
pub fn save_click_test(app: AppHandle, json: String) -> Result<String, String> {
    let dir = projects_dir(&app)?.join("click-tests");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let path = dir.join(format!("click-test-{secs}.json"));
    std::fs::write(&path, json).map_err(|e| format!("could not save {}: {e}", path.display()))?;
    Ok(path.display().to_string())
}
