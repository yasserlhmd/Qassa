//! Test switches: `QASSA_FAKE_*` put stand-ins in place of the models, the
//! microphone and the camera, so the end-to-end tests run with no downloads
//! and no devices. Some of them skip the consent checks' real listening and
//! looking, so they work only in debug builds (the ones the tests run): in
//! the app people install, every switch is off whatever the environment says.
//!
//! The tests can also set a switch while the app runs ([`test_switch`]), to
//! try a refusal (another person's voice, a still face) in the same session.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

/// Switches set while the app runs, over the environment's.
static SET: Mutex<BTreeMap<String, Option<String>>> = Mutex::new(BTreeMap::new());

/// Only these names are switches.
const PREFIX: &str = "QASSA_FAKE_";

/// A switch's value, read as a debug build (`debug` true) or the installed
/// app (`debug` false) would: never anything in the installed app.
fn read(debug: bool, name: &str) -> Option<String> {
    if !debug || !name.starts_with(PREFIX) {
        return None;
    }
    if let Some(v) = SET.lock().unwrap_or_else(PoisonError::into_inner).get(name) {
        return v.clone();
    }
    std::env::var(name).ok()
}

/// The value of test switch `name` ("QASSA_FAKE_…"); always None in release builds.
pub fn var(name: &str) -> Option<String> {
    read(cfg!(debug_assertions), name)
}

/// Whether test switch `name` is "1"; always false in release builds.
pub fn on(name: &str) -> bool {
    var(name).as_deref() == Some("1")
}

/// Sets (or, with no value, clears back to unset) a test switch while the
/// app runs. Refused in release builds and for names that are not switches.
#[tauri::command]
pub fn test_switch(name: String, value: Option<String>) -> Result<(), String> {
    if !cfg!(debug_assertions) || !name.starts_with(PREFIX) {
        return Err("not available".into());
    }
    SET.lock().unwrap_or_else(PoisonError::into_inner).insert(name, value);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_are_off_in_the_installed_app_whatever_the_environment_says() {
        SET.lock().unwrap().insert("QASSA_FAKE_UNIT".into(), Some("1".into()));
        assert_eq!(read(true, "QASSA_FAKE_UNIT").as_deref(), Some("1"));
        assert_eq!(read(false, "QASSA_FAKE_UNIT"), None, "a release build never reads a switch");
        assert_eq!(read(true, "HOME"), None, "only QASSA_FAKE_ names are switches");
        // Set to nothing while running: off, even if the environment had it.
        SET.lock().unwrap().insert("QASSA_FAKE_UNIT".into(), None);
        assert_eq!(read(true, "QASSA_FAKE_UNIT"), None);
        assert!(test_switch("PATH".into(), Some("x".into())).is_err());
        assert!(!on("QASSA_FAKE_NEVER_SET"));
    }
}
