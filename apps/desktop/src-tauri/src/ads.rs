//! Make an ad, the parts that reach outside the window: reading the product
//! page the person pasted (only that link, from their computer) and reading
//! product photos with the optional model that sees.
//!
//! Errors the wizard shows are codes, "ads:<code>" with an optional
//! "|<detail>", that the interface turns into words in its own language.

use crate::{Shared, Snapshot};
use qassa_ads::{AdBrief, AdPlan, Angle, CheckContext, Hook, Issue, Lang, Placement, ProductCard, Question, Script, Shape, Variant};
use qassa_director::{PhotoFacts, ThinkError, Thinker};
use qassa_engine::Engine;
use qassa_timeline::{Asset, AssetKind, Clip, Marker, Op, Time, Title, TitleLook, TitleMotion, Track, TrackKind};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::PoisonError;
use tauri::{AppHandle, Emitter};

/// An error for the wizard: a code it translates.
fn code(c: &str) -> String {
    format!("ads:{c}")
}

/// An error code with a detail the wizard puts into its words.
fn code_with(c: &str, detail: impl std::fmt::Display) -> String {
    format!("ads:{c}|{detail}")
}

/// Pages bigger than this are cut: a product page's facts are near the top.
const PAGE_CAP: u64 = 5 << 20;
/// Redirects followed by hand, each one checked again.
const MAX_REDIRECTS: usize = 5;

/// Sites whose videos and posts Qassa never fetches (their terms forbid it).
const PLATFORMS: &[&str] = &["youtube.com", "youtu.be", "tiktok.com", "instagram.com", "x.com", "twitter.com", "facebook.com", "fb.watch", "snapchat.com"];

/// Tests serve a shop page on this computer (`QASSA_ADS_LOCAL`); only in
/// debug builds, never in the app people install.
fn local_allowed() -> bool {
    cfg!(debug_assertions) && std::env::var_os("QASSA_ADS_LOCAL").is_some()
}

/// An address on this computer or its network, or one no web shop has:
/// loopback, private, link-local, unspecified, shared (CGNAT 100.64/10),
/// multicast, broadcast, documentation and reserved ranges, and IPv6
/// forms that carry one of those IPv4 addresses inside.
pub fn blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => blocked_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return blocked_v4(v4);
            }
            let s = v6.segments();
            // IPv4-compatible (::a.b.c.d), NAT64 (64:ff9b::/96) and 6to4
            // (2002::/16) carry an IPv4 address: judge that one.
            if s[..6] == [0, 0, 0, 0, 0, 0] && !v6.is_unspecified() && !v6.is_loopback() {
                return blocked_v4(Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8));
            }
            if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                return blocked_v4(Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8));
            }
            if s[0] == 0x2002 {
                return blocked_v4(Ipv4Addr::new((s[1] >> 8) as u8, s[1] as u8, (s[2] >> 8) as u8, s[2] as u8));
            }
            v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local
                || (s[0] & 0xffc0) == 0xfe80 // link-local
                || (s[0] & 0xffc0) == 0xfec0 // old site-local
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0100 && s[1..4] == [0, 0, 0]) // discard
        }
    }
}

fn blocked_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || a == 0 // "this network"
        || (a == 100 && (64..128).contains(&b)) // shared address space (CGNAT)
        || (a == 192 && b == 0 && c == 0) // IETF protocol assignments
        || (a == 198 && (b == 18 || b == 19)) // benchmarking
        || a >= 240 // reserved
}

/// Whether `url` is a web address Qassa may read for a product: http(s)
/// only, not a video platform, not a name or address of this computer or
/// its network. Names are resolved and checked separately, right before
/// each request ([`check_resolves`]) and again when connecting.
pub fn may_fetch(url: &str) -> Result<url::Url, String> {
    let raw = url.trim();
    let lower = raw.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err(code("notHttp"));
    }
    let parsed = url::Url::parse(raw).map_err(|_| code("notAddress"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(code("notHttp"));
    }
    // The URL parser has already turned odd IPv4 spellings (0x7f.1,
    // 2130706433, 127.1) into plain addresses.
    match parsed.host() {
        None => Err(code("notAddress")),
        Some(url::Host::Ipv4(ip)) => (local_allowed() || !blocked_ip(IpAddr::V4(ip))).then_some(parsed.clone()).ok_or_else(|| code("private")),
        Some(url::Host::Ipv6(ip)) => (local_allowed() || !blocked_ip(IpAddr::V6(ip))).then_some(parsed.clone()).ok_or_else(|| code("private")),
        Some(url::Host::Domain(d)) => {
            let host = d.trim_end_matches('.').to_ascii_lowercase();
            if host.is_empty() || !host.contains('.') && host != "localhost" {
                return Err(code("notAddress"));
            }
            if PLATFORMS.iter().any(|p| host == *p || host.ends_with(&format!(".{p}"))) {
                return Err(code("social"));
            }
            let private = host == "localhost" || [".localhost", ".local", ".internal", ".home.arpa", ".lan"].iter().any(|t| host.ends_with(t));
            if private && !local_allowed() {
                return Err(code("private"));
            }
            Ok(parsed)
        }
    }
}

