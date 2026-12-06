//! Saves a teleprompter recording made in the window into the library.
//!
//! The recording is streamed: the window sends a piece about every second,
//! each piece is added to "Recording N.<ext>.part" in the library's
//! Recordings folder, and at the end the file is given its real name. So a
//! long recording is never held in memory, and a stopped one never looks
//! finished.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::ipc::{InvokeBody, Request};
use tauri::AppHandle;

/// A recording being written: its .part file, open, and the name it gets.
struct Active {
    file: File,
    part: PathBuf,
    dir: PathBuf,
    ext: String,
    written: u64,
}

/// Recordings being written, by the id `recording_start` gave. Ids are made
/// here and only ever looked up, never used as a path.
static ACTIVE: Mutex<Option<HashMap<String, Active>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn with_active<T>(f: impl FnOnce(&mut HashMap<String, Active>) -> T) -> T {
    let mut guard = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// A safe file ending: up to 8 letters and digits, lower case ("webm" if none).
fn clean_ext(ext: &str) -> String {
    let ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    if ext.is_empty() {
        "webm".to_string()
    } else {
        ext.to_ascii_lowercase()
    }
}

/// "Recording N.<ext>" for the first N with no such file (nor one being written).
fn free_name(dir: &Path, ext: &str) -> PathBuf {
    let mut n = 1;
    loop {
        let path = dir.join(format!("Recording {n}.{ext}"));
        if !path.exists() && !dir.join(format!("Recording {n}.{ext}.part")).exists() {
            return path;
        }
        n += 1;
    }
}

fn part_of(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

/// Starts a recording in `dir`: makes its empty .part file and gives its id.
pub(crate) fn start_in(dir: &Path, ext: &str) -> Result<String, String> {
    let ext = clean_ext(ext);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (file, part) = loop {
        let part = part_of(&free_name(dir, &ext));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(f) => break (f, part),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let id = format!("{:x}{:x}", NEXT.fetch_add(1, Ordering::Relaxed), since);
    with_active(|a| a.insert(id.clone(), Active { file, part, dir: dir.to_path_buf(), ext, written: 0 }));
    Ok(id)
}

/// Adds a piece to the end of a recording.
fn append_to(id: &str, bytes: &[u8]) -> Result<(), String> {
    with_active(|a| {
        let rec = a.get_mut(id).ok_or("This recording is not being saved any more.")?;
        rec.file.write_all(bytes).map_err(|e| format!("Could not save the recording: {e}"))?;
        rec.written += bytes.len() as u64;
        Ok(())
    })
}

/// Ends a recording: gives the .part file its real name, and gives that path.
pub(crate) fn finish_rec(id: &str) -> Result<PathBuf, String> {
    let rec = with_active(|a| a.remove(id)).ok_or("This recording is not being saved any more.")?;
    let Active { file, part, dir, ext, written } = rec;
    let synced = file.sync_all();
    drop(file);
    if written == 0 {
        let _ = std::fs::remove_file(&part);
        return Err("The recording is empty.".into());
    }
    synced.map_err(|e| e.to_string())?;
    // Its own name, unless a file of that name turned up meanwhile.
    let own = part.with_extension("");
    let path = if own.exists() { free_name(&dir, &ext) } else { own };
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Drops a recording and its .part file.
pub(crate) fn cancel_rec(id: &str) {
    if let Some(rec) = with_active(|a| a.remove(id)) {
        drop(rec.file);
        let _ = std::fs::remove_file(rec.part);
    }
}

/// Starts saving a recording with file ending `ext` ("webm", "mp4") in the
/// library's Recordings folder; gives the id the pieces are sent with.
#[tauri::command(async)]
pub fn recording_start(app: AppHandle, ext: String) -> Result<String, String> {
    start_in(&crate::projects::projects_dir(&app)?.join("Recordings"), &ext)
}

/// Adds one piece of a recording. The bytes come as the raw body (no JSON,
/// so it stays quick); the id comes in the `id` header.
#[tauri::command(async)]
pub fn recording_append(request: Request<'_>) -> Result<(), String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("The recording did not arrive.".into());
    };
    let id = request.headers().get("id").and_then(|v| v.to_str().ok()).ok_or("The recording did not arrive.")?;
    append_to(id, bytes)
}

/// Ends a recording; gives where it was saved ("Recording N.<ext>").
#[tauri::command(async)]
pub fn recording_finish(id: String) -> Result<String, String> {
    finish_rec(&id).map(|p| p.display().to_string())
}

/// Throws a recording away.
#[tauri::command(async)]
pub fn recording_cancel(id: String) {
    cancel_rec(&id);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("qassa-rec-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn pieces_are_added_in_order_and_the_file_gets_its_name() {
        let dir = temp("finish");
        let id = start_in(&dir, "WebM").unwrap();
        assert!(dir.join("Recording 1.webm.part").exists());
        append_to(&id, b"abc").unwrap();
        append_to(&id, b"def").unwrap();
        let path = finish_rec(&id).unwrap();
        assert_eq!(path, dir.join("Recording 1.webm"));
        assert_eq!(std::fs::read(&path).unwrap(), b"abcdef");
        assert!(!dir.join("Recording 1.webm.part").exists());
        // Once finished, the id is gone.
        assert!(append_to(&id, b"x").is_err());
        assert!(finish_rec(&id).is_err());
        // The next one takes the next free number.
        let id = start_in(&dir, "webm").unwrap();
        append_to(&id, b"x").unwrap();
        assert_eq!(finish_rec(&id).unwrap(), dir.join("Recording 2.webm"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_at_once_get_different_names_and_a_taken_name_is_skipped() {
        let dir = temp("two");
        let a = start_in(&dir, "mp4").unwrap();
        let b = start_in(&dir, "mp4").unwrap();
        assert_ne!(a, b);
        append_to(&a, b"a").unwrap();
        append_to(&b, b"b").unwrap();
        // Someone puts a file where the first one is going.
        std::fs::write(dir.join("Recording 1.mp4"), b"theirs").unwrap();
        let pa = finish_rec(&a).unwrap();
        let pb = finish_rec(&b).unwrap();
        assert_eq!(std::fs::read(dir.join("Recording 1.mp4")).unwrap(), b"theirs");
        assert_eq!(pb, dir.join("Recording 2.mp4"));
        assert_eq!(pa, dir.join("Recording 3.mp4"));
        assert_eq!(std::fs::read(pa).unwrap(), b"a");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cancel_and_empty_leave_nothing_behind() {
        let dir = temp("cancel");
        let id = start_in(&dir, "webm").unwrap();
        append_to(&id, b"abc").unwrap();
        cancel_rec(&id);
        assert!(append_to(&id, b"x").is_err());
        let id = start_in(&dir, "webm").unwrap();
        assert_eq!(finish_rec(&id).unwrap_err(), "The recording is empty.");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn endings_and_ids_cannot_leave_the_folder() {
        assert_eq!(clean_ext("../../etc/pw"), "etcpw");
        assert_eq!(clean_ext("/.."), "webm");
        assert_eq!(clean_ext("averyverylongending"), "averyver");
        let dir = temp("safe");
        let id = start_in(&dir, "../x").unwrap();
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(dir.join("Recording 1.x.part").exists());
        // An id that was never given is refused, whatever it looks like.
        assert!(append_to("../../Recording 1.x.part", b"x").is_err());
        assert!(finish_rec("../Recording 1.x").is_err());
        cancel_rec(&id);
        let _ = std::fs::remove_dir_all(dir);
    }
}
