//! Voices kept on this computer: one folder per voice inside the app's data
//! folder, with what the voice maker needs, the consent recording and what
//! was heard in it. Nothing here is sent anywhere; deleting a voice deletes
//! its folder.

use crate::{CloneError, CloneResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The consent a voice was made with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Consent {
    /// Whose voice it is, as they said it.
    pub speaker: String,
    /// Who may use it, when it is someone else's voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    pub code: String,
    pub sentence: String,
    /// What the speech model heard.
    pub heard: String,
    /// Seconds since 1970.
    pub at: u64,
    pub language: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    /// The name shown ("Me", "Mona").
    pub name: String,
    /// The app owner's own voice (not another person's).
    pub own: bool,
    pub language: String,
    /// Seconds since 1970.
    pub created: u64,
    pub consent: Consent,
    /// The words said in the reference clip (`reference.wav`).
    pub ref_text: String,
    pub ref_seconds: f32,
    /// The voice maker that made it ("audar-flash", or "fake" in tests).
    pub engine: String,
    /// The reference clip as speech codes, for the voice maker.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub codes: Vec<u32>,
    /// The voice's tone, for changing a reading into this voice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tone: Vec<f32>,
}

/// The files in a voice's folder.
pub const PROFILE_FILE: &str = "profile.json";
pub const CONSENT_AUDIO: &str = "consent.wav";
pub const READING_AUDIO: &str = "reading.wav";
pub const REFERENCE_AUDIO: &str = "reference.wav";

/// Where the voices live.
#[derive(Clone, Debug)]
pub struct Store {
    pub dir: PathBuf,
}

/// Ids are made here, letters and digits only, so one can never name a
/// folder outside the store.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    /// A new id from `stamp` (the clock), not used yet.
    pub fn new_id(&self, stamp: u128) -> String {
        let mut n = stamp;
        loop {
            let id = format!("v{n:x}");
            if !self.dir.join(&id).exists() {
                return id;
            }
            n += 1;
        }
    }

    pub fn folder(&self, id: &str) -> CloneResult<PathBuf> {
        if !valid_id(id) {
            return Err(CloneError::NoProfile);
        }
        Ok(self.dir.join(id))
    }

    /// Every voice here, oldest first. Folders that can't be read are left out.
    pub fn list(&self) -> Vec<Profile> {
        let mut out: Vec<Profile> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str().filter(|n| valid_id(n)).and_then(|n| self.load(n).ok()))
            .collect();
        out.sort_by(|a, b| a.created.cmp(&b.created).then(a.id.cmp(&b.id)));
        out
    }

    pub fn load(&self, id: &str) -> CloneResult<Profile> {
        let text = std::fs::read_to_string(self.folder(id)?.join(PROFILE_FILE)).map_err(|_| CloneError::NoProfile)?;
        let p: Profile = serde_json::from_str(&text).map_err(|_| CloneError::NoProfile)?;
        if p.id != id {
            return Err(CloneError::NoProfile);
        }
        Ok(p)
    }

    /// Saves a voice, moving `files` (name in the folder, file now) into its folder.
    pub fn save(&self, profile: &Profile, files: &[(&str, &Path)]) -> CloneResult<PathBuf> {
        let dir = self.folder(&profile.id)?;
        std::fs::create_dir_all(&dir)?;
        for (name, from) in files {
            let to = dir.join(name);
            if std::fs::rename(from, &to).is_err() {
                std::fs::copy(from, &to)?;
                let _ = std::fs::remove_file(from);
            }
        }
        let part = dir.join("profile.json.part");
        std::fs::write(&part, serde_json::to_vec_pretty(profile).map_err(|e| CloneError::Model(e.to_string()))?)?;
        std::fs::rename(part, dir.join(PROFILE_FILE))?;
        Ok(dir)
    }

    /// Deletes a voice and everything recorded for it.
    pub fn delete(&self, id: &str) -> CloneResult<()> {
        let dir = self.folder(id)?;
        if !dir.join(PROFILE_FILE).is_file() {
            return Err(CloneError::NoProfile);
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qassa-clone-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    pub(crate) fn sample(id: &str, created: u64) -> Profile {
        Profile {
            id: id.into(),
            name: "Me".into(),
            own: true,
            language: "en".into(),
            created,
            consent: Consent {
                speaker: "Yaser".into(),
                owner: None,
                code: "4719".into(),
                sentence: "I am Yaser...".into(),
                heard: "I am Yaser".into(),
                at: created,
                language: "en".into(),
            },
            ref_text: "hello".into(),
            ref_seconds: 8.0,
            engine: "fake".into(),
            codes: vec![1, 2, 3],
            tone: vec![],
        }
    }

    #[test]
    fn voices_are_saved_listed_and_deleted_with_their_recordings() {
        let dir = temp("store");
        let store = Store::new(&dir);
        assert!(store.list().is_empty());
        std::fs::create_dir_all(&dir).unwrap();
        let rec = dir.join("staged.wav");
        std::fs::write(&rec, b"RIFF").unwrap();
        let id = store.new_id(255);
        assert_eq!(id, "vff");
        store.save(&sample(&id, 20), &[(CONSENT_AUDIO, &rec)]).unwrap();
        store.save(&sample("v1", 10), &[]).unwrap();
        assert!(!rec.exists(), "the recording moved into the voice's folder");
        assert!(dir.join(&id).join(CONSENT_AUDIO).is_file());
        let ids: Vec<String> = store.list().into_iter().map(|p| p.id).collect();
        assert_eq!(ids, vec!["v1", "vff"]);
        assert_eq!(store.new_id(255), "v100", "taken ids are skipped");
        store.delete(&id).unwrap();
        assert!(!dir.join(&id).exists());
        assert!(store.delete(&id).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ids_cannot_leave_the_folder() {
        let store = Store::new(temp("ids"));
        assert!(valid_id("v1a2"));
        for bad in ["", "../x", "a/b", "..", "v.1", &"a".repeat(41)] {
            assert!(!valid_id(bad), "{bad}");
            assert!(store.folder(bad).is_err());
            assert!(store.delete(bad).is_err());
        }
    }
}
