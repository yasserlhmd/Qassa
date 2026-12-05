//! Make an ad, the parts that reach outside the window: reading the product
//! page the person pasted (only that link, from their computer) and reading
//! product photos with the optional model that sees.

use crate::{Shared, Snapshot};
use qassa_ads::{AdBrief, AdPlan, Angle, CheckContext, Hook, Issue, Lang, Placement, ProductCard, Question, Script, Shape, Variant};
use qassa_director::{PhotoFacts, ThinkError, Thinker};
use qassa_engine::Engine;
use qassa_timeline::{Asset, AssetKind, Clip, Marker, Op, Time, Title, TitleLook, TitleMotion, Track, TrackKind};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use tauri::{AppHandle, Emitter};

/// Pages bigger than this are cut: a product page's facts are near the top.
const PAGE_CAP: u64 = 5 << 20;

/// Sites whose videos and posts Qassa never fetches (their terms forbid it).
const PLATFORMS: &[&str] = &["youtube.com", "youtu.be", "tiktok.com", "instagram.com", "x.com", "twitter.com", "facebook.com", "fb.watch", "snapchat.com"];

/// Whether `url` is a web address Qassa may read for a product: http(s)
/// only, not a video platform, not this computer or its network.
pub fn may_fetch(url: &str) -> Result<String, String> {
    let url = url.trim();
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).ok_or("Paste a web address that starts with https://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").split(':').next().unwrap_or("").to_lowercase();
    if host.is_empty() || !host.contains('.') {
        return Err("That doesn't look like a web address.".into());
    }
    if PLATFORMS.iter().any(|p| host == *p || host.ends_with(&format!(".{p}"))) {
        return Err("Qassa doesn't read posts from video and social apps. Paste the shop's own product page, or a screenshot or the text instead.".into());
    }
    let private = host == "localhost"
        || host.ends_with(".local")
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.starts_with("169.254.")
        || (host.starts_with("172.") && host.split('.').nth(1).and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (16..32).contains(&n)));
    // Tests serve a shop page on this computer.
    if private && std::env::var_os("QASSA_ADS_LOCAL").is_none() {
        return Err("Qassa only reads pages on the internet.".into());
    }
    Ok(url.to_owned())
}

/// The product page's HTML: one request, 10 s, at most 5 MB, no crawling.
#[tauri::command(async)]
pub fn ads_fetch_page(url: String) -> Result<String, String> {
    let url = may_fetch(&url)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .max_redirects(5)
        .user_agent("Mozilla/5.0 (compatible; Qassa video editor)")
        .build()
        .into();
    let mut resp = agent.get(&url).header("Accept-Language", "ar,en;q=0.8").call().map_err(|e| match e {
        ureq::Error::StatusCode(code) => format!("The shop's site answered with an error ({code}). Paste a screenshot or the page text instead."),
        ureq::Error::Timeout(_) => "The shop's site took too long to answer. Paste a screenshot or the page text instead.".into(),
        e => format!("Could not open the page ({e}). Check the link, or paste a screenshot or the page text instead."),
    })?;
    let mut bytes = Vec::new();
    resp.body_mut().as_reader().take(PAGE_CAP).read_to_end(&mut bytes).map_err(|e| format!("The page stopped loading ({e})."))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SeeProgress {
    stage: &'static str,
    progress: f32,
}

/// Stops a photo reading (or its model download).
pub struct Seeing(pub std::sync::Arc<AtomicBool>);

/// What the photos show, with the model that sees (downloaded the first
/// time, progress as "ads-see-progress"). `QASSA_FAKE_SEE=1` answers at once.
#[tauri::command(async)]
pub fn ads_read_photos(app: AppHandle, seeing: tauri::State<Seeing>, photos: Vec<String>, arabic: bool) -> Result<PhotoFacts, String> {
    if photos.is_empty() {
        return Err("Add a photo of the product first.".into());
    }
    let photos: Vec<PathBuf> = photos.into_iter().take(5).map(PathBuf::from).collect();
    if let Some(f) = qassa_director::fake_see() {
        return Ok(f);
    }
    let running = seeing.0.clone();
    running.store(true, Ordering::SeqCst);
    let emit = |stage: &'static str, progress: f32| {
        let _ = app.emit("ads-see-progress", SeeProgress { stage, progress });
    };
    let result = crate::crash::guard(|| {
        let (thinker, projector) = vision_thinker(&app, &running, &emit).map_err(|e| e.to_string())?;
        thinker
            .see(&projector, &photos, arabic, &mut |p| {
                emit("see", p);
                running.load(Ordering::SeqCst)
            })
            .map_err(|e| match e {
                ThinkError::Cancelled => "Stopped.".to_owned(),
                e => format!("Could not read the photos: {e}. You can type what they show instead."),
            })
    });
    running.store(false, Ordering::SeqCst);
    result
}

