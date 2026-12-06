//! What only a phone's own side can do, through the small Android plugin in
//! gen/android/app/src/main/java/org/qassa/editor/PhonePlugin.kt:
//!
//! - asking for the microphone while the app runs (Android 6 and later need
//!   it on top of the manifest entry; the camera is asked by the scanner
//!   plugin and by the web view itself);
//! - putting each finished video in the phone's Movies › Qassa folder, where
//!   the gallery and the Files app show it and where it stays when Qassa is
//!   uninstalled. Projects stay in the app's own folder.
//!
//! On iOS and computers there is nothing to ask and nothing to copy: iOS asks
//! for the microphone itself, and its exports are in Files (On My iPhone ›
//! Qassa), computers' in My videos › Qassa.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

/// Where a finished video can be found, for the "Your video is ready" note.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    /// "Movies/Qassa/Trip.mp4" on Android 10 and later.
    pub place: Option<String>,
}

/// Videos the phone's gallery shows (the rest stay in Qassa's folder).
pub fn is_video_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".mp4") || lower.ends_with(".mov")
}

/// The first video among `files` that should go to the gallery.
pub fn first_video(files: &[String]) -> Option<&String> {
    files.iter().find(|f| is_video_file(f))
}

/// Whether the answer to Android's question allows `what`.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn granted(answer: &std::collections::HashMap<String, String>, what: &str) -> bool {
    answer.get(what).is_some_and(|s| s == "granted")
}

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use std::collections::HashMap;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::Manager;

    pub struct Phone<R: Runtime>(pub PluginHandle<R>);

    pub fn init<R: Runtime>() -> TauriPlugin<R> {
        Builder::new("qassa-phone")
            .setup(|app, api| {
                let handle = api.register_android_plugin("org.qassa.editor", "PhonePlugin")?;
                app.manage(Phone(handle));
                Ok(())
            })
            .build()
    }

    /// Asks Android (once; later it answers by itself). Blocks until the
    /// person answers: never call it on the app's main thread.
    pub fn allowed<R: Runtime>(app: &AppHandle<R>, what: &str) -> bool {
        let Some(phone) = app.try_state::<Phone<R>>() else { return true };
        match phone.0.run_mobile_plugin::<HashMap<String, String>>("requestPermissions", serde_json::json!({ "permissions": [what] })) {
            Ok(answer) => granted(&answer, what),
            Err(e) => {
                eprintln!("could not ask for {what}: {e}");
                false
            }
        }
    }

    pub fn keep<R: Runtime>(app: &AppHandle<R>, path: &str) -> Kept {
        #[derive(Deserialize)]
        struct Answer {
            saved: bool,
            place: Option<String>,
        }
        let Some(phone) = app.try_state::<Phone<R>>() else { return Kept::default() };
        match phone.0.run_mobile_plugin::<Answer>("keepVideo", serde_json::json!({ "path": path })) {
            Ok(a) if a.saved => Kept { place: a.place },
            Ok(_) => Kept::default(),
            Err(e) => {
                eprintln!("could not put {path} in Movies: {e}");
                Kept::default()
            }
        }
    }
}

#[cfg(target_os = "android")]
pub use android::init;

/// Whether the microphone may be used. On Android this asks while the app
/// runs, the first time; elsewhere the system takes care of it.
pub fn microphone_allowed<R: Runtime>(app: &AppHandle<R>) -> bool {
    #[cfg(target_os = "android")]
    return android::allowed(app, "microphone");
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        true
    }
}

/// After an export: the finished video goes in the phone's gallery too
/// (Movies › Qassa) and the note says where. Slow for a long video: call it
/// off the main thread, as the export threads do.
pub fn keep_export<R: Runtime>(app: &AppHandle<R>, files: &[String]) -> Kept {
    let Some(video) = first_video(files) else { return Kept::default() };
    #[cfg(target_os = "android")]
    {
        let mut kept = android::keep(app, video);
        // Every other video of the export goes there too (other sizes, the hook tries).
        for other in files.iter().filter(|f| is_video_file(f) && *f != video) {
            let more = android::keep(app, other);
            kept.place = kept.place.or(more.place);
        }
        kept
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, video);
        Kept::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_videos_go_to_the_gallery() {
        let files: Vec<String> = ["/q/Exports/Trip.srt", "/q/Exports/Trip.gif", "/q/Exports/Trip.MP4", "/q/Exports/Trip square.mp4"].map(String::from).to_vec();
        assert_eq!(first_video(&files).map(String::as_str), Some("/q/Exports/Trip.MP4"));
        assert!(is_video_file("a.mov"));
        assert!(!is_video_file("a.m4a"));
        assert_eq!(first_video(&["/q/a.png".to_string()]), None);
    }

    #[test]
    fn the_microphone_is_allowed_only_when_android_says_granted() {
        let answer = |s: &str| std::collections::HashMap::from([("microphone".to_string(), s.to_string())]);
        assert!(granted(&answer("granted"), "microphone"));
        assert!(!granted(&answer("denied"), "microphone"));
        assert!(!granted(&answer("prompt-with-rationale"), "microphone"));
        assert!(!granted(&answer("granted"), "camera"));
    }
}
