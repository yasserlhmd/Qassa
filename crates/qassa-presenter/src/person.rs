//! The people who agreed, on camera, that their lips may be moved: one
//! folder each in the app's data folder, with the consent take (the video
//! of them reading the sentence with its code), what was heard, and their
//! face's fingerprints. Nothing is sent anywhere; deleting a person deletes
//! the folder.

use crate::{PresenterError, PresenterResult};
use qassa_clone::profile::{valid_id, Consent};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: String,
    /// The name they gave.
    pub name: String,
    /// Seconds since 1970.
    pub created: u64,
    pub consent: Consent,
    /// What made the fingerprints ("sface", or "fake" in tests). Prints
    /// from another model are never compared.
    pub embedder: String,
    pub faces: Vec<Vec<f32>>,
    /// The consent take's file name in the folder.
    pub take: String,
}

pub const PERSON_FILE: &str = "person.json";

/// Consent for a presenter: what will be done with the face, who may do it
/// (`owner`, when that is someone else than the speaker), and the code.
pub fn sentence(lang: &str, speaker: &str, owner: Option<&str>, code: &str) -> String {
    let speaker = speaker.trim();
    let code = qassa_clone::consent::spaced(code);
    match (lang, owner.map(str::trim).filter(|o| !o.is_empty())) {
        ("ar", None) => format!("أنا {speaker}، وأوافق أن يحرّك قصّة شفايفي في فيديوهاتي لتطابق كلامًا جديدًا. رمزي هو {code}."),
        ("ar", Some(o)) => format!("أنا {speaker}، وأوافق أن يحرّك {o} شفايفي بقصّة في فيديوهاتي لتطابق كلامًا جديدًا. رمزي هو {code}."),
        (_, None) => format!("I am {speaker}, and I agree that Qassa may move my lips in my videos to match new words. My code is {code}."),
        (_, Some(o)) => format!("I am {speaker}, and I agree that {o} may use Qassa to move my lips in videos to match new words. My code is {code}."),
    }
}

#[derive(Clone, Debug)]
pub struct People {
    pub dir: PathBuf,
}

impl People {
    pub fn new(dir: impl Into<PathBuf>) -> People {
        People { dir: dir.into() }
    }

    pub fn new_id(&self, stamp: u128) -> String {
        let mut n = stamp;
        loop {
            let id = format!("p{n:x}");
            if !self.dir.join(&id).exists() {
                return id;
            }
            n += 1;
        }
    }

    pub fn folder(&self, id: &str) -> PresenterResult<PathBuf> {
        if !valid_id(id) {
            return Err(PresenterError::NoPerson);
        }
        Ok(self.dir.join(id))
    }

    /// Everyone here, oldest first.
    pub fn list(&self) -> Vec<Person> {
        let mut out: Vec<Person> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str().filter(|n| valid_id(n)).and_then(|n| self.load(n).ok()))
            .collect();
        out.sort_by(|a, b| a.created.cmp(&b.created).then(a.id.cmp(&b.id)));
        out
    }

    pub fn load(&self, id: &str) -> PresenterResult<Person> {
        let text = std::fs::read_to_string(self.folder(id)?.join(PERSON_FILE)).map_err(|_| PresenterError::NoPerson)?;
        let p: Person = serde_json::from_str(&text).map_err(|_| PresenterError::NoPerson)?;
        if p.id != id {
            return Err(PresenterError::NoPerson);
        }
        Ok(p)
    }

    /// Saves a person, moving the consent take into their folder.
    pub fn save(&self, person: &Person, take: &Path) -> PresenterResult<PathBuf> {
        let dir = self.folder(&person.id)?;
        std::fs::create_dir_all(&dir)?;
        let to = dir.join(&person.take);
        if std::fs::rename(take, &to).is_err() {
            std::fs::copy(take, &to)?;
            let _ = std::fs::remove_file(take);
        }
        let part = dir.join("person.json.part");
        std::fs::write(&part, serde_json::to_vec_pretty(person).map_err(|e| PresenterError::Model(e.to_string()))?)?;
        std::fs::rename(part, dir.join(PERSON_FILE))?;
        Ok(dir)
    }

    pub fn delete(&self, id: &str) -> PresenterResult<()> {
        let dir = self.folder(id)?;
        if !dir.join(PERSON_FILE).is_file() {
            return Err(PresenterError::NoPerson);
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str, created: u64) -> Person {
        Person {
            id: id.into(),
            name: "Sara".into(),
            created,
            consent: Consent {
                speaker: "Sara".into(),
                owner: None,
                code: "4719".into(),
                sentence: sentence("en", "Sara", None, "4719"),
                heard: "I am Sara".into(),
                at: created,
                language: "en".into(),
            },
            embedder: "fake".into(),
            faces: vec![vec![1.0, 0.0, 0.0]],
            take: "consent.webm".into(),
        }
    }

    #[test]
    fn the_sentence_says_what_happens_to_the_face() {
        use qassa_clone::consent::{check, must_hear, Use};
        let en = sentence("en", " Sara ", None, "4719");
        assert!(en.starts_with("I am Sara,") && en.contains("move my lips") && en.ends_with("4 7 1 9."));
        let ar = sentence("ar", "سارة", None, "3802");
        assert!(ar.contains("سارة") && ar.contains("شفايفي") && ar.contains("3 8 0 2"));
        // The voice check's code reading works on it unchanged, words that must be heard too.
        assert!(check(&en, &en, "4719", &must_hear("en", "Sara", None, Use::Lips)).ok());
        assert!(check(&ar, &ar, "3802", &must_hear("ar", "سارة", None, Use::Lips)).ok());
        // Someone else's face: the sentence names who may move the lips, and it must be heard.
        let other = sentence("en", "Sara", Some("Yaser"), "4719");
        assert!(other.contains("Yaser may use Qassa to move my lips"), "{other}");
        let must = must_hear("en", "Sara", Some("Yaser"), Use::Lips);
        assert!(check(&other, &other, "4719", &must).ok());
        assert!(!check(&other.replace("Yaser ", ""), &other, "4719", &must).ok());
        let ar_other = sentence("ar", "سارة", Some("ياسر"), "3802");
        assert!(ar_other.contains("ياسر") && check(&ar_other, &ar_other, "3802", &must_hear("ar", "سارة", Some("ياسر"), Use::Lips)).ok());
    }

    #[test]
    fn people_are_saved_listed_and_deleted_with_their_take() {
        let dir = std::env::temp_dir().join(format!("qassa-people-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let people = People::new(&dir);
        assert!(people.list().is_empty());
        std::fs::create_dir_all(&dir).unwrap();
        let take = dir.join("staged.webm");
        std::fs::write(&take, b"webm").unwrap();
        let id = people.new_id(10);
        assert_eq!(id, "pa");
        people.save(&person(&id, 5), &take).unwrap();
        assert!(!take.exists() && dir.join(&id).join("consent.webm").is_file());
        assert_eq!(people.list().len(), 1);
        assert_eq!(people.load(&id).unwrap().faces.len(), 1);
        assert_eq!(people.new_id(10), "pb");
        for bad in ["../x", "", "a/b"] {
            assert!(people.load(bad).is_err() && people.delete(bad).is_err());
        }
        people.delete(&id).unwrap();
        assert!(people.list().is_empty() && !dir.join(&id).exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