#[tauri::command]
pub fn ads_stop_photos(seeing: tauri::State<Seeing>) {
    seeing.0.store(false, Ordering::SeqCst);
}

/// The model that sees and its projector, downloaded first if needed.
fn vision_thinker(app: &AppHandle, running: &AtomicBool, emit: &dyn Fn(&'static str, f32)) -> Result<(Thinker, PathBuf), ThinkError> {
    let helper = crate::shorts::helper().ok_or_else(|| ThinkError::Model("This build of Qassa has no AI helper.".into()))?;
    let dir = crate::captions::models_dir(app).ok_or_else(|| ThinkError::Model("No folder to keep the AI model in.".into()))?;
    let vision = crate::models::vision_model(app);
    for (i, part) in [&vision.model, &vision.projector].into_iter().enumerate() {
        if !part.is_ready_in(&dir) {
            let mut last = 0u64;
            qassa_director::download_model(part, part.url, &dir, &mut |done, total| {
                if done - last > total / 200 || done == total {
                    last = done;
                    // The model is most of the download; the projector the rest.
                    let share = done as f32 / total.max(1) as f32;
                    emit("download", if i == 0 { share * 0.85 } else { 0.85 + share * 0.15 });
                }
                running.load(Ordering::SeqCst)
            })?;
        }
    }
    Ok((Thinker::new(helper, vision.model.path_in(&dir)).with_gpu(crate::shorts::gpu_helper()), vision.projector.path_in(&dir)))
}

// ---- The wizard's steps (pure logic from qassa-ads) ----

/// Reads the HTML of a product page the app fetched.
#[tauri::command]
pub fn ads_read_page(html: String, url: Option<String>) -> ProductCard {
    qassa_ads::read_page(&html, url.as_deref())
}

/// Reads text the person pasted from a product page.
#[tauri::command]
pub fn ads_read_text(text: String) -> ProductCard {
    qassa_ads::read_text(&text)
}

/// At most five questions, only for what is still missing.
#[tauri::command]
pub fn ads_questions(card: ProductCard, brief: AdBrief, lang: Lang) -> Vec<Question> {
    qassa_ads::questions(&card, &brief, lang)
}

#[derive(Serialize)]
pub struct Answered {
    card: ProductCard,
    brief: AdBrief,
}

/// Puts one answer into the brief (or the card, for the name and price).
#[tauri::command]
pub fn ads_answer(mut card: ProductCard, mut brief: AdBrief, id: String, value: String) -> Answered {
    qassa_ads::answer(&mut brief, &mut card, &id, &value);
    Answered { card, brief }
}

/// Three angles with scripts, hooks and a shot list.
#[tauri::command]
pub fn ads_plan(card: ProductCard, brief: AdBrief, lang: Lang) -> AdPlan {
    qassa_ads::plan(&card, &brief, lang)
}

/// Five more hooks for an angle ("Another hook").
#[tauri::command]
pub fn ads_more_hooks(card: ProductCard, brief: AdBrief, angle: Angle, lang: Lang, seed: u64) -> Vec<Hook> {
    qassa_ads::more_hooks(&card, &brief, &angle, lang, seed)
}

/// The Ad check on one script and its hooks.
#[tauri::command]
pub fn ads_check(card: ProductCard, brief: AdBrief, script: Script, hooks: Vec<Hook>, ctx: CheckContext) -> Vec<Issue> {
    qassa_ads::check(&card, &brief, &script, &hooks, &ctx)
}

/// The files to export: every hook × length × shape.
#[tauri::command]
pub fn ads_variants(product: String, angle: Angle, hooks: Vec<Hook>, lengths: Vec<u32>, shapes: Vec<Shape>) -> Vec<Variant> {
    let hooks: Vec<&Hook> = hooks.iter().collect();
    qassa_ads::grid(&product, &angle, &hooks, &lengths, &shapes)
}

/// A caption for one platform.
#[tauri::command]
pub fn ads_caption(card: ProductCard, brief: AdBrief, platform: Placement, lang: Lang) -> String {
    qassa_ads::caption(&card, &brief, platform, lang)
}

/// One beat of the script, for the draft.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftBeat {
    /// The marker's note, such as "Hook".
    pub label: String,
    /// How long the beat runs in the script.
    pub seconds: f64,
    /// The clip filmed or dropped for it, if any.
    pub clip: Option<String>,
}

/// What goes on the timeline: the clips in beat order (or one take of the
/// whole script) and the hook as a title.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub beats: Vec<DraftBeat>,
    /// One recording of the whole script, used instead of the beats' clips.
    pub whole: Option<String>,
    /// The hook's words on screen.
    pub hook: String,
}

