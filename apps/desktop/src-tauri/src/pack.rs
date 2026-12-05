//! Post pack: after an export, one folder with everything needed to post:
//! the video(s), the cover, a caption for each platform, the hashtags and a
//! calendar reminder (.ics) for the time the creator chose.

use qassa_director::postkit::{quick_kit, PostKit};
use qassa_director::postpack::{caption, ics, youtube_title, Platform, Reminder, Zone};
use qassa_director::{outline, sentences};
use qassa_engine::Engine;
use qassa_timeline::TitleLook;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};

/// What the pack's window starts with.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackTexts {
    title: String,
    hashtags: Vec<String>,
    captions: Vec<PackCaption>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackCaption {
    platform: Platform,
    text: String,
}

/// The kit for the open video: from what is said when there are captions,
/// else from its hook title or its name.
fn kit_for(engine: &Engine) -> PostKit {
    let tl = engine.timeline();
    let hook = qassa_timeline::hooks::current_hook(tl).or_else(|| tl.titles.iter().find(|t| t.look == TitleLook::Hook)).map(|t| t.text.clone());
    let all = sentences(&tl.timed_words());
    if !all.is_empty() {
        let parts = outline(&all, tl.duration());
        return quick_kit(&all, &parts, hook.as_deref());
    }
    let name = engine.path().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let title = hook.unwrap_or(name);
    let hashtags = qassa_director::postkit::hashtag(&title).into_iter().collect();
    PostKit { title, description: String::new(), chapters: Vec::new(), hashtags, by: "rules".into() }
}

