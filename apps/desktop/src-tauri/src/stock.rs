//! Free stock: pictures and clips that are free to use, found online for
//! scenes and B-roll. Off until the person turns it on in Settings; while
//! off, nothing here touches the network.
//!
//! Openverse and Wikimedia Commons need no key. Pexels and Pixabay are used
//! only with the person's own key, kept like the AI service's key. Only
//! licences that allow use in a video are kept (CC0, CC BY, CC BY-SA, the
//! Pexels and Pixabay licences); each item keeps where it came from, who
//! made it and its licence, so the ready-to-post check can list credits.
//! Video sites (YouTube, TikTok, Instagram, X) and film or TV clips are
//! never searched.

use crate::scenes::{fade, hex};
use qassa_timeline::Credit;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{ipc::Response, AppHandle, Manager};

fn code(c: &str) -> String {
    format!("stock:{c}")
}

/// Searching and downloading stand in with drawn pictures (no network) in
/// the tests.
fn fake() -> bool {
    crate::testing::on("QASSA_FAKE_STOCK")
}

const PEXELS_KEY: &str = "pexels-key";
const PIXABAY_KEY: &str = "pixabay-key";
/// Results asked of each site.
const PER_SITE: usize = 12;
const PICTURE_CAP: u64 = 25 << 20;
const VIDEO_CAP: u64 = 120 << 20;
const PREVIEW_CAP: u64 = 2 << 20;
const PEXELS_LICENCE: &str = "https://www.pexels.com/license/";
const PIXABAY_LICENCE: &str = "https://pixabay.com/service/license-summary/";
/// Results kept for previews and downloads, at most.
const FOUND_MOST: usize = 600;

// ---- Settings ----

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    #[serde(default)]
    on: bool,
}

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    match std::env::var_os("QASSA_PROJECTS_DIR") {
        Some(d) => Some(PathBuf::from(d).join(".stock.json")),
        None => Some(app.path().app_config_dir().ok()?.join("stock.json")),
    }
}

fn settings(app: &AppHandle) -> Settings {
    settings_path(app).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Whether free stock is turned on.
pub fn is_on(app: &AppHandle) -> bool {
    settings(app).on
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockState {
    pub on: bool,
    /// The person's own Pexels key is saved.
    pub pexels: bool,
    pub pixabay: bool,
}

fn state(app: &AppHandle) -> StockState {
    StockState { on: is_on(app), pexels: crate::models::named_key(PEXELS_KEY).is_some(), pixabay: crate::models::named_key(PIXABAY_KEY).is_some() }
}

#[tauri::command]
pub fn stock_state(app: AppHandle) -> StockState {
    state(&app)
}

/// Turns free stock on or off.
#[tauri::command]
pub fn stock_set(app: AppHandle, on: bool) -> Result<StockState, String> {
    let path = settings_path(&app).ok_or_else(|| code("save"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|_| code("save"))?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&Settings { on }).unwrap_or_default()).map_err(|_| code("save"))?;
    Ok(state(&app))
}

/// Saves the person's own key for "pexels" or "pixabay" (empty forgets it).
#[tauri::command]
pub fn stock_set_key(app: AppHandle, site: String, key: String) -> Result<StockState, String> {
    let user = match site.as_str() {
        "pexels" => PEXELS_KEY,
        "pixabay" => PIXABAY_KEY,
        _ => return Err(code("site")),
    };
    let key = key.trim();
    crate::models::set_named_key(user, (!key.is_empty()).then_some(key)).map_err(|_| code("save"))?;
    Ok(state(&app))
}

// ---- Items ----

/// One picture or clip found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StockItem {
    /// "openverse:<id>", "commons:<id>", "pexels:<id>", "pixabay:<id>".
    pub id: String,
    /// "photo" or "video".
    pub kind: String,
    /// A small picture to show while choosing.
    pub thumb: String,
    /// The file itself.
    pub file: String,
    pub width: u32,
    pub height: u32,
    /// A clip's length in seconds (0 for pictures).
    #[serde(default)]
    pub seconds: f64,
    pub credit: Credit,
}