/// Looks the page's name up and refuses it if any address it gives is
/// private. The connection itself goes through [`PublicOnly`], which drops
/// such addresses again, so a name that changes its answer between the two
/// lookups still never reaches this computer's network. (Behind a proxy
/// from the system settings, the proxy looks the name up instead; this
/// check is then the only one, with a small window for a name that
/// changes its answer.)
fn check_resolves(url: &url::Url) -> Result<(), String> {
    if local_allowed() {
        return Ok(());
    }
    let Some(url::Host::Domain(host)) = url.host() else { return Ok(()) };
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<_> = (host, port).to_socket_addrs().map_err(|e| code_with("open", e))?.collect();
    if addrs.is_empty() {
        return Err(code_with("open", "no address"));
    }
    if addrs.iter().any(|a| blocked_ip(a.ip())) {
        return Err(code("private"));
    }
    Ok(())
}

/// The name lookup used when connecting: private addresses are dropped,
/// so the request can only go to the public address that was checked.
#[derive(Debug, Default)]
pub(crate) struct PublicOnly(ureq::unversioned::resolver::DefaultResolver);

impl ureq::unversioned::resolver::Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let found = self.0.resolve(uri, config, timeout)?;
        // The person's own proxy may well be on their network: it is theirs.
        let to_proxy = config.proxy().is_some_and(|p| uri.host() == Some(p.host()));
        if to_proxy || local_allowed() {
            return Ok(found);
        }
        let mut public = self.empty();
        for a in found.iter().filter(|a| !blocked_ip(a.ip())) {
            public.push(*a);
        }
        if public.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(public)
    }
}

/// The character set a page says it uses, in its headers or its first
/// bytes; UTF-8 when it says nothing Qassa knows.
fn decode_page(bytes: &[u8], content_type: Option<&str>) -> String {
    fn label_after(text: &str) -> Option<&str> {
        let i = text.find("charset=")? + "charset=".len();
        let rest = text[i..].trim_start_matches(['"', '\'', ' ']);
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))).unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_ascii_lowercase();
    let label = content_type.map(str::to_ascii_lowercase).as_deref().and_then(label_after).map(str::to_owned).or_else(|| {
        // <meta charset="windows-1256"> or <meta http-equiv=... content="text/html; charset=...">
        let at = head.find("<meta")?;
        label_after(&head[at..]).map(str::to_owned)
    });
    let encoding = label.and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes())).unwrap_or(encoding_rs::UTF_8);
    encoding.decode(bytes).0.into_owned()
}

/// The product page's HTML: at most five redirects (each one checked like
/// the link itself), 10 s, at most 5 MB, no crawling.
#[tauri::command(async)]
pub fn ads_fetch_page(url: String) -> Result<String, String> {
    let mut url = may_fetch(&url)?;
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent("Mozilla/5.0 (compatible; Qassa video editor)")
        .build();
    let agent = ureq::Agent::with_parts(config, ureq::unversioned::transport::DefaultConnector::new(), PublicOnly::default());
    for _ in 0..=MAX_REDIRECTS {
        check_resolves(&url)?;
        let mut resp = agent.get(url.as_str()).header("Accept-Language", "ar,en;q=0.8").call().map_err(|e| match e {
            ureq::Error::Timeout(_) => code("timeout"),
            ureq::Error::HostNotFound => code("private"),
            e => code_with("open", e),
        })?;
        let status = resp.status().as_u16();
        if (300..400).contains(&status) {
            let next =
                resp.headers().get("location").and_then(|l| l.to_str().ok()).and_then(|l| url.join(l).ok()).ok_or_else(|| code_with("status", status))?;
            url = may_fetch(next.as_str())?;
            continue;
        }
        if status >= 400 {
            return Err(code_with("status", status));
        }
        let content_type = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).map(str::to_owned);
        let mut bytes = Vec::new();
        resp.body_mut().with_config().limit(PAGE_CAP).reader().take(PAGE_CAP).read_to_end(&mut bytes).map_err(|e| code_with("cut", e))?;
        return Ok(decode_page(&bytes, content_type.as_deref()));
    }
    Err(code("redirects"))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SeeProgress {
    /// "download" (the model, the first time) or "see".
    stage: &'static str,
    progress: f32,
}