/// A caption per platform and the hashtags, to check before packing.
#[tauri::command]
pub fn post_pack_texts(app: AppHandle) -> PackTexts {
    let state = app.state::<Mutex<Engine>>();
    let engine = state.lock().unwrap_or_else(PoisonError::into_inner);
    let kit = kit_for(&engine);
    PackTexts {
        title: youtube_title(&kit),
        hashtags: kit.hashtags.clone(),
        captions: Platform::ALL.iter().map(|p| PackCaption { platform: *p, text: caption(&kit, *p) }).collect(),
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderPlan {
    /// When to post, seconds since 1970 (UTC).
    pub at: i64,
    #[serde(default)]
    pub minutes_before: u32,
    /// The computer's time zone ("Asia/Riyadh") and its offset then.
    #[serde(default)]
    pub tzid: Option<String>,
    #[serde(default)]
    pub offset_minutes: Option<i32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackPlan {
    /// Exported files to put in (videos, cover).
    pub files: Vec<String>,
    pub title: String,
    pub captions: Vec<PackCaption>,
    pub hashtags: Vec<String>,
    #[serde(default)]
    pub reminder: Option<ReminderPlan>,
    /// "ar" or "en": the language of the file names inside.
    #[serde(default)]
    pub lang: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackDone {
    folder: String,
    files: Vec<String>,
}

/// The names of the files inside, in the app's language.
struct Names {
    pack: &'static str,
    caption: &'static str,
    title: &'static str,
    hashtags: &'static str,
    reminder: &'static str,
    post: &'static str,
}

fn names(lang: &str) -> Names {
    if lang == "ar" {
        Names {
            pack: "حزمة النشر", caption: "تعليق", title: "عنوان يوتيوب", hashtags: "الوسوم", reminder: "تذكير النشر", post: "انشر"
        }
    } else {
        Names { pack: "post pack", caption: "Caption", title: "YouTube title", hashtags: "Hashtags", reminder: "Post reminder", post: "Post" }
    }
}

/// A folder name not taken yet: "name", "name 2"…
fn free_folder(parent: &Path, name: &str) -> PathBuf {
    let mut path = parent.join(name);
    let mut n = 2;
    while path.exists() {
        path = parent.join(format!("{name} {n}"));
        n += 1;
    }
    path
}

/// A link to the file when the disk allows it (no second copy of a big
/// video), else a copy.
fn put_file(from: &Path, dir: &Path) -> Result<PathBuf, String> {
    let name = from.file_name().ok_or("no file name")?;
    let to = dir.join(name);
    if std::fs::hard_link(from, &to).is_err() {
        std::fs::copy(from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    Ok(to)
}

/// Writes the pack next to the exported files. `now` is seconds since 1970.
pub fn make_pack(plan: &PackPlan, now: i64) -> Result<PackDone, String> {
    let first = plan.files.iter().map(PathBuf::from).find(|p| p.is_file()).ok_or("pack:noFiles")?;
    let parent = first.parent().ok_or("pack:noFiles")?;
    let n = names(&plan.lang);
    let stem = first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // "Talk (Hook A)" packs as "Talk".
    let stem = stem.split(" (").next().unwrap_or(&stem).trim().to_owned();
    let dir = free_folder(parent, &format!("{stem} – {}", n.pack));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for f in &plan.files {
        let p = PathBuf::from(f);
        if p.is_file() {
            files.push(put_file(&p, &dir)?.display().to_string());
        }
    }
    let mut write = |name: String, text: &str| -> Result<(), String> {
        let path = dir.join(name);
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
        files.push(path.display().to_string());
        Ok(())
    };
    for c in plan.captions.iter().filter(|c| !c.text.trim().is_empty()) {
        write(format!("{} – {}.txt", n.caption, c.platform.name()), c.text.trim())?;
    }
    if !plan.title.trim().is_empty() {
        write(format!("{}.txt", n.title), plan.title.trim())?;
    }
    let tags: Vec<String> =
        plan.hashtags.iter().map(|h| h.trim().trim_start_matches('#').to_owned()).filter(|h| !h.is_empty()).map(|h| format!("#{h}")).collect();
    if !tags.is_empty() {
        write(format!("{}.txt", n.hashtags), &tags.join(" "))?;
    }
    if let Some(r) = &plan.reminder {
        let zone = match (&r.tzid, r.offset_minutes) {
            (Some(tzid), Some(offset_minutes)) => Some(Zone { tzid: tzid.clone(), offset_minutes }),
            _ => None,
        };
        let title = if plan.title.trim().is_empty() { stem.clone() } else { plan.title.trim().to_owned() };
        let reminder =
            Reminder { title: format!("{}: {title}", n.post), description: dir.display().to_string(), at: r.at, minutes_before: r.minutes_before, zone };
        let uid = format!("post-{now}-{}@qassa.app", std::process::id());
        write(format!("{}.ics", n.reminder), &ics(&reminder, &uid, now))?;
    }
    Ok(PackDone { folder: dir.display().to_string(), files })
}

#[tauri::command(async)]
pub fn post_pack(plan: PackPlan) -> Result<PackDone, String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    make_pack(&plan, now)
}

// Coming up
/// "Remind me" for a moment on Home: when to remind and what to say.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MomentReminder {
    /// The moment's name, for the file name ("Eid al-Fitr").
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// When to remind, seconds since 1970 (UTC).
    pub at: i64,
    #[serde(default)]
    pub tzid: Option<String>,
    #[serde(default)]
    pub offset_minutes: Option<i32>,
}

/// Writes "<name>.ics" in `dir` (a newer reminder for the same moment
/// replaces the older one) and gives its path.
pub fn write_moment_reminder(dir: &Path, r: &MomentReminder, now: i64) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let clean: String = r.name.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let clean = clean.trim();
    let path = dir.join(format!("{}.ics", if clean.is_empty() { "Reminder" } else { clean }));
    let zone = match (&r.tzid, r.offset_minutes) {
        (Some(tzid), Some(offset_minutes)) => Some(Zone { tzid: tzid.clone(), offset_minutes }),
        _ => None,
    };
    let reminder = Reminder { title: r.title.clone(), description: r.description.clone(), at: r.at, minutes_before: 0, zone };
    let uid = format!("moment-{now}-{}@qassa.app", std::process::id());
    std::fs::write(&path, ics(&reminder, &uid, now)).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Saves the reminder in the videos folder, under "Reminders".
#[tauri::command(async)]
pub fn moment_reminder(app: AppHandle, reminder: MomentReminder) -> Result<String, String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let dir = crate::projects::projects_dir(&app)?.join("Reminders");
    write_moment_reminder(&dir, &reminder, now).map(|p| p.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pack_holds_the_videos_captions_hashtags_and_reminder() {
        let dir = std::env::temp_dir().join(format!("qassa-pack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("Talk (Hook A).mp4");
        let b = dir.join("Talk (Hook B).mp4");
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let plan = PackPlan {
            files: vec![a.display().to_string(), b.display().to_string(), "/missing.png".into()],
            title: "Three tips".into(),
            captions: vec![
                PackCaption { platform: Platform::TikTok, text: "Three tips #Tips".into() },
                PackCaption { platform: Platform::YouTube, text: "  ".into() },
            ],
            hashtags: vec!["Tips".into(), "#تصوير".into(), " ".into()],
            reminder: Some(ReminderPlan { at: 1_796_569_200, minutes_before: 15, tzid: Some("Asia/Riyadh".into()), offset_minutes: Some(180) }),
            lang: "en".into(),
        };
        let done = make_pack(&plan, 1_796_500_000).unwrap();
        let folder = PathBuf::from(&done.folder);
        assert_eq!(folder.file_name().unwrap(), "Talk – post pack");
        let mut inside: Vec<String> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        inside.sort();
        assert_eq!(inside, vec!["Caption – TikTok.txt", "Hashtags.txt", "Post reminder.ics", "Talk (Hook A).mp4", "Talk (Hook B).mp4", "YouTube title.txt"]);
        assert_eq!(std::fs::read_to_string(folder.join("Hashtags.txt")).unwrap(), "#Tips #تصوير");
        let cal = std::fs::read_to_string(folder.join("Post reminder.ics")).unwrap();
        assert!(cal.contains("DTSTART;TZID=Asia/Riyadh:20261206T180000\r\n"), "{cal}");
        assert!(cal.contains("SUMMARY:Post: Three tips\r\n"));
        // A second pack goes in a new folder.
        let again = make_pack(&PackPlan { reminder: None, lang: "ar".into(), ..plan }, 0).unwrap();
        assert!(again.folder.ends_with("Talk – حزمة النشر"), "{}", again.folder);
        assert!(!again.files.iter().any(|f| f.ends_with(".ics")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_moment_reminder_is_a_calendar_file_named_after_the_moment() {
        let dir = std::env::temp_dir().join(format!("qassa-moment-{}", std::process::id()));
        let r = MomentReminder {
            name: "Eid al-Fitr / 1451".into(),
            title: "Make a video for Eid al-Fitr".into(),
            description: "Eid al-Fitr is on 5 Feb (expected).".into(),
            at: 1_896_000_000,
            tzid: Some("Asia/Kuwait".into()),
            offset_minutes: Some(180),
        };
        let path = write_moment_reminder(&dir, &r, 1_895_000_000).unwrap();
        assert_eq!(path.file_name().unwrap(), "Eid al-Fitr   1451.ics");
        let cal = std::fs::read_to_string(&path).unwrap();
        assert!(cal.contains("SUMMARY:Make a video for Eid al-Fitr\r\n"), "{cal}");
        assert!(cal.contains("TZID:Asia/Kuwait\r\n"));
        assert!(cal.contains("TRIGGER:PT0S\r\n"));
        // Again for the same moment: the same file, not a second one.
        assert_eq!(write_moment_reminder(&dir, &MomentReminder { tzid: None, ..r }, 0).unwrap(), path);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_to_pack_is_an_error() {
        let plan =
            PackPlan { files: vec!["/nowhere.mp4".into()], title: String::new(), captions: vec![], hashtags: vec![], reminder: None, lang: String::new() };
        assert_eq!(make_pack(&plan, 0).err().as_deref(), Some("pack:noFiles"));
    }
}