/// The short name of a Creative Commons licence Qassa may use ("CC BY-SA
/// 4.0"), from a site's code ("by-sa" with "4.0", "cc-by-sa-4.0", "CC0");
/// None for any other licence (non-commercial, no-derivatives, unknown).
pub fn cc_licence(code: &str, version: &str) -> Option<String> {
    let c = code.trim().to_ascii_lowercase().replace(['_', ' '], "-");
    let c = c.trim_start_matches("cc-");
    let (kind, rest) = if let Some(r) = c.strip_prefix("by-sa") {
        ("CC BY-SA", r)
    } else if let Some(r) = c.strip_prefix("by") {
        if r.starts_with("-nc") || r.starts_with("-nd") {
            return None;
        }
        ("CC BY", r)
    } else if c.starts_with("cc0") || c == "zero" || c.starts_with("cc-zero") {
        return Some("CC0".into());
    } else {
        return None;
    };
    let v = rest.trim_start_matches('-');
    let v = if v.is_empty() { version.trim() } else { v };
    if !v.is_empty() && !v.chars().all(|ch| ch.is_ascii_digit() || ch == '.') {
        return None;
    }
    Some(if v.is_empty() { kind.to_string() } else { format!("{kind} {v}") })
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_owned()
}

fn n(v: &Value, k: &str) -> u32 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0) as u32
}

/// Text without its HTML tags (Commons gives the author as a link).
pub fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#039;", "'").replace("&nbsp;", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn https(u: &str) -> bool {
    u.starts_with("https://")
}

/// Openverse's image search answer.
pub fn parse_openverse(body: &Value) -> Vec<StockItem> {
    let results = body.get("results").and_then(Value::as_array).cloned().unwrap_or_default();
    results
        .iter()
        .filter_map(|r| {
            let licence = cc_licence(&s(r, "license"), &s(r, "license_version"))?;
            let (file, page) = (s(r, "url"), s(r, "foreign_landing_url"));
            if !https(&file) {
                return None;
            }
            let thumb = Some(s(r, "thumbnail")).filter(|t| https(t)).unwrap_or_else(|| file.clone());
            let licence_url = Some(s(r, "license_url")).filter(|u| https(u)).or_else(|| Credit::cc_url(&licence)).unwrap_or_default();
            Some(StockItem {
                id: format!("openverse:{}", s(r, "id")),
                kind: "photo".into(),
                thumb,
                file,
                width: n(r, "width"),
                height: n(r, "height"),
                seconds: 0.0,
                credit: Credit {
                    source_url: if page.is_empty() { s(r, "detail_url") } else { page },
                    author: s(r, "creator"),
                    licence,
                    site: "Openverse".into(),
                    title: s(r, "title"),
                    licence_url,
                },
            })
        })
        .collect()
}

/// Wikimedia Commons' search answer (generator=search, prop=imageinfo).
pub fn parse_commons(body: &Value) -> Vec<StockItem> {
    let Some(pages) = body.pointer("/query/pages").and_then(Value::as_object) else { return Vec::new() };
    let mut pages: Vec<&Value> = pages.values().collect();
    pages.sort_by_key(|p| p.get("index").and_then(Value::as_i64).unwrap_or(i64::MAX));
    pages
        .iter()
        .filter_map(|p| {
            let info = p.pointer("/imageinfo/0")?;
            let meta = info.get("extmetadata")?;
            let field = |k: &str| meta.pointer(&format!("/{k}/value")).and_then(Value::as_str).unwrap_or_default().to_owned();
            let licence = cc_licence(&field("License"), "")?;
            let mime = s(info, "mime");
            if !mime.starts_with("image/") || mime.contains("svg") {
                return None;
            }
            let file = Some(s(info, "thumburl")).filter(|u| https(u)).unwrap_or_else(|| s(info, "url"));
            if !https(&file) {
                return None;
            }
            let title = s(p, "title").trim_start_matches("File:").to_owned();
            // The credit the file asks for when it gives one, else its maker,
            // else its source unless that is only "own work".
            let source = plain(&field("Credit"));
            let author = [plain(&field("Attribution")), plain(&field("Artist"))].into_iter().find(|a| !a.is_empty()).unwrap_or_else(|| {
                if source.to_lowercase().contains("own work") {
                    String::new()
                } else {
                    source
                }
            });
            let licence_url = Some(field("LicenseUrl"))
                .map(|u| if u.starts_with("//") { format!("https:{u}") } else { u })
                .filter(|u| https(u))
                .or_else(|| Credit::cc_url(&licence))
                .unwrap_or_default();
            Some(StockItem {
                id: format!("commons:{}", p.get("pageid").and_then(Value::as_u64).unwrap_or(0)),
                kind: "photo".into(),
                thumb: file.clone(),
                file,
                width: n(info, "thumbwidth").max(n(info, "width").min(1600)),
                height: n(info, "thumbheight").max(1),
                seconds: 0.0,
                credit: Credit { source_url: s(info, "descriptionurl"), author, licence, site: "Wikimedia Commons".into(), title, licence_url },
            })
        })
        .collect()
}

