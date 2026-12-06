//! What "Your voice" and "Your presenter" share when a person gives their
//! consent: how long it lasts, the code, names, hearing it, and tidying the
//! recordings a consent leaves behind.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use tauri::AppHandle;

/// A consent counts for the recording that follows it for this long.
pub const CONSENT_LASTS: Duration = Duration::from_secs(30 * 60);

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A new code to say, different each time.
pub fn new_code() -> String {
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    qassa_clone::consent::new_code(seed)
}

/// A name as typed: trimmed, at most 40 letters; None when empty.
pub fn name(s: &str) -> Option<String> {
    let n: String = s.trim().chars().take(40).collect();
    let n = n.trim().to_owned();
    (!n.is_empty()).then_some(n)
}

/// The consent as heard: Whisper's words, or in tests (`QASSA_FAKE_SPEECH`)
/// the sentence as asked, or `QASSA_FAKE_HEARD` when set (a wrong code).
pub fn hear(app: &AppHandle, pcm: &[f32], sentence: &str, lang: &str, running: &AtomicBool) -> Result<String, String> {
    if crate::captions::fake() {
        return Ok(crate::testing::var("QASSA_FAKE_HEARD").unwrap_or_else(|| sentence.to_owned()));
    }
    Ok(crate::myvoice::listen(app, pcm, lang, running)?.iter().map(|w| w.text.trim()).collect::<Vec<_>>().join(" "))
}

/// Files a consent or a job may leave behind when Qassa stopped in the
/// middle (a crash, a closed window): staged voice recordings in the voices
/// folder, camera takes and job files of the presenter. Kept recordings
/// live elsewhere (voices/profiles, presenter/people) and are not touched.
pub fn leftovers(voices: &Path, presenter: &Path) -> Vec<std::path::PathBuf> {
    const STAGED: [&str; 4] = ["consent-", "reading-", "reference-", "word-"];
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(voices) {
        for e in rd.flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().into_owned();
            if p.is_file() && n.ends_with(".wav") && STAGED.iter().any(|s| n.starts_with(s)) {
                out.push(p);
            }
        }
    }
    for sub in ["takes", "work"] {
        if let Ok(rd) = std::fs::read_dir(presenter.join(sub)) {
            out.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_file()));
        }
    }
    out.sort();
    out
}

/// Removes [`leftovers`]; run once when Qassa starts, before anything records.
pub fn sweep(app: &AppHandle) {
    let (Ok(voices), Ok(presenter)) = (crate::basics::made_dir(app, "voices"), crate::basics::made_dir(app, "presenter")) else { return };
    for f in leftovers(&voices, &presenter) {
        let _ = std::fs::remove_file(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_kept_short() {
        assert_eq!(name("  Sara  ").as_deref(), Some("Sara"));
        assert_eq!(name("   "), None);
        assert_eq!(name(&"x".repeat(60)).map(|n| n.chars().count()), Some(40));
    }

    #[test]
    fn only_what_a_stopped_consent_or_job_left_behind_is_swept() {
        let root = std::env::temp_dir().join(format!("qassa-sweep-{}", std::process::id()));
        let (voices, presenter) = (root.join("voices"), root.join("presenter"));
        for d in [voices.join("profiles/v1"), presenter.join("takes"), presenter.join("work"), presenter.join("people/p1")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let files = [
            voices.join("consent-1.wav"),
            voices.join("reading-v2.wav"),
            voices.join("reference-v2.wav"),
            voices.join("word-3.wav"),
            voices.join("settings.json"),
            voices.join("profiles/v1/consent.wav"),
            presenter.join("takes/Recording 1.webm.part"),
            presenter.join("work/words-4.wav"),
            presenter.join("people/p1/consent.webm"),
        ];
        for f in &files {
            std::fs::write(f, b"x").unwrap();
        }
        let found = leftovers(&voices, &presenter);
        assert_eq!(found.len(), 6, "{found:?}");
        assert!(!found.iter().any(|f| f.ends_with("settings.json") || f.starts_with(voices.join("profiles")) || f.starts_with(presenter.join("people"))));
        let _ = std::fs::remove_dir_all(root);
    }
}
