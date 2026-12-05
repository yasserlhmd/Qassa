//! When something inside Qassa breaks (a panic), what happened is written to
//! a small log on this computer (never sent anywhere), and the work that
//! broke gives an error instead of leaving the app stuck.

use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static LOG: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The log is cut back to its newest half past this size.
const MOST: u64 = 256 * 1024;

/// What people see when a piece of work broke.
pub const BROKE: &str =
    "Something went wrong inside Qassa, so that step stopped. Your project is safe. Please try again; if it keeps happening, the details are in the crash log.";

/// Writes every panic to `<dir>/crash.log`, then lets the usual report run.
pub fn install(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.join("crash.log"));
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write(&report(info));
        previous(info);
    }));
}

fn report(info: &std::panic::PanicHookInfo<'_>) -> String {
    let what = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".into());
    let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let thread = std::thread::current().name().unwrap_or("worker").to_string();
    format!(
        "--- Qassa {} crash at unix time {since} in thread {thread}\n{what}\nat {at}\n{}\n",
        env!("CARGO_PKG_VERSION"),
        std::backtrace::Backtrace::force_capture()
    )
}

fn write(text: &str) {
    let Some(path) = LOG.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    if std::fs::metadata(&path).map(|m| m.len() > MOST).unwrap_or(false) {
        if let Ok(old) = std::fs::read(&path) {
            let keep = &old[old.len() / 2..];
            let _ = std::fs::write(&path, keep);
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all(text.as_bytes());
    }
}

/// Runs `work`; if it panics, gives [`BROKE`] as the error instead.
pub fn guard<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(BROKE.into()))
}

/// Where the crash log is, for the help screen.
#[tauri::command]
pub fn crash_log() -> Option<String> {
    LOG.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|p| p.exists()).map(|p| p.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_becomes_an_error_and_is_written_down() {
        let dir = std::env::temp_dir().join(format!("qassa-crash-{}", std::process::id()));
        install(&dir);
        let r: Result<(), String> = guard(|| panic!("boom in a test"));
        assert_eq!(r.unwrap_err(), BROKE);
        let log = std::fs::read_to_string(dir.join("crash.log")).unwrap();
        assert!(log.contains("boom in a test"));
        assert_eq!(guard(|| Ok(5)), Ok(5));
        let _ = std::fs::remove_dir_all(dir);
    }
}