/// Pexels' photo or video search answer.
pub fn parse_pexels(body: &Value, video: bool) -> Vec<StockItem> {
    let key = if video { "videos" } else { "photos" };
    let list = body.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    list.iter()
        .filter_map(|r| {
            let id = r.get("id").and_then(Value::as_u64)?;
            let page = s(r, "url");
            if video {
                let files = r.get("video_files").and_then(Value::as_array)?;
                // The largest file no wider than full HD, in MP4.
                let best = files
                    .iter()
                    .filter(|f| s(f, "file_type") == "video/mp4" && n(f, "width").max(n(f, "height")) <= 1920 && https(&s(f, "link")))
                    .max_by_key(|f| n(f, "width") * n(f, "height"))?;
                let author = r.pointer("/user/name").and_then(Value::as_str).unwrap_or_default().trim().to_owned();
                Some(StockItem {
                    id: format!("pexels:v{id}"),
                    kind: "video".into(),
                    thumb: s(r, "image"),
                    file: s(best, "link"),
                    width: n(best, "width"),
                    height: n(best, "height"),
                    seconds: r.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
                    credit: Credit {
                        source_url: page,
                        author,
                        licence: "Pexels License".into(),
                        site: "Pexels".into(),
                        title: String::new(),
                        licence_url: PEXELS_LICENCE.into(),
                    },
                })
            } else {
                let src = r.get("src")?;
                let file = Some(s(src, "large2x")).filter(|u| https(u)).unwrap_or_else(|| s(src, "original"));
                if !https(&file) {
                    return None;
                }
                Some(StockItem {
                    id: format!("pexels:{id}"),
                    kind: "photo".into(),
                    thumb: s(src, "medium"),
                    file,
                    width: n(r, "width"),
                    height: n(r, "height"),
                    seconds: 0.0,
                    credit: Credit {
                        source_url: page,
                        author: s(r, "photographer"),
                        licence: "Pexels License".into(),
                        site: "Pexels".into(),
                        title: s(r, "alt"),
                        licence_url: PEXELS_LICENCE.into(),
                    },
                })
            }
        })
        .collect()
}

/// Pixabay's image or video search answer.
pub fn parse_pixabay(body: &Value, video: bool) -> Vec<StockItem> {
    let list = body.get("hits").and_then(Value::as_array).cloned().unwrap_or_default();
    list.iter()
        .filter_map(|r| {
            let id = r.get("id").and_then(Value::as_u64)?;
            let credit = Credit {
                source_url: s(r, "pageURL"),
                author: s(r, "user"),
                licence: "Pixabay Content License".into(),
                site: "Pixabay".into(),
                title: s(r, "tags"),
                licence_url: PIXABAY_LICENCE.into(),
            };
            if video {
                let v = r.pointer("/videos/medium").or_else(|| r.pointer("/videos/small"))?;
                let file = s(v, "url");
                if !https(&file) {
                    return None;
                }
                Some(StockItem {
                    id: format!("pixabay:v{id}"),
                    kind: "video".into(),
                    thumb: s(v, "thumbnail"),
                    file,
                    width: n(v, "width"),
                    height: n(v, "height"),
                    seconds: r.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
                    credit,
                })
            } else {
                let file = s(r, "largeImageURL");
                if !https(&file) {
                    return None;
                }
                Some(StockItem {
                    id: format!("pixabay:{id}"),
                    kind: "photo".into(),
                    thumb: s(r, "webformatURL"),
                    file,
                    width: n(r, "imageWidth"),
                    height: n(r, "imageHeight"),
                    seconds: 0.0,
                    credit,
                })
            }
        })
        .collect()
}

/// Results from several sites, taken in turn, so no one site fills the list.
pub fn interleave(lists: Vec<Vec<StockItem>>, most: usize) -> Vec<StockItem> {
    let mut out = Vec::new();
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    for i in 0..longest {
        for l in &lists {
            if let Some(it) = l.get(i) {
                if out.len() < most && !out.iter().any(|o: &StockItem| o.id == it.id) {
                    out.push(it.clone());
                }
            }
        }
    }
    out
}

