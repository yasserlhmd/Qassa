//! Series: a creator who makes episodes keeps a series once (its name,
//! opening, ending, look and caption style, and the next episode number)
//! and starts each new episode from Home with one click. Kept as
//! `series.json` in the app's data folder next to copies of the opening and
//! ending files, like the brand profiles, so sync can carry it later.

use crate::player::AudioPlayer;
use crate::{snapshot, Shared, Snapshot};
use qassa_engine::Engine;
use qassa_timeline::{episode_title, CaptionStyle, Episode, Look, Overlay, OverlayField, Time, Timeline, Title, TitleLook, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use tauri::{AppHandle, Manager, State};

/// An opening or ending: a video or picture file, or a card from the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Part {
    File { path: String },
    Card { item: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Series {
    pub id: String,
    pub name: String,
    /// "vertical", "landscape" or "square".
    pub format: String,
    pub intro: Option<Part>,
    pub outro: Option<Part>,
    pub look: Option<Look>,
    pub captions: Option<CaptionStyle>,
    /// The episodes' language, "en" or "ar": "Episode 3" or "الحلقة ٣".
    pub lang: String,
    /// The number the next episode gets.
    pub next: u32,
}

impl Default for Series {
    fn default() -> Series {
        Series {
            id: String::new(),
            name: String::new(),
            format: "vertical".into(),
            intro: None,
            outro: None,
            look: None,
            captions: None,
            lang: "en".into(),
            next: 1,
        }
    }
}

impl Series {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("series:noName".into());
        }
        crate::projects::settings_for(&self.format)?;
        if let Some(l) = &self.look {
            l.validate()?;
        }
        if let Some(c) = &self.captions {
            c.validate()?;
        }
        Ok(())
    }

    pub fn arabic(&self) -> bool {
        self.lang == "ar"
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SeriesList {
    pub list: Vec<Series>,
}

const MOST_SERIES: usize = 50;

impl SeriesList {
    fn load(dir: &Path) -> SeriesList {
        let mut s: SeriesList = std::fs::read_to_string(dir.join("series.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        s.list.retain(|x| !x.id.is_empty() && x.validate().is_ok());
        for x in &mut s.list {
            for part in [&mut x.intro, &mut x.outro].into_iter().flatten() {
                if let Part::File { path } = part {
                    *path = crate::brand::local_logo(dir, path);
                }
            }
            x.next = x.next.max(1);
        }
        s
    }

    fn save(&self, dir: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = dir.join("series.json.part");
        std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, dir.join("series.json"))).map_err(|e| format!("could not save the series: {e}"))
    }

    fn new_id(&self) -> String {
        (1..).map(|n| format!("s{n}")).find(|id| !self.list.iter().any(|x| &x.id == id)).unwrap_or_default()
    }

    /// Adds or replaces `s` (a new one when its id is empty or unknown); its id.
    fn put(&mut self, mut s: Series) -> Result<String, String> {
        s.validate()?;
        s.name = s.name.trim().chars().take(60).collect();
        s.next = s.next.max(1);
        match self.list.iter_mut().find(|x| !s.id.is_empty() && x.id == s.id) {
            Some(x) => {
                *x = s.clone();
                Ok(s.id)
            }
            None => {
                if self.list.len() >= MOST_SERIES {
                    return Err(format!("series:tooMany|{MOST_SERIES}"));
                }
                s.id = self.new_id();
                let id = s.id.clone();
                self.list.push(s);
                Ok(id)
            }
        }
    }

    /// After episode `number` is made, the next one is one more (never going back).
    fn made(&mut self, id: &str, number: u32) {
        if let Some(x) = self.list.iter_mut().find(|x| x.id == id) {
            x.next = x.next.max(number.saturating_add(1));
        }
    }
}

/// `QASSA_PROJECTS_DIR` (tests) keeps the series beside the test library.
fn series_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = match std::env::var_os("QASSA_PROJECTS_DIR") {
        Some(d) => PathBuf::from(d).join(".series"),
        None => app.path().app_config_dir().map_err(|e| e.to_string())?.join("series"),
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Copies an opening or ending file into the series folder (never over
/// another file, so a changed file is never mistaken for the old one),
/// unless it is there already.
fn keep_file(dir: &Path, path: &str) -> Result<String, String> {
    let path = crate::brand::local_logo(dir, path);
    let src = Path::new(&path);
    if src.parent() == Some(dir) {
        return Ok(path);
    }
    if !src.is_file() {
        return Err(format!("could not find {path}"));
    }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4").to_ascii_lowercase();
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "clip".into());
    // Its own name (shown on the timeline), numbered when taken.
    let dst = std::iter::once(dir.join(format!("{stem}.{ext}")))
        .chain((2..).map(|n| dir.join(format!("{stem} {n}.{ext}"))))
        .find(|p| !p.exists())
        .expect("some name is free");
    std::fs::copy(src, &dst).map_err(|e| format!("could not copy {path}: {e}"))?;
    Ok(dst.display().to_string())
}

#[tauri::command]
pub fn series_list(app: AppHandle) -> Result<SeriesList, String> {
    Ok(SeriesList::load(&series_dir(&app)?))
}

/// Saves a series (a new one when `id` is empty) and returns them all.
#[tauri::command(async)]
pub fn series_save(app: AppHandle, series: Series) -> Result<SeriesList, String> {
    let dir = series_dir(&app)?;
    let mut all = SeriesList::load(&dir);
    let mut series = series;
    for part in [&mut series.intro, &mut series.outro].into_iter().flatten() {
        if let Part::File { path } = part {
            *path = keep_file(&dir, path)?;
        }
    }
    all.put(series)?;
    all.save(&dir)?;
    Ok(all)
}

/// Deletes a series and the copies of its opening and ending files that
/// nothing else uses (another series, or a video already made from it).
#[tauri::command(async)]
pub fn series_delete(app: AppHandle, id: String) -> Result<SeriesList, String> {
    let dir = series_dir(&app)?;
    let mut all = SeriesList::load(&dir);
    let gone: Vec<Series> = all.list.iter().filter(|x| x.id == id).cloned().collect();
    all.list.retain(|x| x.id != id);
    all.save(&dir)?;
    let projects = crate::projects::projects_dir(&app).map(|d| project_texts(&d)).unwrap_or_default();
    for s in &gone {
        for f in unused_files(s, &all.list, &dir, &projects) {
            let _ = std::fs::remove_file(f);
        }
    }
    Ok(all)
}

/// The saved projects' text, to see which files they use.
fn project_texts(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|r| {
            r.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "qassa"))
                .filter_map(|p| std::fs::read_to_string(p).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// `gone`'s opening and ending copies (in the series folder `dir`) that no
/// series left in `rest` and no project text in `projects` mentions.
pub fn unused_files(gone: &Series, rest: &[Series], dir: &Path, projects: &[String]) -> Vec<PathBuf> {
    let file_of = |p: &Option<Part>| match p {
        Some(Part::File { path }) => Some(path.clone()),
        _ => None,
    };
    let kept: Vec<String> = rest.iter().flat_map(|s| [file_of(&s.intro), file_of(&s.outro)]).flatten().collect();
    [file_of(&gone.intro), file_of(&gone.outro)]
        .into_iter()
        .flatten()
        .filter(|path| Path::new(path).parent() == Some(dir))
        .filter(|path| !kept.contains(path))
        .filter(|path| {
            // As written in a project file (JSON escapes backslashes on Windows).
            let quoted = serde_json::to_string(path).unwrap_or_default();
            !projects.iter().any(|t| t.contains(quoted.as_str()))
        })
        .map(PathBuf::from)
        .collect()
}

/// The library card `item` as an overlay starting at `start`, its words in
/// `lang` (a field meant for the handle gets the brand's handle).
pub fn card_overlay(manifest: &serde_json::Value, item: &str, id: &str, start: Time, lang: &str, handle: &str) -> Result<Overlay, String> {
    let it = manifest["items"].as_array().and_then(|a| a.iter().find(|x| x["id"] == item)).ok_or("series:cardGone")?;
    let file = it["file"].as_str().filter(|f| qassa_timeline::is_library_path(f)).ok_or("series:cardDamaged")?;
    let secs = it["durationSec"].as_f64().unwrap_or(3.0).clamp(0.5, 15.0);
    let mut texts = std::collections::BTreeMap::new();
    let mut fields = Vec::new();
    for f in it["fields"].as_array().into_iter().flatten() {
        let Some(fid) = f["id"].as_str() else { continue };
        let default = f["default"][lang].as_str().filter(|s| !s.is_empty()).or(f["default"]["en"].as_str()).unwrap_or("");
        let from_handle = f["from"] == "brand.handle" && fid == "handle" && !handle.trim().is_empty();
        texts.insert(fid.to_owned(), if from_handle { handle.trim().to_owned() } else { default.to_owned() });
        fields.push(OverlayField {
            id: fid.to_owned(),
            max_lines: f["maxLines"].as_u64().unwrap_or(1).clamp(1, 9) as u8,
            w: f["box"]["w"].as_f64().unwrap_or(0.0) as f32,
            size: f["size"].as_f64().unwrap_or(0.0) as f32,
        });
    }
    Ok(Overlay {
        id: id.into(),
        item: item.to_owned(),
        file: file.to_owned(),
        x: 0.5,
        y: 0.5,
        size: 1.0,
        start,
        duration: Time::from_seconds(secs),
        texts,
        full: true,
        fixed_colours: it["theme"] == "fixed",
        fields,
        animate: None,
    })
}

/// The episode's file name: "Kitchen stories - Episode 3".
pub fn episode_name(series: &str, title: &str) -> String {
    match (series.trim(), title.trim()) {
        ("", t) => t.to_owned(),
        (s, "") => s.to_owned(),
        (s, t) => format!("{s} - {t}"),
    }
}

/// How long the episode title stays on screen.
const TITLE_SECONDS: i64 = 3;

/// The new episode's timeline: the opening first, the ending after it (or
/// as cards), the title once the opening is over, the look kept for the
/// clips to come. Slow (files are read), so no lock is held.
fn episode_timeline(app: &AppHandle, s: &Series, number: u32, title: &str) -> Result<Timeline, String> {
    let brand = crate::brand::saved(app);
    let handle = brand.as_ref().map(|b| b.handle.clone()).unwrap_or_default();
    let mut scratch = Engine::new(Timeline {
        settings: crate::projects::settings_for(&s.format)?,
        captions: s.captions.clone().unwrap_or_default(),
        brand,
        ..Timeline::default()
    });
    let mut files = Vec::new();
    for part in [&s.intro, &s.outro] {
        if let Some(Part::File { path }) = part {
            if !Path::new(path).is_file() {
                return Err(format!("series:missing|{path}"));
            }
            files.push(path.clone());
        }
    }
    let ids = if files.is_empty() { Vec::new() } else { scratch.import(&files).map_err(|e| e.to_string())? };
    let mut tl = scratch.timeline().clone();
    let clip_end = |id: &qassa_timeline::Id| tl.find_clip(id).map(|(t, c)| tl.tracks[t].clips[c].end());
    let mut ids = ids.into_iter();
    let intro_clip = matches!(s.intro, Some(Part::File { .. })).then(|| ids.next()).flatten();
    let outro_clip = matches!(s.outro, Some(Part::File { .. })).then(|| ids.next()).flatten();
    let mut intro_end = intro_clip.as_ref().and_then(clip_end).unwrap_or(Time::ZERO);
    let end = tl.duration();
    let manifest = || -> Result<serde_json::Value, String> {
        let text = qassa_engine::overlays::read_file("manifest.json").ok_or("series:noLibrary")?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    };
    let mut outro = outro_clip.clone();
    if let Some(Part::Card { item }) = &s.intro {
        let card = card_overlay(&manifest()?, item, "overlay-series-intro", Time::ZERO, &s.lang, &handle)?;
        intro_end = card.duration;
        tl.overlays.push(card);
    }
    if let Some(Part::Card { item }) = &s.outro {
        let mut card = card_overlay(&manifest()?, item, "overlay-series-outro", Time::ZERO, &s.lang, &handle)?;
        // Never over the opening: until clips are added it waits after it.
        card.start = Time((end.0 - card.duration.0).max(intro_end.0));
        outro = Some(card.id.clone());
        tl.overlays.push(card);
    }
    tl.overlays.sort_by_key(|o| o.start);
    if !title.trim().is_empty() {
        tl.titles.push(Title {
            id: "title-episode".into(),
            text: title.trim().chars().take(200).collect(),
            start: intro_end,
            duration: Time(TITLE_SECONDS * TICKS_PER_SECOND),
            look: TitleLook::Banner,
            motion: Default::default(),
            pin: Default::default(),
        });
    }
    tl.episode = Some(Episode { series: s.name.clone(), number, look: s.look.clone().filter(|l| !l.is_plain()), outro });
    Ok(tl)
}

/// Makes and opens a new episode of series `id`: number `number` (the
/// series' next number unless changed), with `title` on screen (empty for
/// "Episode N" in the series' language).
#[tauri::command(async)]
pub fn series_new_episode(app: AppHandle, engine: Shared, player: State<AudioPlayer>, id: String, number: u32, title: String) -> Result<Snapshot, String> {
    let dir = series_dir(&app)?;
    let mut all = SeriesList::load(&dir);
    let s = all.list.iter().find(|x| x.id == id).cloned().ok_or("series:gone")?;
    let number = number.max(1);
    let title = if title.trim().is_empty() { episode_title(number, s.arabic()) } else { title };
    let tl = episode_timeline(&app, &s, number, &title)?;
    let mut created = Engine::new(tl);
    let path = crate::projects::unused_path(&crate::projects::projects_dir(&app)?, &episode_name(&s.name, &title));
    created.save_as(path).map_err(|e| e.to_string())?;
    all.made(&id, number);
    all.save(&dir)?;
    player.stop();
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    *engine = created;
    Ok(snapshot(&engine))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("qassa-series-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn series_are_saved_numbered_and_never_count_back() {
        let dir = temp("list");
        let mut all = SeriesList::load(&dir);
        assert!(all.list.is_empty());
        assert!(all.put(Series::default()).is_err(), "a series needs a name");
        assert!(all.put(Series { name: "x".into(), format: "cinema".into(), ..Series::default() }).is_err());
        let id = all.put(Series { name: "  Kitchen  ".into(), ..Series::default() }).unwrap();
        assert_eq!(id, "s1");
        assert_eq!(all.list[0].name, "Kitchen");
        all.made("s1", 4);
        assert_eq!(all.list[0].next, 5);
        all.made("s1", 2);
        assert_eq!(all.list[0].next, 5, "an older episode remade does not count back");
        let again = all.put(Series { id: "s1".into(), name: "Kitchen 2".into(), next: 9, ..Series::default() }).unwrap();
        assert_eq!((again.as_str(), all.list.len(), all.list[0].next), ("s1", 1, 9));
        assert_eq!(all.put(Series { name: "Travel".into(), ..Series::default() }).unwrap(), "s2");
        all.save(&dir).unwrap();
        assert_eq!(SeriesList::load(&dir), all);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn opening_files_are_kept_in_the_series_folder() {
        let dir = temp("files");
        let outside = temp("outside").join("intro.mp4");
        std::fs::write(&outside, b"mp4").unwrap();
        let kept = keep_file(&dir, &outside.display().to_string()).unwrap();
        assert_eq!(Path::new(&kept), dir.join("intro.mp4"), "its own name");
        assert_eq!(keep_file(&dir, &kept).unwrap(), kept, "kept once");
        let other = temp("outside2").join("intro.mp4");
        std::fs::write(&other, b"new").unwrap();
        assert_eq!(Path::new(&keep_file(&dir, &other.display().to_string()).unwrap()), dir.join("intro 2.mp4"), "never over another");
        assert!(keep_file(&dir, "/nowhere/gone.mp4").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_card_becomes_a_full_frame_overlay_in_the_series_language() {
        let manifest = serde_json::json!({"items": [{
            "id": "intro-name-handle", "kind": "intro", "file": "intros/name-handle.json", "durationSec": 2.5,
            "fields": [
                {"id": "name", "default": {"en": "Your name", "ar": "اسمك"}},
                {"id": "handle", "default": {"en": "@you", "ar": "@you"}, "from": "brand.handle", "maxLines": 2, "box": {"w": 300.0}}
            ]
        }]});
        let o = card_overlay(&manifest, "intro-name-handle", "c1", Time::ZERO, "ar", "@yaser").unwrap();
        assert_eq!((o.full, o.size, o.duration), (true, 1.0, Time::from_seconds(2.5)));
        assert_eq!(o.texts["name"], "اسمك");
        assert_eq!(o.texts["handle"], "@yaser");
        assert_eq!((o.fields[1].max_lines, o.fields[1].w), (2, 300.0));
        let plain = card_overlay(&manifest, "intro-name-handle", "c1", Time::ZERO, "en", "").unwrap();
        assert_eq!(plain.texts["handle"], "@you");
        assert!(card_overlay(&manifest, "gone", "c1", Time::ZERO, "en", "").is_err());
    }

    #[test]
    fn episode_names_join_the_series_and_title() {
        assert_eq!(episode_name("Kitchen", "Episode 3"), "Kitchen - Episode 3");
        assert_eq!(episode_name(" ", "الحلقة ٣"), "الحلقة ٣");
        assert_eq!(episode_name("Kitchen", ""), "Kitchen");
    }

    #[test]
    fn a_series_reads_back_with_its_parts() {
        let s = Series {
            name: "K".into(),
            intro: Some(Part::Card { item: "intro-logo-reveal".into() }),
            outro: Some(Part::File { path: "/a/b.mp4".into() }),
            lang: "ar".into(),
            ..Series::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#""kind":"card""#), "{json}");
        assert_eq!(serde_json::from_str::<Series>(&json).unwrap(), s);
        assert!(s.arabic());
    }

    #[test]
    fn deleting_a_series_removes_only_files_nothing_else_uses() {
        let dir = std::env::temp_dir().join(format!("qassa-series-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |n: &str| dir.join(n).display().to_string();
        let gone = Series {
            id: "s1".into(),
            name: "Tips".into(),
            intro: Some(Part::File { path: file("intro.mp4") }),
            outro: Some(Part::File { path: file("outro.mp4") }),
            ..Series::default()
        };
        // Nothing else uses them: both go.
        assert_eq!(unused_files(&gone, &[], &dir, &[]), vec![dir.join("intro.mp4"), dir.join("outro.mp4")]);
        // Another series shares the opening; a made episode uses the ending.
        let other = Series { id: "s2".into(), name: "More".into(), intro: Some(Part::File { path: file("intro.mp4") }), ..Series::default() };
        let episode = format!("{{\"assets\":{{\"a1\":{{\"path\":{}}}}}}}", serde_json::to_string(&file("outro.mp4")).unwrap());
        assert!(unused_files(&gone, &[other], &dir, &[episode]).is_empty());
        // A file outside the series folder (never copied) is never removed; cards have no file.
        let outside = Series { intro: Some(Part::File { path: "/videos/mine.mp4".into() }), outro: Some(Part::Card { item: "card-1".into() }), ..gone.clone() };
        assert!(unused_files(&outside, &[], &dir, &[]).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