/// The photo reading: whether one runs, and the job the person stopped.
/// The wizard numbers each reading; a Stop names its number, so a Stop that
/// arrives before its reading starts still stops it, and a late Stop never
/// stops the next one.
#[derive(Default)]
pub struct Seeing {
    busy: AtomicBool,
    stopped: AtomicU64,
}

/// Lets the next reading start when this one ends, however it ends.
struct NotBusy<'a>(&'a AtomicBool);

impl Drop for NotBusy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Copies of photos turned into PNG for the model, deleted when dropped.
/// They are written to this computer's temporary folder only.
struct TempPhotos(Vec<PathBuf>);

impl Drop for TempPhotos {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// The model's picture reader takes JPEG and PNG; WebP, HEIC and others
/// are turned into a temporary PNG first (at most 2048 px a side).
fn readable_photos(photos: &[PathBuf]) -> Result<(Vec<PathBuf>, TempPhotos), String> {
    let mut temps = TempPhotos(Vec::new());
    let mut out = Vec::new();
    for (i, p) in photos.iter().enumerate() {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
            out.push(p.clone());
            continue;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let frame = qassa_media::VideoDecoder::open(p).and_then(|mut d| d.frame_at(Time::ZERO, 2048, 2048)).map_err(|_| code_with("photoRead", &name))?;
        let png = qassa_engine::export_png(&frame).map_err(|_| code_with("photoRead", &name))?;
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("qassa-photo-{}-{nanos}-{i}.png", std::process::id()));
        std::fs::write(&tmp, png).map_err(|_| code_with("photoRead", &name))?;
        temps.0.push(tmp.clone());
        out.push(tmp);
    }
    Ok((out, temps))
}

/// What the photos show, with the model that sees (downloaded the first
/// time, progress as "ads-see-progress"). `job` numbers this reading for
/// [`ads_stop_photos`]. One reading at a time. `QASSA_FAKE_SEE=1` answers
/// at once.
#[tauri::command(async)]
pub fn ads_read_photos(app: AppHandle, seeing: tauri::State<Seeing>, photos: Vec<String>, arabic: bool, job: u64) -> Result<PhotoFacts, String> {
    if photos.is_empty() {
        return Err(code("noPhoto"));
    }
    let photos: Vec<PathBuf> = photos.into_iter().take(5).map(PathBuf::from).collect();
    if let Some(f) = qassa_director::fake_see() {
        return Ok(f);
    }
    if seeing.busy.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err(code("busy"));
    }
    let _free = NotBusy(&seeing.busy);
    let go = || seeing.stopped.load(Ordering::SeqCst) != job;
    if !go() {
        return Err(code("stopped"));
    }
    let emit = |stage: &'static str, progress: f32| {
        let _ = app.emit("ads-see-progress", SeeProgress { stage, progress });
    };
    crate::crash::guard(|| {
        let (readable, _temps) = readable_photos(&photos)?;
        let failed = |e: ThinkError| match e {
            ThinkError::Cancelled => code("stopped"),
            ThinkError::Busy => code("busy"),
            e => code_with("see", e),
        };
        let (thinker, projector) = vision_thinker(&app, &go, &emit).map_err(failed)?;
        emit("see", 0.0);
        thinker
            .see(&projector, &readable, arabic, &mut |p| {
                emit("see", p);
                go()
            })
            .map_err(failed)
    })
}

