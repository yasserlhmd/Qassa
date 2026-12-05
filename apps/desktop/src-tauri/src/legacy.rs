//! The app was called Sard before it was Qassa. People who used it then keep
//! everything: the old folders are moved to the new names on first start,
//! and on Linux and macOS a link is left at the old place so projects that
//! point at files inside (made music, cleaned voices) still find them.
//! Old ".sard" project files still open.

use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const OLD_ID: &str = "org.sard.editor";

/// Where the AI service key was kept in the system keychain before the rename.
#[cfg_attr(mobile, allow(dead_code))]
pub const OLD_KEYCHAIN_SERVICE: &str = "Sard";

/// Project files from before the rename.
pub const OLD_EXTENSION: &str = "sard";

pub fn is_project(path: &Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref(), Some("qassa") | Some(OLD_EXTENSION))
}

/// Moves `old` to `new` when only the old one exists, leaving a link behind.
pub fn move_folder(old: &Path, new: &Path) -> bool {
    if !old.is_dir() || old.is_symlink() || new.exists() {
        return false;
    }
    if let Some(parent) = new.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::rename(old, new).is_err() {
        return false;
    }
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(new, old);
    true
}

/// Runs once at start, before anything reads these folders.
pub fn migrate(app: &AppHandle) {
    let p = app.path();
    let dirs: Vec<PathBuf> = [p.app_data_dir(), p.app_config_dir(), p.app_cache_dir(), p.app_local_data_dir()].into_iter().flatten().collect();
    for new in dirs {
        if let Some(old) = new.parent().map(|d| d.join(OLD_ID)) {
            move_folder(&old, &new);
        }
    }
    if std::env::var_os("QASSA_PROJECTS_DIR").is_none() {
        if let Ok(videos) = p.video_dir().or_else(|_| p.home_dir().map(|h| h.join("Videos"))) {
            move_folder(&videos.join("Sard"), &videos.join("Qassa"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_folders_move_once_and_old_projects_still_count() {
        let root = std::env::temp_dir().join(format!("qassa-legacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (old, new) = (root.join("Sard"), root.join("Qassa"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("Trip.sard"), "{}").unwrap();
        assert!(move_folder(&old, &new));
        assert!(new.join("Trip.sard").exists());
        #[cfg(unix)]
        assert!(old.join("Trip.sard").exists(), "the old path still leads to the files");
        assert!(!move_folder(&old, &new), "only once");
        assert!(is_project(Path::new("Trip.sard")) && is_project(Path::new("Trip.qassa")) && !is_project(Path::new("Trip.mp4")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
