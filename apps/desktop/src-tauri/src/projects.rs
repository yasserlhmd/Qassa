//! The "My videos" library: every project is a .qassa file in one folder,
//! created and saved automatically, so people never see a save dialog.

use qassa_engine::Engine;
use qassa_timeline::{CaptionStyle, Rational, Settings, Time, Timeline};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tauri::{AppHandle, Manager};

/// `QASSA_PROJECTS_DIR` overrides the folder (used by tests).
pub fn projects_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = match std::env::var_os("QASSA_PROJECTS_DIR") {
        Some(d) => PathBuf::from(d),
        // An iPhone app keeps its files in its own Documents folder, which is
        // Qassa's folder already: with UIFileSharingEnabled people find it in
        // the Files app as "On My iPhone › Qassa".
        None if cfg!(target_os = "ios") => app.path().document_dir().map_err(|e| e.to_string())?,
        None => app.path().video_dir().or_else(|_| app.path().home_dir().map(|h| h.join("Videos"))).map_err(|e| e.to_string())?.join("Qassa"),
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

/// Longest file name part kept, in bytes: room left under the 255 most
/// disks allow for " 12 look.cube" and the like.
const MOST_STEM_BYTES: usize = 200;

/// A name that is safe as a file name on Windows, macOS and Linux: no
/// characters they refuse, no trailing dots or spaces, not a name Windows
/// keeps for itself (CON, NUL, COM1…), at most 200 bytes. `fallback` when
/// nothing is left.
pub fn safe_file_stem(name: &str, fallback: &str) -> String {
    let clean: String = name.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let mut clean = clean.trim().to_owned();
    if clean.len() > MOST_STEM_BYTES {
        let mut end = MOST_STEM_BYTES;
        while !clean.is_char_boundary(end) {
            end -= 1;
        }
        clean.truncate(end);
    }
    let clean = clean.trim_end_matches(['.', ' ']).trim_start().to_owned();
    if clean.is_empty() {
        return fallback.to_owned();
    }
    // Windows keeps these, with or without an extension ("con.txt").
    let first = clean.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let reserved = matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((first.starts_with("COM") || first.starts_with("LPT")) && first.len() == 4 && first[3..].chars().all(|c| c.is_ascii_digit() && c != '0'));
    if reserved {
        format!("{clean} 1")
    } else {
        clean
    }
}

/// A free file name like "My video 3.qassa".
pub fn unused_path(dir: &Path, base: &str) -> PathBuf {
    let base = safe_file_stem(base, "My video");
    let first = dir.join(format!("{base}.qassa"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{base} {n}.qassa"))).find(|p| !p.exists()).unwrap()
}

/// Makes and saves a new empty project in the library, with the saved
/// brand kit and, from a template, its caption look.
pub fn create(app: &AppHandle, format: &str, name: &str, captions: Option<CaptionStyle>) -> Result<Engine, String> {
    let dir = projects_dir(app)?;
    if let Some(c) = &captions {
        c.validate()?;
    }
    let timeline = Timeline { settings: settings_for(format)?, captions: captions.unwrap_or_default(), brand: crate::brand::saved(app), ..Timeline::default() };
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
        if !crate::legacy::is_project(&path) {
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
    out.sort_by_key(|f| std::cmp::Reverse(f.modified));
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
        let dir = std::env::temp_dir().join(format!("qassa-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unused_path(&dir, "Trip").file_name().unwrap(), "Trip.qassa");
        std::fs::write(dir.join("Trip.qassa"), "").unwrap();
        assert_eq!(unused_path(&dir, "Trip").file_name().unwrap(), "Trip 2.qassa");
        assert_eq!(unused_path(&dir, "a/b:c").file_name().unwrap(), "a b c.qassa");
        assert_eq!(unused_path(&dir, "  ").file_name().unwrap(), "My video.qassa");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_names_are_safe_on_every_system() {
        assert_eq!(safe_file_stem("Trip: day 1?", "x"), "Trip  day 1");
        assert_eq!(safe_file_stem("Ends with dots...", "x"), "Ends with dots");
        assert_eq!(safe_file_stem(" . . ", "Fallback"), "Fallback");
        assert_eq!(safe_file_stem("CON", "x"), "CON 1");
        assert_eq!(safe_file_stem("nul.txt", "x"), "nul.txt 1");
        assert_eq!(safe_file_stem("com7", "x"), "com7 1");
        assert_eq!(safe_file_stem("COM0", "x"), "COM0", "only COM1 to COM9");
        assert_eq!(safe_file_stem("Console", "x"), "Console");
        // Long names are cut at a letter's edge, under the disk's 255 bytes.
        let long = safe_file_stem(&"قصة ".repeat(80), "x");
        assert!(long.len() <= 200, "{}", long.len());
        assert!(!long.ends_with(' '));
        let dir = std::env::temp_dir().join(format!("qassa-long-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = unused_path(&dir, &"a".repeat(400));
        std::fs::write(&path, "").unwrap();
        assert!(path.file_name().unwrap().len() <= 255);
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

/// One video's places where the words were said.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub name: String,
    pub path: String,
    pub hits: Vec<qassa_timeline::search::Hit>,
}

/// Where `query` was said, across every video in the library: newest
/// videos first, a few places each.
#[tauri::command(async)]
pub fn search_library(app: AppHandle, query: String) -> Result<Vec<Found>, String> {
    if query.split_whitespace().map(qassa_timeline::search::normalize).all(|w| w.chars().count() < 2) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for p in list(&app)? {
        let Ok(text) = std::fs::read_to_string(&p.path) else { continue };
        let Ok(tl) = Timeline::from_json(&text) else { continue };
        let hits = qassa_timeline::search::find(&tl.timed_words(), &query, 5);
        if !hits.is_empty() {
            out.push(Found { name: p.name, path: p.path, hits });
        }
        if out.len() >= 30 {
            break;
        }
    }
    Ok(out)
}
