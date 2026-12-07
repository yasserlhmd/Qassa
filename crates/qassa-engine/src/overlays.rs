//! Library items on the picture: shapes, text holders, calls to action,
//! stickers and full-frame cards (SVG pictures with words filled in), and
//! intros and outros (small JSON templates that move SVG pictures and words
//! over time). Everything is turned into an SVG and drawn with resvg, with
//! the bundled Cairo font (or the font the project picked for its words,
//! once downloaded), so the preview and the export look the same.

use qassa_media::RgbaFrame;
use qassa_timeline::{Overlay, OverlayField, Time};
use resvg::{tiny_skia, usvg};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The accent colour the library's SVGs are drawn with.
const LIBRARY_ACCENT: &str = "#ff7a45";
/// How long items take to come in and go away.
const FADE: f32 = 0.15;

static LIBRARY_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where the library's files are (the app's resources).
pub fn set_library_dir(dir: impl Into<PathBuf>) {
    *LIBRARY_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.into());
    FILES.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// Library files already read: they don't change while the app runs.
static FILES: Mutex<Option<HashMap<String, Option<Arc<str>>>>> = Mutex::new(None);

/// Like `read_file`, but each file is read from disk once.
pub fn read_cached(file: &str) -> Option<Arc<str>> {
    let mut files = FILES.lock().unwrap_or_else(|e| e.into_inner());
    files.get_or_insert_with(HashMap::new).entry(file.to_string()).or_insert_with(|| read_file(file).map(Arc::from)).clone()
}

/// The library folder: as set, or the source tree's (tests, development).
pub fn library_dir() -> PathBuf {
    if let Some(d) = LIBRARY_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return d;
    }
    if let Some(d) = std::env::var_os("QASSA_LIBRARY_DIR") {
        return d.into();
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/library")
}

/// A library file's text, if the name is safe and the file is there.
pub fn read_file(file: &str) -> Option<String> {
    if !qassa_timeline::is_library_path(file) {
        return None;
    }
    std::fs::read_to_string(library_dir().join(file)).ok()
}

/// Escapes text for SVG.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The text an SVG holds, with its escapes turned back into letters.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|&e| e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let letter = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if name.starts_with("#x") || name.starts_with("#X") => u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32),
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match letter {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A number attribute of an SVG tag (`name="12.5"`).
fn attr(tag: &str, name: &str) -> Option<f32> {
    let key = format!(" {name}=\"");
    let at = tag.find(&key)? + key.len();
    tag[at..].split('"').next()?.trim().parse().ok()
}

/// Sets (or adds) an attribute of the first tag in `tag`.
fn set_attr(tag: &str, name: &str, value: &str) -> String {
    let key = format!(" {name}=\"");
    if let Some(at) = tag.find(&key) {
        let from = at + key.len();
        let to = from + tag[from..].find('"').unwrap_or(0);
        format!("{}{}{}", &tag[..from], value, &tag[to..])
    } else {
        let end = tag.rfind('>').unwrap_or(tag.len());
        let end = if tag[..end].ends_with('/') { end - 1 } else { end };
        format!("{} {name}=\"{value}\"{}", &tag[..end], &tag[end..])
    }
}

/// How words fit a field: the size to draw them at, and the lines.
pub fn fit_words(text: &str, field: Option<&OverlayField>, size: f32) -> (f32, Vec<String>) {
    let text = text.trim();
    let (lines, w, max_size) = match field {
        Some(f) if f.w > 0.0 => (f.max_lines.max(1), f.w, if f.size > 0.0 { f.size } else { size }),
        _ => (1, 0.0, size),
    };
    let mut out = vec![text.to_string()];
    if lines >= 2 && w > 0.0 && width_of(text, max_size) > w {
        // Two lines, broken at the space nearest the middle.
        let mid = text.chars().count() / 2;
        let spaces: Vec<usize> = text.char_indices().filter(|(_, c)| *c == ' ').map(|(i, _)| i).collect();
        if let Some(&at) = spaces.iter().min_by_key(|&&i| text[..i].chars().count().abs_diff(mid)) {
            out = vec![text[..at].trim().to_string(), text[at..].trim().to_string()];
        }
    }
    let widest = out.iter().map(|l| width_of(l, max_size)).fold(0.0, f32::max);
    let size = if w > 0.0 && widest > w { max_size * w / widest } else { max_size };
    (size.max(max_size * 0.3), out)
}

/// About how wide words are at `size` in Cairo ExtraBold.
fn width_of(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| {
            if c == ' ' {
                0.3
            } else if c.is_ascii_uppercase() {
                0.68
            } else {
                0.56
            }
        })
        .sum::<f32>()
        * size
}