// ---- The network ----

fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .tls_config(qassa_net::tls_config())
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .timeout_per_call(Some(Duration::from_secs(5 * 60)))
        .user_agent(concat!("Qassa/", env!("CARGO_PKG_VERSION"), " (video editor)"))
        .build();
    // Never this computer's network, even through a redirect.
    ureq::Agent::with_parts(config, ureq::unversioned::transport::DefaultConnector::new(), crate::ads::PublicOnly::default())
}

fn open(agent: &ureq::Agent, url: &str, auth: Option<&str>) -> Result<ureq::http::Response<ureq::Body>, String> {
    if !https(url) {
        return Err(code("address"));
    }
    let mut req = agent.get(url);
    if let Some(a) = auth {
        req = req.header("Authorization", a);
    }
    req.call().map_err(|e| match e {
        ureq::Error::StatusCode(401 | 403) => code("key"),
        ureq::Error::StatusCode(429) => code("busy"),
        _ => code("network"),
    })
}

fn get(agent: &ureq::Agent, url: &str, auth: Option<&str>, cap: u64) -> Result<Vec<u8>, String> {
    let mut resp = open(agent, url, auth)?;
    let mut bytes = Vec::new();
    resp.body_mut().with_config().limit(cap).reader().take(cap).read_to_end(&mut bytes).map_err(|_| code("network"))?;
    Ok(bytes)
}

/// Copies `from` into `to` as it arrives, never more than `cap` bytes (a
/// bigger file is refused, not cut short).
fn copy_capped(from: &mut impl Read, to: &mut impl Write, cap: u64) -> Result<u64, String> {
    let copied = std::io::copy(&mut from.take(cap + 1), to).map_err(|_| code("network"))?;
    if copied > cap {
        return Err(code("file"));
    }
    Ok(copied)
}

/// Downloads `url` straight into the file `to` (nothing held in memory).
fn download(agent: &ureq::Agent, url: &str, cap: u64, to: &Path) -> Result<(), String> {
    let mut resp = open(agent, url, None)?;
    let mut reader = resp.body_mut().with_config().limit(cap + 1).reader();
    let mut file = std::fs::File::create(to).map_err(|_| code("save"))?;
    let done = copy_capped(&mut reader, &mut file, cap).and_then(|_| file.sync_all().map_err(|_| code("save")));
    if done.is_err() {
        drop(file);
        let _ = std::fs::remove_file(to);
    }
    done
}

fn get_json(agent: &ureq::Agent, url: &str, auth: Option<&str>) -> Result<Value, String> {
    serde_json::from_slice(&get(agent, url, auth, 4 << 20)?).map_err(|_| code("network"))
}

fn enc(q: &str) -> String {
    url::form_urlencoded::byte_serialize(q.as_bytes()).collect()
}

fn search_all(query: &str, video: bool) -> Result<Vec<StockItem>, String> {
    let agent = agent();
    let q = enc(query);
    let mut lists = Vec::new();
    let mut errors = Vec::new();
    let mut add = |r: Result<Vec<StockItem>, String>| match r {
        Ok(l) => lists.push(l),
        Err(e) => errors.push(e),
    };
    if !video {
        add(get_json(&agent, &format!("https://api.openverse.org/v1/images/?q={q}&license=cc0,by,by-sa&page_size={PER_SITE}&mature=false"), None)
            .map(|b| parse_openverse(&b)));
        add(get_json(
            &agent,
            &format!(
                "https://commons.wikimedia.org/w/api.php?action=query&format=json&generator=search&gsrnamespace=6&gsrlimit={PER_SITE}&gsrsearch={}&prop=imageinfo&iiprop=url%7Cmime%7Cextmetadata&iiurlwidth=1600",
                enc(&format!("{query} filetype:bitmap"))
            ),
            None,
        )
        .map(|b| parse_commons(&b)));
    }
    if let Some(key) = crate::models::named_key(PEXELS_KEY) {
        let url = if video {
            format!("https://api.pexels.com/videos/search?query={q}&per_page={PER_SITE}")
        } else {
            format!("https://api.pexels.com/v1/search?query={q}&per_page={PER_SITE}")
        };
        add(get_json(&agent, &url, Some(&key)).map(|b| parse_pexels(&b, video)));
    }
    if let Some(key) = crate::models::named_key(PIXABAY_KEY) {
        let path = if video { "api/videos/" } else { "api/" };
        add(get_json(&agent, &format!("https://pixabay.com/{path}?key={}&q={q}&safesearch=true&per_page={PER_SITE}", enc(&key)), None)
            .map(|b| parse_pixabay(&b, video)));
    }
    if lists.is_empty() {
        return Err(errors.into_iter().next().unwrap_or_else(|| code(if video { "noVideoSite" } else { "network" })));
    }
    Ok(interleave(lists, 24))
}