/// Stops photo reading `job` (or its model download), even if it has not
/// started yet.
#[tauri::command]
pub fn ads_stop_photos(seeing: tauri::State<Seeing>, job: u64) {
    seeing.stopped.store(job, Ordering::SeqCst);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionState {
    /// The model that sees is on this computer.
    ready: bool,
    /// About how much the first reading downloads.
    bytes: u64,
}

/// Whether reading photos needs a download first, and how big it is (as
/// the AI models screen shows it).
#[tauri::command]
pub fn ads_vision_model(app: AppHandle) -> VisionState {
    let vision = crate::models::vision_model(&app);
    let bytes = crate::models::CHOICES.iter().find(|c| c.file == vision.model.file).map(|c| c.bytes).unwrap_or(0);
    let here = |d: &Path| vision.model.is_ready_in(d) && vision.projector.is_ready_in(d);
    let ready = qassa_director::fake_see().is_some() || crate::captions::models_dir(&app).is_some_and(|d| here(&d));
    VisionState { ready, bytes }
}

/// The model that sees and its projector, downloaded first if needed.
fn vision_thinker(app: &AppHandle, go: &dyn Fn() -> bool, emit: &dyn Fn(&'static str, f32)) -> Result<(Thinker, PathBuf), ThinkError> {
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
                go()
            })?;
        }
    }
    Ok((Thinker::new(helper, vision.model.path_in(&dir)).with_gpu(crate::shorts::gpu_helper()), vision.projector.path_in(&dir)))
}

// ---- The wizard's steps (pure logic from qassa-ads) ----

/// Reads the HTML of a product page the app fetched.
#[tauri::command(async)]
pub fn ads_read_page(html: String, url: Option<String>) -> ProductCard {
    qassa_ads::read_page(&html, url.as_deref())
}

/// Reads text the person pasted from a product page.
#[tauri::command(async)]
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
#[tauri::command(async)]
pub fn ads_plan(card: ProductCard, brief: AdBrief, lang: Lang) -> AdPlan {
    qassa_ads::plan(&card, &brief, lang)
}

/// Five more hooks for an angle ("Another hook").
#[tauri::command(async)]
pub fn ads_more_hooks(card: ProductCard, brief: AdBrief, angle: Angle, lang: Lang, seed: u64) -> Vec<Hook> {
    qassa_ads::more_hooks(&card, &brief, &angle, lang, seed)
}

/// The Ad check on one script and its hooks.
#[tauri::command(async)]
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
            pin: Default::default(),
        });
        ops.push(Op::SetTitles { titles });
    }
    ops
}

/// Reads every file the draft uses, before the engine is locked: the
/// clips in beat order, or the one whole take. Asset ids are given later.
fn probe_draft(draft: &Draft) -> Result<Vec<Option<Asset>>, String> {
    let paths: Vec<Option<String>> = match &draft.whole {
        Some(w) => vec![Some(w.clone())],
        None => draft.beats.iter().map(|b| b.clip.clone()).collect(),
    };
    paths
        .into_iter()
        .map(|path| {
            let Some(p) = path else { return Ok(None) };
            let asset = qassa_media::asset_from_file("ad-probe", &p).map_err(|e| code_with("clipOpen", format!("{p}|{e}")))?;
            if asset.kind == AssetKind::Audio {
                return Err(code_with("clipSound", &p));
            }
            Ok(Some(asset))
        })
        .collect()
}

/// Checks that every clip of the draft opens, so the wizard can stop
/// before it makes a project for a draft that would fail.
#[tauri::command(async)]
pub fn ads_check_draft(draft: Draft) -> Result<(), String> {
    probe_draft(&draft).map(|_| ())
}