/// Shortest a photo stays on screen in the draft.
const MIN_PHOTO_SECONDS: f64 = 1.5;
/// How long the hook title shows.
const HOOK_SECONDS: f64 = 3.0;
pub const DRAFT_LABEL: &str = "Ad draft";

/// The edits that put a draft on the timeline. `assets` holds each file's
/// asset, read already (`None` when the beat has no clip), in beat order;
/// with a whole take it holds just that one.
pub fn draft_ops(engine: &mut Engine, draft: &Draft, assets: Vec<Option<Asset>>) -> Vec<Op> {
    let tl = engine.timeline().clone();
    let mut ops = Vec::new();
    let track = match tl.tracks.iter().find(|t| t.kind == TrackKind::Video) {
        Some(t) => t.id.clone(),
        None => {
            let id = engine.new_id("track");
            let mut t = Track::new(id.clone(), TrackKind::Video);
            t.name = "Video 1".into();
            ops.push(Op::AddTrack { index: 0, track: t });
            id
        }
    };
    let mut end = tl.tracks.iter().find(|t| t.id == track).map(Track::end).unwrap_or(Time::ZERO);
    let start = end;
    let mut markers = tl.markers.clone();
    let mut add_marker = |engine: &mut Engine, at: Time, label: &str| {
        let label: String = label.chars().take(200).collect();
        markers.push(Marker { id: engine.new_id("marker"), at, label });
    };
    let mut clip_ops = Vec::new();
    let mut put = |engine: &mut Engine, asset: Asset, seconds: f64, end: &mut Time| {
        let duration = if asset.kind == AssetKind::Image { Time::from_seconds(seconds.max(MIN_PHOTO_SECONDS)) } else { asset.duration };
        let clip = Clip::new(engine.new_id("clip"), asset.id.clone(), *end, Time::ZERO, duration);
        *end = *end + duration;
        ops.push(Op::AddAsset { asset });
        clip_ops.push(Op::InsertClip { track: track.clone(), clip });
    };
    let script_seconds: f64 = draft.beats.iter().map(|b| b.seconds.max(0.0)).sum();
    if draft.whole.is_some() {
        if let Some(Some(asset)) = assets.into_iter().next() {
            put(engine, asset, script_seconds, &mut end);
        }
        // Beat markers where the script says each beat starts, fitted to the take.
        let scale = if script_seconds > 0.0 { (end - start).as_seconds() / script_seconds } else { 0.0 };
        let mut at = 0.0;
        for b in &draft.beats {
            add_marker(engine, start + Time::from_seconds(at * scale), &b.label);
            at += b.seconds.max(0.0);
        }
    } else {
        let mut assets = assets.into_iter();
        for b in &draft.beats {
            add_marker(engine, end, &b.label);
            if let Some(Some(asset)) = assets.next() {
                put(engine, asset, b.seconds, &mut end);
            }
        }
    }
    // Assets first, then tracks, then the clips that need both.
    ops.sort_by_key(|op| match op {
        Op::AddAsset { .. } => 0,
        _ => 1,
    });
    ops.extend(clip_ops);
    markers.sort_by_key(|m| m.at);
    ops.push(Op::SetMarkers { markers });
    let hook: String = draft.hook.trim().chars().take(200).collect();
    if !hook.is_empty() {
        let mut titles = tl.titles.clone();
        titles.push(Title {
            id: engine.new_id("title"),
            text: hook,
            start,
            duration: Time::from_seconds(HOOK_SECONDS),
            look: TitleLook::Hook,
            motion: TitleMotion::Pop,
        });
        ops.push(Op::SetTitles { titles });
    }
    ops
}

