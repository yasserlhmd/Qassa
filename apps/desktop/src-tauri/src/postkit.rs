//! The post kit: a title, a description, YouTube chapters and hashtags for
//! the finished video, from what is said in it. Quick rules right away, or
//! written by the AI on this computer (or the person's own AI service).

use crate::shorts::{fake, local_thinker};
use qassa_director::postkit::{quick_kit, PostKit};
use qassa_director::{outline, sentences, Part, Sentence, ThinkError, Thinker};
use qassa_engine::Engine;
use qassa_timeline::TitleLook;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Packing(Arc<AtomicBool>);

/// The kit with its text ready to paste.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KitView {
    #[serde(flatten)]
    kit: PostKit,
    /// "0:00 Intro" lines.
    chapter_text: String,
    /// "#one #two".
    hashtag_text: String,
    /// Description, chapters and hashtags, ready to paste under the video.
    full_text: String,
}

impl From<PostKit> for KitView {
    fn from(kit: PostKit) -> Self {
        KitView { chapter_text: kit.chapter_lines(), hashtag_text: kit.hashtag_line(), full_text: kit.full_text(), kit }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "download" or "think".
    stage: &'static str,
    progress: f32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    kit: Option<KitView>,
    error: Option<String>,
    cancelled: bool,
}

struct Talk {
    sentences: Vec<Sentence>,
    parts: Vec<Part>,
    language: String,
    hook: Option<String>,
}

fn talk(app: &AppHandle) -> Result<Talk, String> {
    let engine = app.state::<Mutex<Engine>>();
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let tl = engine.timeline();
    let all = sentences(&tl.timed_words());
    if all.is_empty() {
        return Err("Qassa needs to hear the video first: add captions, then make the post kit.".into());
    }
    let mut langs: BTreeMap<&str, usize> = BTreeMap::new();
    for t in tl.transcripts.values() {
        *langs.entry(t.language.as_str()).or_default() += t.words.len();
    }
    let language = langs.into_iter().max_by_key(|(_, n)| *n).map(|(l, _)| l.to_owned()).unwrap_or_else(|| "en".into());
    let hook = tl.titles.iter().find(|t| matches!(t.look, TitleLook::Hook | TitleLook::Card)).map(|t| t.text.clone());
    let parts = outline(&all, tl.duration());
    Ok(Talk { sentences: all, parts, language, hook })
}

/// The post kit. With `smart` false it comes back right away, made by
/// rules. With `smart` true it is written in the background: progress comes
/// as "postkit-progress", the kit as "postkit-done", and this returns null.
#[tauri::command(async)]
pub fn post_kit(app: AppHandle, running: State<Packing>, smart: bool) -> Result<Option<KitView>, String> {
    let talk = talk(&app)?;
    let quick = quick_kit(&talk.sentences, &talk.parts, talk.hook.as_deref());
    if !smart {
        return Ok(Some(quick.into()));
    }
    if running.0.swap(true, Ordering::SeqCst) {
        return Err("Already writing the post kit.".into());
    }
    let flag = running.0.clone();
    std::thread::spawn(move || {
        let result = write(&app, &flag, &talk, quick);
        let stopped = !flag.swap(false, Ordering::SeqCst);
        let done = match result {
            Ok(kit) => Done { kit: Some(kit.into()), error: None, cancelled: false },
            Err(ThinkError::Cancelled) => Done { kit: None, error: None, cancelled: true },
            Err(_) if stopped => Done { kit: None, error: None, cancelled: true },
            Err(e) => Done { kit: None, error: Some(e.to_string()), cancelled: false },
        };
        let _ = app.emit("postkit-done", done);
    });
    Ok(None)
}

#[tauri::command]
pub fn cancel_post_kit(running: State<Packing>) {
    running.0.store(false, Ordering::SeqCst);
}

fn write(app: &AppHandle, running: &AtomicBool, talk: &Talk, quick: PostKit) -> Result<PostKit, ThinkError> {
    let emit = |stage, progress: f32| {
        let _ = app.emit("postkit-progress", Progress { stage, progress });
    };
    let thinker = if let Some(remote) = crate::models::own_service(app) {
        Thinker::remote(remote)
    } else if fake() {
        // QASSA_FAKE_THINK: the rules' kit, marked as written by the AI.
        emit("think", 1.0);
        return Ok(PostKit { title: format!("[ai] {}", quick.title), by: "ai".into(), ..quick });
    } else {
        local_thinker(app, running, &emit)?
    };
    emit("think", 0.0);
    thinker.post_kit(&talk.sentences, &talk.parts, &talk.language, talk.hook.as_deref(), &mut |p| {
        emit("think", p);
        running.load(Ordering::SeqCst)
    })
}