/// The SVG `font-family` for the project's font: it first, Cairo if missing.
fn family_list(font: Option<&str>) -> String {
    match font.map(|f| f.replace(['\'', '"', '<', '>', '&'], "")).filter(|f| !f.trim().is_empty()) {
        Some(f) => format!("'{}', Cairo, sans-serif", f.trim()),
        None => "Cairo".to_string(),
    }
}

/// The SVG with the brand colour and the words filled in. `font` (the
/// project's font for words) replaces the family of the filled-in words.
pub fn fill_svg(svg: &str, texts: &std::collections::BTreeMap<String, String>, fields: &[OverlayField], accent: Option<&str>, font: Option<&str>) -> String {
    let mut out = String::with_capacity(svg.len() + 256);
    let mut rest = svg;
    // The root's colour paints everything drawn in `currentColor`.
    if let (Some(accent), Some(start)) = (accent, rest.find("<svg")) {
        let end = start + rest[start..].find('>').unwrap_or(0) + 1;
        out.push_str(&rest[..start]);
        out.push_str(&set_attr(&rest[start..end], "color", accent));
        rest = &rest[end..];
    }
    while let Some(at) = rest.find("<text") {
        let tag_end = at + rest[at..].find('>').map(|i| i + 1).unwrap_or(rest.len() - at);
        let tag = &rest[at..tag_end];
        let field = tag.split("data-field=\"").nth(1).and_then(|s| s.split('"').next()).map(str::to_string);
        let close = rest[tag_end..].find("</text>").map(|i| tag_end + i);
        match (field, close) {
            (Some(id), Some(close)) => {
                let text = texts.get(&id).cloned().unwrap_or_else(|| unescape(&rest[tag_end..close]));
                let size = attr(tag, "font-size").unwrap_or(48.0);
                let (fit, lines) = fit_words(&text, fields.iter().find(|f| f.id == id), size);
                out.push_str(&rest[..at]);
                let tag = set_attr(tag, "font-size", &format!("{fit:.1}"));
                let tag = if font.is_some() { set_attr(&tag, "font-family", &family_list(font)) } else { tag };
                out.push_str(&tag);
                if lines.len() == 1 {
                    out.push_str(&escape(&lines[0]));
                } else {
                    let x = attr(&tag, "x").unwrap_or(0.0);
                    let n = lines.len() as f32;
                    for (i, l) in lines.iter().enumerate() {
                        let dy = if i == 0 { -(n - 1.0) * 0.6 } else { 1.2 };
                        out.push_str(&format!("<tspan x=\"{x}\" dy=\"{dy}em\">{}</tspan>", escape(l)));
                    }
                }
                out.push_str("</text>");
                rest = &rest[close + "</text>".len()..];
            }
            _ => {
                out.push_str(&rest[..tag_end]);
                rest = &rest[tag_end..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// What a library item is, from the manifest: its file and text fields.
#[derive(Clone, Debug, Default)]
struct ItemInfo {
    file: String,
    fields: Vec<OverlayField>,
}

fn manifest() -> Arc<HashMap<String, ItemInfo>> {
    static MANIFEST: std::sync::OnceLock<Mutex<(PathBuf, Arc<HashMap<String, ItemInfo>>)>> = std::sync::OnceLock::new();
    // Read once per library folder.
    let cell = MANIFEST.get_or_init(|| Mutex::new((PathBuf::new(), Arc::new(HashMap::new()))));
    let dir = library_dir();
    let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    if guard.0 != dir {
        let items = read_file("manifest.json").and_then(|s| serde_json::from_str::<Value>(&s).ok()).map(|v| parse_manifest(&v)).unwrap_or_default();
        *guard = (dir, Arc::new(items));
    }
    guard.1.clone()
}

fn parse_manifest(v: &Value) -> HashMap<String, ItemInfo> {
    let mut out = HashMap::new();
    for item in v["items"].as_array().into_iter().flatten() {
        let (Some(id), Some(file)) = (item["id"].as_str(), item["file"].as_str()) else { continue };
        let fields = item["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| {
                Some(OverlayField {
                    id: f["id"].as_str()?.to_string(),
                    max_lines: f["maxLines"].as_u64().unwrap_or(1).min(4) as u8,
                    w: f["box"]["w"].as_f64().unwrap_or(0.0) as f32,
                    size: f["size"].as_f64().unwrap_or(0.0) as f32,
                })
            })
            .collect();
        out.insert(id.to_string(), ItemInfo { file: file.to_string(), fields });
    }
    out
}

/// An eased value between keyframes.
fn ease(name: Option<&str>, p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    match name {
        Some("outCubic") => 1.0 - (1.0 - p).powi(3),
        Some("inCubic") => p.powi(3),
        Some("inOutCubic") => {
            if p < 0.5 {
                4.0 * p.powi(3)
            } else {
                1.0 - (-2.0 * p + 2.0).powi(3) / 2.0
            }
        }
        Some("outBack") => {
            let c = 1.70158f32;
            1.0 + (c + 1.0) * (p - 1.0).powi(3) + c * (p - 1.0).powi(2)
        }
        _ => p,
    }
}

/// A layer property at `t` seconds: held before the first keyframe that has
/// it and after the last, eased between.
pub fn keyframe_value(keys: &[Value], name: &str, t: f32, default: f32) -> f32 {
    let with: Vec<(f32, f32, Option<&str>)> =
        keys.iter().filter_map(|k| Some((k["t"].as_f64()? as f32, k[name].as_f64()? as f32, k["ease"].as_str()))).collect();
    let Some(first) = with.first() else { return default };
    if t <= first.0 {
        return first.1;
    }
    for w in with.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.0 {
            let p = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 1.0 };
            return a.1 + (b.1 - a.1) * ease(b.2, p);
        }
    }
    with.last().map(|l| l.1).unwrap_or(default)
}

fn colour_of(v: &Value, accent: &str) -> String {
    match v.as_str() {
        Some("accent") | None => accent.to_string(),
        Some(c) if c.starts_with('#') && c.len() <= 9 && c[1..].chars().all(|x| x.is_ascii_hexdigit()) => c.to_string(),
        Some(_) => accent.to_string(),
    }
}

/// An SVG picture placed inside another: its root becomes a nested `<svg>`
/// of the given box.
fn nested(svg: &str, x: f32, y: f32, w: f32, h: f32) -> String {
    let Some(start) = svg.find("<svg") else { return String::new() };
    let end = start + svg[start..].find('>').unwrap_or(0) + 1;
    let mut root = svg[start..end].to_string();
    for (k, v) in [("x", x), ("y", y), ("width", w), ("height", h)] {
        root = set_attr(&root, k, &format!("{v:.2}"));
    }
    let body = &svg[end..];
    // Titles show as tooltips nowhere here; drop the XML prologue if any.
    format!("{root}{body}")
}

/// The size (width, height) an SVG asks for, from its viewBox.
fn svg_size(svg: &str) -> (f32, f32) {
    let root = svg.find("<svg").map(|s| &svg[s..s + svg[s..].find('>').unwrap_or(0)]).unwrap_or("");
    if let Some(vb) = root.split("viewBox=\"").nth(1).and_then(|s| s.split('"').next()) {
        let n: Vec<f32> = vb.split([' ', ',']).filter_map(|x| x.parse().ok()).collect();
        if n.len() == 4 && n[2] > 0.0 && n[3] > 0.0 {
            return (n[2], n[3]);
        }
    }
    (attr(root, "width").unwrap_or(100.0), attr(root, "height").unwrap_or(100.0))
}

/// One frame of an intro or outro template, as an SVG of `w` × `h`, its
/// words in `font` (None: Cairo).
pub fn template_frame(template: &Value, o: &Overlay, t: f32, w: f32, h: f32, accent: &str, font: Option<&str>) -> String {
    let short = w.min(h);
    let mut svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">");
    let bg = &template["background"];
    if bg["type"].as_str() == Some("colour") {
        svg.push_str(&format!("<rect width=\"{w}\" height=\"{h}\" fill=\"{}\"/>", colour_of(&bg["colour"], accent)));
    }
    let defaults: HashMap<&str, &str> =
        template["fields"].as_array().into_iter().flatten().filter_map(|f| Some((f["id"].as_str()?, f["default"]["en"].as_str().unwrap_or("")))).collect();
    let text_of = |id: &str| o.texts.get(id).map(String::as_str).or_else(|| defaults.get(id).copied()).unwrap_or("").to_string();
    let lib = manifest();
    let family = family_list(font);
    for layer in template["layers"].as_array().into_iter().flatten() {
        let keys: &[Value] = layer["keyframes"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let opacity = keyframe_value(keys, "opacity", t, 1.0).clamp(0.0, 1.0);
        let scale = keyframe_value(keys, "scale", t, 1.0).max(0.0);
        let x = keyframe_value(keys, "x", t, layer["x"].as_f64().unwrap_or(0.5) as f32);
        let y = keyframe_value(keys, "y", t, layer["y"].as_f64().unwrap_or(0.5) as f32);
        let jitter = keyframe_value(keys, "xJitter", t, 0.0);
        // A steady shake, the same on every run.
        let shake = if jitter > 0.0 { (t * 97.0).sin() * jitter * w } else { 0.0 };
        if opacity <= 0.001 || scale <= 0.001 {
            continue;
        }
        let (cx, cy) = (x * w + shake, y * h);
        let open = format!("<g opacity=\"{opacity:.3}\" transform=\"translate({cx:.1} {cy:.1}) scale({scale:.3}) translate({:.1} {:.1})\">", -cx, -cy);
        if let Some(field) = layer["text"].as_str() {
            let size = layer["fontSize"].as_f64().unwrap_or(0.06) as f32 * short;
            let words = text_of(field);
            let (size, lines) = fit_words(&words, Some(&OverlayField { id: field.into(), max_lines: 2, w: w * 0.9, size }), size);
            let colour = colour_of(&layer["colour"], accent);
            let text = |fill: &str, dx: f32, alpha: f32| -> String {
                let mut svg = String::new();
                svg.push_str(&format!(
                    "<text x=\"{:.1}\" y=\"{cy:.1}\" font-family=\"{family}\" font-weight=\"800\" font-size=\"{size:.1}\" text-anchor=\"middle\" dominant-baseline=\"central\" fill=\"{fill}\" fill-opacity=\"{alpha}\">",
                    cx + dx
                ));
                let n = lines.len() as f32;
                for (i, l) in lines.iter().enumerate() {
                    let dy = if i == 0 { -(n - 1.0) * 0.6 } else { 1.2 };
                    svg.push_str(&format!("<tspan x=\"{:.1}\" dy=\"{dy}em\">{}</tspan>", cx + dx, escape(l)));
                }
                svg.push_str("</text>");
                svg
            };
            svg.push_str(&open);
            if layer["effect"].as_str() == Some("rgbSplit") && jitter > 0.0 {
                svg.push_str(&text("#ff2e63", -size * 0.06, 0.7));
                svg.push_str(&text("#08d9d6", size * 0.06, 0.7));
            }
            svg.push_str(&text(&colour, 0.0, 1.0));
            svg.push_str("</g>");
        } else if let Some(id) = layer["ref"].as_str() {
            let Some(info) = lib.get(id) else { continue };
            let Some(source) = read_cached(&info.file) else { continue };
            // Bound fields take the template's words.
            let mut texts = std::collections::BTreeMap::new();
            for (theirs, ours) in layer["bind"].as_object().into_iter().flatten() {
                if let Some(ours) = ours.as_str() {
                    texts.insert(theirs.clone(), text_of(ours));
                }
            }
            let colour = colour_of(&layer["colour"], accent);
            let filled = fill_svg(&source, &texts, &info.fields, Some(&colour), font);
            let (sw, sh) = svg_size(&filled);
            let bw = layer["size"].as_f64().unwrap_or(0.3) as f32 * short;
            let bh = bw * sh / sw;
            svg.push_str(&open);
            svg.push_str(&nested(&filled, cx - bw / 2.0, cy - bh / 2.0, bw, bh));
            svg.push_str("</g>");
        }
        // Brand pictures and slots are added by the editor later on.
    }
    svg.push_str("</svg>");
    svg
}

/// How far an overlay has come in and how big it is at `t` (alpha, scale).
pub fn entrance(o: &Overlay, t: Time) -> (f32, f32) {
    let since = (t - o.start).as_seconds() as f32;
    let left = (o.end() - t).as_seconds() as f32;
    // Cards and templates cut in (templates move on their own); smaller
    // items are already half there on their first frame, so a still picture
    // at their start shows them.
    let fade_in = if o.full || o.file.ends_with(".json") { 1.0 } else { 0.4 + 0.6 * (since / FADE).clamp(0.0, 1.0) };
    let alpha = fade_in * (left / FADE).clamp(0.0, 1.0);
    let scale = if o.full {
        1.0
    } else {
        // A small pop: 85% to a touch over full size, then settling.
        let p = (since / 0.3).clamp(0.0, 1.0);
        let c = 1.70158f32;
        0.85 + 0.15 * (1.0 + (c + 1.0) * (p - 1.0).powi(3) + c * (p - 1.0).powi(2))
    };
    (alpha, scale)
}

pub(crate) struct OverlayPainter {
    options: usvg::Options<'static>,
    /// Pictures by (filled SVG, width, height): items that don't move.
    cache: HashMap<(u64, u32, u32), Option<(u32, u32, Vec<u8>)>>,
    /// Filled pictures by what went in: (SVG, its hash, width, height).
    filled: HashMap<u64, (Arc<str>, u64, f32, f32)>,
    templates: HashMap<String, Option<Arc<Value>>>,
    /// The downloaded fonts' generation the fonts were loaded at.
    generation: u64,
}

impl Default for OverlayPainter {
    fn default() -> OverlayPainter {
        let generation = crate::fonts::generation();
        let options = usvg::Options { font_family: "Cairo".into(), fontdb: Arc::new(font_db()), ..usvg::Options::default() };
        OverlayPainter { options, cache: HashMap::new(), filled: HashMap::new(), templates: HashMap::new(), generation }
    }
}

/// Cairo and every downloaded font.
pub(crate) fn font_db() -> usvg::fontdb::Database {
    let mut db = usvg::fontdb::Database::new();
    db.load_font_data(crate::captions::FONT.to_vec());
    crate::fonts::load_into(&mut db);
    db.set_sans_serif_family("Cairo");
    db
}

impl OverlayPainter {
    /// Loads the fonts again after one was downloaded.
    fn refresh_fonts(&mut self) {
        let now = crate::fonts::generation();
        if now != self.generation {
            self.generation = now;
            self.options.fontdb = Arc::new(font_db());
            self.cache.clear();
        }
    }

    fn source(&mut self, file: &str) -> Option<Arc<str>> {
        read_cached(file)
    }

    fn template(&mut self, file: &str) -> Option<Arc<Value>> {
        self.templates.entry(file.to_string()).or_insert_with(|| read_file(file).and_then(|s| serde_json::from_str(&s).ok()).map(Arc::new)).clone()
    }

    /// An SVG turned into premultiplied pixels of `w` × `h`, the picture
    /// scaled by `k` and moved by (`dx`, `dy`).
    fn raster(&self, svg: &str, w: u32, h: u32, k: f32, dx: f32, dy: f32) -> Option<(u32, u32, Vec<u8>)> {
        let tree = usvg::Tree::from_str(svg, &self.options).ok()?;
        let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
        resvg::render(&tree, tiny_skia::Transform::from_row(k, 0.0, 0.0, k, dx, dy), &mut pixmap.as_mut());
        Some((w.max(1), h.max(1), pixmap.take()))
    }

    /// Like `raster`, the picture `size` across turned by `angle` degrees
    /// in the middle of a `bounds` box.
    fn raster_turned(&self, svg: &str, bounds: (u32, u32), size: (u32, u32), k: f32, angle: f32) -> Option<(u32, u32, Vec<u8>)> {
        let tree = usvg::Tree::from_str(svg, &self.options).ok()?;
        let (bw, bh) = (bounds.0.max(1), bounds.1.max(1));
        let mut pixmap = tiny_skia::Pixmap::new(bw, bh)?;
        let (dx, dy) = ((bw as f32 - size.0 as f32) / 2.0, (bh as f32 - size.1 as f32) / 2.0);
        let turn = tiny_skia::Transform::from_scale(k, k).post_translate(dx, dy).post_rotate_at(angle, bw as f32 / 2.0, bh as f32 / 2.0);
        resvg::render(&tree, turn, &mut pixmap.as_mut());
        Some((bw, bh, pixmap.take()))
    }

    /// Draws an item; its words are in `font` (the project's font for
    /// words; None or missing: Cairo).
    pub(crate) fn paint(&mut self, canvas: &mut RgbaFrame, o: &Overlay, t: Time, brand_accent: Option<[u8; 3]>, font: Option<&str>) {
        let (alpha, scale) = entrance(o, t);
        if alpha <= 0.0 {
            return;
        }
        self.refresh_fonts();
        let accent = match brand_accent {
            Some([r, g, b]) if !o.fixed_colours => format!("#{r:02x}{g:02x}{b:02x}"),
            _ => LIBRARY_ACCENT.to_string(),
        };
        let (cw, ch) = (canvas.width, canvas.height);
        if o.file.ends_with(".json") {
            let Some(template) = self.template(&o.file) else { return };
            let svg = template_frame(&template, o, (t - o.start).as_seconds() as f32, cw as f32, ch as f32, &accent, font);
            if let Some((w, h, px)) = self.raster(&svg, cw, ch, 1.0, 0.0, 0.0) {
                blend(canvas, 0, 0, w, h, &px, alpha);
            }
            return;
        }
        let Some(source) = self.source(&o.file) else { return };
        let accent = (!o.fixed_colours).then_some(accent.as_str());
        // The filled picture is made once per set of words, colour and font.
        let ask = {
            use std::hash::{Hash, Hasher};
            let mut s = std::collections::hash_map::DefaultHasher::new();
            (&o.file, &o.texts, accent, font).hash(&mut s);
            for f in &o.fields {
                (&f.id, f.max_lines, f.w.to_bits(), f.size.to_bits()).hash(&mut s);
            }
            s.finish()
        };
        if self.filled.len() > 128 {
            self.filled.clear();
        }
        let (svg, hash, sw, sh) = self
            .filled
            .entry(ask)
            .or_insert_with(|| {
                use std::hash::{Hash, Hasher};
                let svg = fill_svg(&source, &o.texts, &o.fields, accent, font);
                let (sw, sh) = svg_size(&svg);
                let mut s = std::collections::hash_map::DefaultHasher::new();
                svg.hash(&mut s);
                (Arc::from(svg), s.finish(), sw, sh)
            })
            .clone();
        let key_of = |w: u32, h: u32| (hash, w, h);
        if o.full {
            // Fills the frame, cut to fit (cover).
            let k = (cw as f32 / sw).max(ch as f32 / sh);
            let (dx, dy) = ((cw as f32 - sw * k) / 2.0, (ch as f32 - sh * k) / 2.0);
            let key = key_of(cw, ch);
            if !self.cache.contains_key(&key) {
                let r = self.raster(&svg, cw, ch, k, dx, dy);
                self.trim_cache();
                self.cache.insert(key, r);
            }
            if let Some(Some((w, h, px))) = self.cache.get(&key) {
                blend(canvas, 0, 0, *w, *h, px, alpha);
            }
            return;
        }
        let m = crate::animate::motion(o.animate, (t - o.start).as_seconds() as f32);
        let angle = crate::animate::step(m.angle);
        let w = (o.size * cw as f32 * scale * m.scale).round().clamp(2.0, 4096.0) as u32;
        let h = (w as f32 * sh / sw).round().clamp(2.0, 4096.0) as u32;
        // Turned, it sits in a box that holds its corners.
        let (bw, bh) = if angle == 0 {
            (w, h)
        } else {
            let (sin, cos) = (angle as f32).to_radians().sin_cos();
            let (fw, fh) = (w as f32, h as f32);
            ((fw * cos.abs() + fh * sin.abs()).ceil() as u32, (fw * sin.abs() + fh * cos.abs()).ceil() as u32)
        };
        let (k0, k1, _) = key_of(w, h);
        let key = (k0 ^ (angle as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15), k1, bh);
        if !self.cache.contains_key(&key) {
            let k = w as f32 / sw;
            let r = if angle == 0 { self.raster(&svg, w, h, k, 0.0, 0.0) } else { self.raster_turned(&svg, (bw, bh), (w, h), k, angle as f32) };
            self.trim_cache();
            self.cache.insert(key, r);
        }
        if let Some(Some((w, h, px))) = self.cache.get(&key) {
            let item = o.size * cw as f32;
            let x0 = (o.x * cw as f32 + m.dx * item - *w as f32 / 2.0).round() as i64;
            let y0 = (o.y * ch as f32 + m.dy * item - *h as f32 / 2.0).round() as i64;
            blend(canvas, x0, y0, *w, *h, px, alpha);
        }
    }

    /// Keeps the pictures under about 256 MB (a 4K card is 33 MB).
    fn trim_cache(&mut self) {
        let bytes: usize = self.cache.values().flatten().map(|(_, _, px)| px.len()).sum();
        if self.cache.len() > 256 || bytes > 256 << 20 {
            self.cache.clear();
        }
    }
}

/// Lays premultiplied pixels over the canvas at (`x0`, `y0`).
fn blend(canvas: &mut RgbaFrame, x0: i64, y0: i64, w: u32, h: u32, px: &[u8], alpha: f32) {
    let (cw, ch) = (canvas.width as i64, canvas.height as i64);
    for row in 0..h as i64 {
        let y = y0 + row;
        if y < 0 || y >= ch {
            continue;
        }
        for col in 0..w as i64 {
            let x = x0 + col;
            if x < 0 || x >= cw {
                continue;
            }
            let p = &px[((row * w as i64 + col) * 4) as usize..][..4];
            if p[3] == 0 {
                continue;
            }
            let a = p[3] as f32 / 255.0 * alpha;
            let o = &mut canvas.data[((y * cw + x) * 4) as usize..][..3];
            for c in 0..3 {
                o[c] = (p[c] as f32 * alpha + o[c] as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_own_words_are_not_escaped_twice() {
        assert_eq!(unescape("We&#x27;ll be &amp; &lt;back&gt; &#39;x&#39; & co"), "We'll be & <back> 'x' & co");
        let svg = r#"<svg viewBox="0 0 100 20"><text data-field="t" font-size="10">We&#x27;ll be right back</text></svg>"#;
        let out = fill_svg(svg, &Default::default(), &[], None, None);
        assert!(!out.contains("&amp;#x27;"), "{out}");
    }

    #[test]
    fn words_go_into_their_field_and_shrink_to_fit() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50" color="#ff7a45"><text data-field="name" x="10" y="20" font-size="40">Sara</text><text x="1" y="1">fixed</text></svg>"##;
        let mut texts = std::collections::BTreeMap::new();
        texts.insert("name".to_string(), "A very long name <b>".to_string());
        let fields = vec![OverlayField { id: "name".into(), max_lines: 1, w: 200.0, size: 40.0 }];
        let out = fill_svg(svg, &texts, &fields, Some("#123456"), None);
        assert!(out.contains("color=\"#123456\""));
        assert!(out.contains("A very long name &lt;b&gt;</text>"));
        assert!(out.contains(">fixed</text>"));
        let size = attr(&out[out.find("data-field").unwrap() - 6..], "font-size").unwrap();
        assert!(size < 40.0 && size > 10.0, "{size}");
        assert!(!out.contains("font-family"));
        let picked = fill_svg(svg, &texts, &fields, None, Some("Amiri"));
        assert!(picked.contains("data-field=\"name\" x=\"10\" y=\"20\" font-size=") && picked.contains("font-family=\"'Amiri', Cairo, sans-serif\""));
        assert_eq!(picked.matches("font-family").count(), 1, "only filled-in words change font");
    }

    #[test]
    fn long_words_wrap_onto_two_lines_where_allowed() {
        let f = OverlayField { id: "t".into(), max_lines: 2, w: 300.0, size: 40.0 };
        let (size, lines) = fit_words("one two three four five six", Some(&f), 40.0);
        assert_eq!(lines.len(), 2);
        assert!(size <= 40.0);
        let (_, one) = fit_words("short", Some(&f), 40.0);
        assert_eq!(one, vec!["short"]);
    }

    #[test]
    fn keyframes_ease_and_hold() {
        let keys: Vec<Value> = serde_json::from_str(r#"[{"t":0,"opacity":0},{"t":1,"opacity":1,"ease":"outCubic"}]"#).unwrap();
        assert_eq!(keyframe_value(&keys, "opacity", -1.0, 1.0), 0.0);
        assert!(keyframe_value(&keys, "opacity", 0.5, 1.0) > 0.5);
        assert_eq!(keyframe_value(&keys, "opacity", 2.0, 0.0), 1.0);
        assert_eq!(keyframe_value(&keys, "scale", 0.5, 1.0), 1.0);
    }

    #[test]
    fn every_library_item_draws() {
        let v: Value = serde_json::from_str(&read_file("manifest.json").expect("library")).unwrap();
        let mut painter = OverlayPainter::default();
        let mut drawn = 0;
        for item in v["items"].as_array().unwrap() {
            let file = item["file"].as_str().unwrap();
            if !(file.ends_with(".svg") || (file.ends_with(".json") && (file.starts_with("intros/") || file.starts_with("outros/")))) {
                continue;
            }
            let kind = item["kind"].as_str().unwrap();
            let full = matches!(kind, "card" | "intro" | "outro");
            let o = Overlay {
                id: "o".into(),
                item: item["id"].as_str().unwrap().into(),
                file: file.into(),
                x: 0.5,
                y: 0.5,
                size: 0.6,
                start: Time::ZERO,
                duration: Time::from_seconds(3.0),
                texts: Default::default(),
                full,
                fixed_colours: false,
                fields: Vec::new(),
                animate: None,
            };
            let mut canvas = RgbaFrame { width: 180, height: 320, data: vec![90; 180 * 320 * 4], time: Time::ZERO };
            // A font that is not there falls back to Cairo.
            painter.paint(&mut canvas, &o, Time::from_seconds(1.5), Some([0, 200, 0]), Some("Not A Real Font"));
            assert!(canvas.data.iter().any(|&p| p != 90), "{file} drew nothing");
            drawn += 1;
        }
        assert_eq!(drawn, 67, "every shape, holder, card, call to action, sticker, intro and outro");
    }
}