/// Puts the ad on the open project's timeline as a draft, in one undo step.
#[tauri::command(async)]
pub(crate) fn ads_draft(engine: Shared, draft: Draft) -> Result<Snapshot, String> {
    let assets = probe_draft(&draft)?;
    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let assets = assets
        .into_iter()
        .map(|a| {
            a.map(|mut a| {
                a.id = engine.new_id("asset");
                a
            })
        })
        .collect();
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
        assert!(may_fetch("HTTPS://Example.com/item").is_ok());
        assert_eq!(may_fetch("https://www.youtube.com/watch?v=x"), Err("ads:social".into()));
        assert!(may_fetch("https://vm.tiktok.com/abc").is_err());
        assert_eq!(may_fetch("file:///etc/passwd"), Err("ads:notHttp".into()));
        assert!(may_fetch("javascript:alert(1)").is_err());
        assert_eq!(may_fetch("https://shop/"), Err("ads:notAddress".into()));
        if local_allowed() {
            return;
        }
        for url in [
            "https://localhost:8080/",
            "https://localhost./",
            "https://LOCALHOST/",
            "https://printer.local/",
            "https://a.localhost/",
            "https://192.168.1.4/",
            "https://user@172.20.0.1/",
            "http://127.0.0.1/",
            "http://127.1/",
            "http://0x7f.0.0.1/",
            "http://2130706433/",
            "http://0177.0.0.1/",
            "http://0.0.0.0/",
            "http://100.64.0.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::ffff:a9fe:a9fe]/",
            "http://[fd00::1]/",
            "http://[fe80::1]/",
            "http://224.0.0.1/",
        ] {
            assert_eq!(may_fetch(url), Err("ads:private".into()), "{url}");
        }
    }

    #[test]
    fn private_addresses_are_blocked_public_ones_are_not() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.1",
            "169.254.169.254",
            "0.0.0.0",
            "0.1.2.3",
            "100.64.0.1",
            "100.127.255.254",
            "224.0.0.251",
            "255.255.255.255",
            "240.0.0.1",
            "198.18.0.1",
            "192.0.0.8",
            "::",
            "::1",
            "::ffff:10.0.0.1",
            "::ffff:127.0.0.1",
            "::127.0.0.1",
            "64:ff9b::a00:1",
            "2002:c0a8:0101::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "2001:db8::1",
        ] {
            assert!(blocked_ip(ip.parse().unwrap()), "{ip} should be blocked");
        }
        for ip in
            ["8.8.8.8", "1.1.1.1", "100.63.255.255", "100.128.0.1", "172.32.0.1", "151.101.1.69", "2606:4700::1111", "::ffff:8.8.8.8", "2002:0808:0808::1"]
        {
            assert!(!blocked_ip(ip.parse().unwrap()), "{ip} should be allowed");
        }
    }

    #[test]
    fn pages_are_read_in_the_character_set_they_declare() {
        // "سعر" in Windows-1256, as older Arabic shops still send it.
        let arabic_1256 = [0xd3u8, 0xda, 0xd1];
        let mut page = b"<html><head><meta charset=\"windows-1256\"></head><body>".to_vec();
        page.extend(arabic_1256);
        assert!(decode_page(&page, None).contains("سعر"));
        assert_eq!(decode_page(&arabic_1256, Some("text/html; charset=windows-1256")), "سعر");
        assert_eq!(decode_page("سعر".as_bytes(), Some("text/html")), "سعر");
        assert_eq!(decode_page("سعر".as_bytes(), Some("text/html; charset=nonsense")), "سعر");
    }

    /// An 8×8 red picture, lossless WebP.
    const WEBP_8X8: &[u8] = &[
        0x52, 0x49, 0x46, 0x46, 0x1e, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x4c, 0x11, 0x00, 0x00, 0x00, 0x2f, 0x07, 0xc0, 0x01, 0x00,
        0x07, 0x50, 0x8f, 0x22, 0xd7, 0xa3, 0xff, 0x81, 0x88, 0xe8, 0x7f, 0x00, 0x00,
    ];

    #[test]
    fn webp_photos_become_a_temporary_png_that_is_deleted() {
        let dir = std::env::temp_dir().join(format!("qassa-ads-webp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let webp = dir.join("product.webp");
        std::fs::write(&webp, WEBP_8X8).unwrap();
        let jpg = dir.join("product.jpg");
        let (paths, temps) = readable_photos(&[jpg.clone(), webp]).unwrap();
        assert_eq!(paths[0], jpg, "JPEG goes as it is");
        assert_eq!(paths[1].extension().and_then(|e| e.to_str()), Some("png"));
        let png = std::fs::read(&paths[1]).unwrap();
        assert_eq!(&png[..4], b"\x89PNG");
        drop(temps);
        assert!(!paths[1].exists(), "the temporary PNG is deleted");
        let broken = dir.join("broken.heic");
        std::fs::write(&broken, b"not a picture").unwrap();
        assert!(matches!(readable_photos(&[broken]), Err(e) if e.starts_with("ads:photoRead|")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stop_before_the_reading_starts_is_kept_and_a_late_one_is_not() {
        let seeing = Seeing::default();
        seeing.stopped.store(7, Ordering::SeqCst);
        assert_ne!(seeing.stopped.load(Ordering::SeqCst), 8, "a Stop for reading 7 never stops reading 8");
        assert!(seeing.busy.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_ok());
        {
            let _free = NotBusy(&seeing.busy);
            assert!(seeing.busy.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err(), "a second reading is refused");
        }
        assert!(!seeing.busy.load(Ordering::SeqCst), "free again when the reading ends");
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