/// Puts the ad on the open project's timeline as a draft, in one undo step.
#[tauri::command(async)]
pub(crate) fn ads_draft(engine: Shared, draft: Draft) -> Result<Snapshot, String> {
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let paths: Vec<Option<String>> = match &draft.whole {
        Some(w) => vec![Some(w.clone())],
        None => draft.beats.iter().map(|b| b.clip.clone()).collect(),
    };
    let mut assets = Vec::new();
    for path in paths {
        assets.push(match path {
            Some(p) => {
                let asset = qassa_media::asset_from_file(engine.new_id("asset"), &p).map_err(|e| format!("Could not open {p}: {e}"))?;
                if asset.kind == AssetKind::Audio {
                    return Err(format!("{p} has sound only. Pick a video or a photo for this part."));
                }
                Some(asset)
            }
            None => None,
        });
    }
    let ops = draft_ops(&mut engine, &draft, assets);
    engine.apply_ops(DRAFT_LABEL, ops).map_err(|e| e.to_string())?;
    Ok(crate::snapshot(&engine))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shop_pages_on_the_internet_are_read() {
        assert!(may_fetch("https://salla.sa/shop/p123").is_ok());
        assert!(may_fetch("http://example.com/item").is_ok());
        assert!(may_fetch("https://www.youtube.com/watch?v=x").is_err());
        assert!(may_fetch("https://vm.tiktok.com/abc").is_err());
        assert!(may_fetch("file:///etc/passwd").is_err());
        assert!(may_fetch("https://localhost:8080/").is_err());
        assert!(may_fetch("https://192.168.1.4/").is_err());
        assert!(may_fetch("https://user@172.20.0.1/").is_err());
        assert!(may_fetch("javascript:alert(1)").is_err());
    }

    fn asset(id: &str, kind: AssetKind, seconds: f64) -> Asset {
        Asset {
            id: id.into(),
            kind,
            path: format!("/videos/{id}.mp4"),
            duration: if kind == AssetKind::Image { Time::ZERO } else { Time::from_seconds(seconds) },
            width: 1080,
            height: 1920,
            has_audio: kind == AssetKind::Video,
            audio: Default::default(),
        }
    }

    fn beat(label: &str, seconds: f64, clip: bool) -> DraftBeat {
        DraftBeat { label: label.into(), seconds, clip: clip.then(|| format!("/videos/{label}.mp4")) }
    }

    #[test]
    fn the_draft_puts_clips_in_beat_order_with_the_hook_as_one_undo_step() {
        let mut engine = Engine::default();
        let draft =
            Draft { beats: vec![beat("Hook", 3.0, true), beat("Problem", 4.0, false), beat("Fix", 5.0, true)], whole: None, hook: "Stop scrolling".into() };
        let assets = vec![Some(asset("a1", AssetKind::Video, 2.0)), None, Some(asset("a2", AssetKind::Image, 0.0))];
        let ops = draft_ops(&mut engine, &draft, assets);
        engine.apply_ops(DRAFT_LABEL, ops).unwrap();
        let tl = engine.timeline();
        let clips = &tl.tracks[0].clips;
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[0].asset.0, "a1");
        assert_eq!(clips[1].asset.0, "a2");
        assert!((clips[1].start.as_seconds() - 2.0).abs() < 1e-6);
        // A photo stays for its beat's length.
        assert!((clips[1].duration.as_seconds() - 5.0).abs() < 1e-6);
        let labels: Vec<(&str, f64)> = tl.markers.iter().map(|m| (m.label.as_str(), (m.at.as_seconds() * 10.0).round() / 10.0)).collect();
        assert_eq!(labels, vec![("Hook", 0.0), ("Problem", 2.0), ("Fix", 2.0)]);
        assert_eq!(tl.titles.len(), 1);
        assert_eq!(tl.titles[0].text, "Stop scrolling");
        assert_eq!(tl.titles[0].motion, TitleMotion::Pop);
        assert_eq!(engine.editor().undo_label(), Some(DRAFT_LABEL));
        assert!(engine.undo());
        assert!(engine.timeline().tracks.is_empty() && engine.timeline().titles.is_empty() && engine.timeline().markers.is_empty());
    }

    #[test]
    fn one_take_gets_beat_markers_fitted_to_its_length() {
        let mut engine = Engine::default();
        let draft = Draft { beats: vec![beat("Hook", 5.0, false), beat("Cta", 5.0, false)], whole: Some("/videos/take.mp4".into()), hook: String::new() };
        let ops = draft_ops(&mut engine, &draft, vec![Some(asset("take", AssetKind::Video, 20.0))]);
        engine.apply_ops(DRAFT_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks[0].clips.len(), 1);
        let at: Vec<f64> = tl.markers.iter().map(|m| m.at.as_seconds().round()).collect();
        assert_eq!(at, vec![0.0, 10.0]);
        assert!(tl.titles.is_empty());
    }

    #[test]
    fn with_nothing_filmed_the_draft_is_the_hook_and_beat_markers() {
        let mut engine = Engine::default();
        let draft = Draft { beats: vec![beat("Hook", 3.0, false), beat("Cta", 3.0, false)], whole: None, hook: "Hi".into() };
        let ops = draft_ops(&mut engine, &draft, vec![None, None]);
        engine.apply_ops(DRAFT_LABEL, ops).unwrap();
        let tl = engine.timeline();
        assert_eq!(tl.tracks.len(), 1);
        assert!(tl.tracks[0].clips.is_empty());
        assert_eq!(tl.markers.len(), 2);
        assert_eq!(tl.titles.len(), 1);
    }
}
