//! Make an ad, the parts that reach outside the window: reading the product
//! page the person pasted (only that link, from their computer) and reading
//! product photos with the optional model that sees.

use qassa_director::{PhotoFacts, ThinkError, Thinker};
use serde::Serialize;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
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

#[cfg(test)]
mod tests {
    use super::may_fetch;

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
}