// ---- Results found ----

/// The last results found, by id: previews and downloads use only these
/// addresses and credits, never ones sent from the window.
static FOUND: Mutex<Option<HashMap<String, StockItem>>> = Mutex::new(None);

fn remember(items: &[StockItem]) {
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    let map = found.get_or_insert_with(HashMap::new);
    if map.len() + items.len() > FOUND_MOST {
        map.clear();
    }
    for it in items {
        map.insert(it.id.clone(), it.clone());
    }
}

/// A result found earlier, by its id.
fn found(id: &str) -> Result<StockItem, String> {
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(id).cloned()).ok_or_else(|| code("gone"))
}

// ---- Test stand-ins ----

const FAKE_COLOURS: [(&str, &str); 3] = [("#2d6a4f", "#95d5b2"), ("#7b2cbf", "#e0aaff"), ("#9c6644", "#ede0d4")];

fn fake_items(query: &str) -> Vec<StockItem> {
    let licences = ["CC BY-SA 4.0", "CC BY 4.0", "CC0"];
    let sites = ["Wikimedia Commons", "Openverse", "Openverse"];
    (0..3)
        .map(|i| StockItem {
            id: format!("fake:{i}"),
            kind: "photo".into(),
            thumb: format!("fake:{i}"),
            file: format!("fake:{i}"),
            width: 1280,
            height: 720,
            seconds: 0.0,
            credit: Credit {
                source_url: format!("https://commons.wikimedia.org/wiki/File:Test_{i}.jpg"),
                author: format!("Test Maker {}", i + 1),
                licence: licences[i].into(),
                site: sites[i].into(),
                title: format!("{query} {}", i + 1),
                licence_url: Credit::cc_url(licences[i]).unwrap_or_default(),
            },
        })
        .collect()
}

fn fake_png(url: &str, w: u32, h: u32) -> Result<Vec<u8>, String> {
    let i: usize = url.trim_start_matches("fake:").parse().map_err(|_| code("address"))?;
    let (a, b) = FAKE_COLOURS[i % FAKE_COLOURS.len()];
    qassa_engine::export_png(&fade(w, h, hex(a), hex(b))).map_err(|_| code("file"))
}

// ---- Commands ----

/// Searches the free sites for `query` ("photo" or "video"). Refused while
/// free stock is off.
#[tauri::command(async)]
pub fn stock_search(app: AppHandle, query: String, kind: String) -> Result<Vec<StockItem>, String> {
    if !is_on(&app) {
        return Err(code("off"));
    }
    let query: String = query.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(100).collect();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let items = if fake() {
        if kind == "video" {
            Vec::new()
        } else {
            fake_items(&query)
        }
    } else {
        search_all(&query, kind == "video")?
    };
    remember(&items);
    Ok(items)
}

/// The small picture of a result found (by its id), as bytes, to show
/// while choosing.
#[tauri::command(async)]
pub fn stock_preview(app: AppHandle, id: String) -> Result<Response, String> {
    if !is_on(&app) {
        return Err(code("off"));
    }
    let item = found(&id)?;
    if item.thumb.starts_with("fake:") && fake() {
        return Ok(Response::new(fake_png(&item.thumb, 320, 180)?));
    }
    Ok(Response::new(get(&agent(), &item.thumb, None, PREVIEW_CAP)?))
}

/// A result downloaded: where it was saved, its credit (as found) and a
/// clip's length.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fetched {
    pub path: String,
    pub credit: Credit,
    pub seconds: f64,
}

fn file_name(item: &StockItem) -> String {
    let safe: String = item.id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let ext = if item.kind == "video" {
        "mp4"
    } else {
        let lower = item.file.to_ascii_lowercase();
        let path = lower.split(['?', '#']).next().unwrap_or_default();
        ["png", "webp", "jpeg"].into_iter().find(|e| path.ends_with(&format!(".{e}"))).unwrap_or("jpg")
    };
    format!("stock-{safe}.{ext}")
}

/// Downloads a result found (by its id) into Qassa's stock folder (once),
/// streamed to a .part file first; gives its path and its credit.
#[tauri::command(async)]
pub fn stock_fetch(app: AppHandle, id: String) -> Result<Fetched, String> {
    if !is_on(&app) {
        return Err(code("off"));
    }
    let item = found(&id)?;
    let dir = crate::basics::made_dir(&app, "stock").map_err(|_| code("save"))?;
    fetch_into(&dir, &item, |url, cap, part| download(&agent(), url, cap, part))
}

/// Whether a file is a picture or video whose first frame can be shown.
fn shows(path: &Path) -> bool {
    let Ok(info) = qassa_media::probe(path) else { return false };
    info.kind != qassa_timeline::AssetKind::Audio
        && info.width > 0
        && qassa_media::VideoDecoder::open(path).and_then(|mut d| d.frame_at(qassa_timeline::Time::ZERO, 64, 64)).is_ok()
}

/// Saves `item` in `dir` with `fetch` (the network, or a stand-in in the
/// tests), checks it opens, and gives it with its stored credit.
fn fetch_into(dir: &Path, item: &StockItem, fetch: impl FnOnce(&str, u64, &Path) -> Result<(), String>) -> Result<Fetched, String> {
    let path = dir.join(file_name(item));
    let done = |path: &Path| Fetched { path: path.display().to_string(), credit: item.credit.clone(), seconds: item.seconds };
    if path.exists() {
        return Ok(done(&path));
    }
    // Saved under another name until it is whole and opens (same ending, so it can be read).
    let part = dir.join(format!("part-{}", file_name(item)));
    if item.file.starts_with("fake:") && fake() {
        std::fs::write(&part, fake_png(&item.file, 1280, 720)?).map_err(|_| code("save"))?;
    } else {
        fetch(&item.file, if item.kind == "video" { VIDEO_CAP } else { PICTURE_CAP }, &part)?;
    }
    // It must be a picture or a video Qassa can open and show.
    if !shows(&part) {
        let _ = std::fs::remove_file(&part);
        return Err(code("file"));
    }
    std::fs::rename(&part, &path).map_err(|_| code("save"))?;
    Ok(done(&path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_licences_that_allow_use_in_a_video_are_kept() {
        assert_eq!(cc_licence("by-sa", "4.0").as_deref(), Some("CC BY-SA 4.0"));
        assert_eq!(cc_licence("by", "2.0").as_deref(), Some("CC BY 2.0"));
        assert_eq!(cc_licence("cc0", "1.0").as_deref(), Some("CC0"));
        assert_eq!(cc_licence("cc-by-sa-3.0", "").as_deref(), Some("CC BY-SA 3.0"));
        assert_eq!(cc_licence("CC BY 4.0", "").as_deref(), Some("CC BY 4.0"));
        for no in ["by-nc", "by-nc-sa", "by-nd", "cc-by-nc-4.0", "pdm", "gfdl", "", "all rights reserved", "by-junk"] {
            assert_eq!(cc_licence(no, "4.0"), None, "{no}");
        }
    }

    #[test]
    fn openverse_answers_keep_the_source_author_and_licence() {
        let body = json!({"results": [
            {"id": "a1", "title": "Window light", "url": "https://live.staticflickr.com/1.jpg", "thumbnail": "https://api.openverse.org/v1/images/a1/thumb/",
             "creator": "Sam", "license": "by-sa", "license_version": "2.0", "foreign_landing_url": "https://www.flickr.com/photos/sam/1", "width": 1024, "height": 768},
            {"id": "a2", "url": "https://x.org/2.jpg", "license": "by-nc", "license_version": "4.0"},
            {"id": "a3", "url": "http://x.org/3.jpg", "license": "cc0", "license_version": "1.0"}
        ]});
        let items = parse_openverse(&body);
        assert_eq!(items.len(), 1, "non-commercial and plain http are left out");
        let c = &items[0].credit;
        assert_eq!((c.author.as_str(), c.licence.as_str(), c.source_url.as_str()), ("Sam", "CC BY-SA 2.0", "https://www.flickr.com/photos/sam/1"));
        assert!(c.share_alike() && c.needs_credit());
    }

    #[test]
    fn commons_answers_keep_free_pictures_in_search_order() {
        let page = |id: u64, index: i64, licence: &str, mime: &str| {
            json!({"pageid": id, "index": index, "title": format!("File:Pic {id}.jpg"), "imageinfo": [{
                "url": format!("https://upload.wikimedia.org/{id}.jpg"), "thumburl": format!("https://upload.wikimedia.org/thumb/{id}.jpg"),
                "thumbwidth": 1600, "thumbheight": 900, "mime": mime, "descriptionurl": format!("https://commons.wikimedia.org/wiki/File:Pic_{id}.jpg"),
                "extmetadata": {"License": {"value": licence}, "Artist": {"value": "<a href=\"//commons.wikimedia.org/wiki/User:Ana\">Ana &amp; Co</a>"}}
            }]})
        };
        let body = json!({"query": {"pages": {"2": page(2, 2, "cc-by-4.0", "image/jpeg"), "1": page(1, 1, "cc0", "image/png"), "3": page(3, 3, "cc-by-nc-2.0", "image/jpeg"), "4": page(4, 4, "cc0", "image/svg+xml")}}});
        let items = parse_commons(&body);
        assert_eq!(items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["commons:1", "commons:2"]);
        assert_eq!(items[1].credit.author, "Ana & Co");
        assert_eq!(items[1].credit.licence, "CC BY 4.0");
        assert_eq!(items[1].credit.licence_url, "https://creativecommons.org/licenses/by/4.0/");
        assert_eq!(items[0].credit.title, "Pic 1.jpg");
    }

    #[test]
    fn commons_credit_uses_the_attribution_asked_for_and_never_says_unknown() {
        let page = |meta: Value| {
            json!({"query": {"pages": {"1": {"pageid": 1, "index": 1, "title": "File:A.jpg", "imageinfo": [{
                "url": "https://upload.wikimedia.org/a.jpg", "mime": "image/jpeg", "descriptionurl": "https://commons.wikimedia.org/wiki/File:A.jpg",
                "extmetadata": meta
            }]}}}})
        };
        let asked = parse_commons(&page(json!({
            "License": {"value": "cc-by-sa-4.0"}, "LicenseUrl": {"value": "//creativecommons.org/licenses/by-sa/4.0"},
            "Attribution": {"value": "Photo: <b>Ana Lima</b> / City Archive"}, "Artist": {"value": "Ana"}, "Credit": {"value": "Own work"}
        })));
        assert_eq!(asked[0].credit.author, "Photo: Ana Lima / City Archive");
        assert_eq!(asked[0].credit.licence_url, "https://creativecommons.org/licenses/by-sa/4.0");
        let source = parse_commons(&page(json!({"License": {"value": "cc0"}, "Credit": {"value": "<a href=\"https://x.org\">City Archive</a>"}})));
        assert_eq!(source[0].credit.author, "City Archive");
        let nobody = parse_commons(&page(json!({"License": {"value": "cc0"}, "Credit": {"value": "Own work"}})));
        assert_eq!(nobody[0].credit.author, "", "no maker named: left out, never \"Unknown\"");
        let openverse = parse_openverse(
            &json!({"results": [{"id": "z", "url": "https://x.org/z.jpg", "license": "by", "license_version": "4.0", "license_url": "https://creativecommons.org/licenses/by/4.0/"}]}),
        );
        assert_eq!((openverse[0].credit.author.as_str(), openverse[0].credit.licence_url.as_str()), ("", "https://creativecommons.org/licenses/by/4.0/"));
    }

    fn found_item(id: &str, file: &str) -> StockItem {
        StockItem {
            id: id.into(),
            kind: "photo".into(),
            thumb: String::new(),
            file: file.into(),
            width: 4,
            height: 4,
            seconds: 0.0,
            credit: Credit { author: "Stored Maker".into(), licence: "CC BY 4.0".into(), ..Default::default() },
        }
    }

    #[test]
    fn only_results_found_are_fetched_with_the_credit_kept_on_this_side() {
        remember(&[found_item("test:keep", "https://upload.wikimedia.org/keep.png")]);
        assert_eq!(found("test:keep").unwrap().file, "https://upload.wikimedia.org/keep.png");
        assert_eq!(found("test:never-found").unwrap_err(), "stock:gone", "an id not in the results is refused");
        let dir = std::env::temp_dir().join(format!("qassa-stock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The file arrives in pieces into a .part file, then gets its name.
        let item = found("test:keep").unwrap();
        let got = fetch_into(&dir, &item, |url, cap, part| {
            assert_eq!(url, "https://upload.wikimedia.org/keep.png");
            assert_eq!(cap, PICTURE_CAP);
            assert!(part.file_name().unwrap().to_string_lossy().starts_with("part-"));
            let png = fake_png("fake:0", 8, 8).unwrap();
            let mut file = std::fs::File::create(part).unwrap();
            copy_capped(&mut png.as_slice(), &mut file, cap).map(|_| ())
        })
        .unwrap();
        assert_eq!(got.credit.author, "Stored Maker");
        assert!(Path::new(&got.path).exists());
        assert!(!dir.join(format!("part-{}", file_name(&item))).exists());
        // Not a picture: refused, and nothing left behind.
        let bad = found_item("test:bad", "https://x.org/bad.png");
        let r = fetch_into(&dir, &bad, |_, _, part| std::fs::write(part, b"not a picture").map_err(|_| code("save")));
        assert_eq!(r.unwrap_err(), "stock:file");
        assert!(std::fs::read_dir(&dir).unwrap().count() == 1, "only the good file stays");
        // Bigger than allowed: refused rather than cut short.
        let mut sink = Vec::new();
        assert_eq!(copy_capped(&mut [0u8; 10].as_slice(), &mut sink, 9).unwrap_err(), "stock:file");
        assert_eq!(copy_capped(&mut [0u8; 9].as_slice(), &mut Vec::new(), 9).unwrap(), 9);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pexels_and_pixabay_answers_carry_their_own_licence() {
        let photos = json!({"photos": [{"id": 7, "url": "https://www.pexels.com/photo/7/", "photographer": "Lee", "width": 4000, "height": 3000,
            "src": {"large2x": "https://images.pexels.com/7.jpeg?w=1880", "medium": "https://images.pexels.com/7m.jpeg"}}]});
        let p = parse_pexels(&photos, false);
        assert_eq!((p[0].credit.licence.as_str(), p[0].credit.author.as_str()), ("Pexels License", "Lee"));
        assert!(!p[0].credit.needs_credit());
        let videos = json!({"videos": [{"id": 9, "url": "https://www.pexels.com/video/9/", "duration": 12, "image": "https://images.pexels.com/v9.jpg", "user": {"name": "Mo"},
            "video_files": [{"link": "https://videos.pexels.com/9-4k.mp4", "width": 3840, "height": 2160, "file_type": "video/mp4"},
                            {"link": "https://videos.pexels.com/9-hd.mp4", "width": 1920, "height": 1080, "file_type": "video/mp4"},
                            {"link": "https://videos.pexels.com/9-sd.mp4", "width": 960, "height": 540, "file_type": "video/mp4"}]}]});
        let v = parse_pexels(&videos, true);
        assert_eq!(v[0].file, "https://videos.pexels.com/9-hd.mp4", "full HD at most");
        assert_eq!(v[0].seconds, 12.0);
        let hits = json!({"hits": [{"id": 5, "pageURL": "https://pixabay.com/photos/5/", "user": "Kai", "tags": "window, light", "largeImageURL": "https://pixabay.com/get/5.jpg", "webformatURL": "https://pixabay.com/get/5w.jpg", "imageWidth": 1280, "imageHeight": 853}]});
        let x = parse_pixabay(&hits, false);
        assert_eq!((x[0].credit.licence.as_str(), x[0].credit.site.as_str()), ("Pixabay Content License", "Pixabay"));
    }

    #[test]
    fn sites_take_turns_in_the_results_and_files_get_safe_names() {
        let item = |id: &str| StockItem {
            id: id.into(),
            kind: "photo".into(),
            thumb: String::new(),
            file: "https://x.org/a.PNG?x=1".into(),
            width: 1,
            height: 1,
            seconds: 0.0,
            credit: Credit::default(),
        };
        let mixed = interleave(vec![vec![item("a1"), item("a2"), item("a3")], vec![item("b1")]], 3);
        assert_eq!(mixed.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["a1", "b1", "a2"]);
        assert_eq!(file_name(&item("openverse:../x")), "stock-openverse----x.png");
        assert_eq!(plain("<b>A</b>  &amp; <i>B</i>"), "A & B");
        assert_eq!(fake_items("window").len(), 3);
        assert!(fake_png("fake:1", 4, 4).is_ok() && fake_png("https://x", 4, 4).is_err());
    }
}
