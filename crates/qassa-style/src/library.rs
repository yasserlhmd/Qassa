//! Library items a style can end on (outros and calls to action), read
//! from the library's manifest built into the program, and placed the way
//! the Library panel places them.

use qassa_timeline::{Id, Overlay, OverlayField, Time, Timeline, TICKS_PER_SECOND};
use serde_json::Value;
use std::sync::OnceLock;

const MANIFEST: &str = include_str!("../../../assets/library/manifest.json");

fn items() -> &'static [Value] {
    static ITEMS: OnceLock<Vec<Value>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        let manifest: Value = serde_json::from_str(MANIFEST).expect("the built-in library manifest is valid");
        manifest.get("items").and_then(Value::as_array).cloned().unwrap_or_default()
    })
}

/// A library item by id.
pub fn item(id: &str) -> Option<&'static Value> {
    items().iter().find(|i| i.get("id").and_then(Value::as_str) == Some(id))
}

/// True for an item a video can end on.
pub fn is_ending(id: &str) -> bool {
    item(id).and_then(|i| i.get("kind")).and_then(Value::as_str).is_some_and(|k| k == "outro" || k == "cta")
}

/// The item's name in `lang`.
pub fn name(id: &str, lang: &str) -> Option<&'static str> {
    let n = item(id)?.get("name")?;
    n.get(lang).or_else(|| n.get("en")).and_then(Value::as_str)
}

/// The item placed at the end of the video as a library overlay with id
/// `id`, its words in `lang` (the brand's handle where it asks for one).
pub fn ending_overlay(tl: &Timeline, item_id: &str, id: Id, lang: &str) -> Option<Overlay> {
    let it = item(item_id)?;
    let kind = it.get("kind")?.as_str()?;
    if kind != "outro" && kind != "cta" {
        return None;
    }
    let file = it.get("file")?.as_str()?.to_string();
    let seconds = it.get("durationSec").and_then(Value::as_f64).unwrap_or(3.0);
    let want = Time((seconds * TICKS_PER_SECOND as f64).round() as i64);
    let end = tl.duration();
    let (start, duration) = if end <= Time::ZERO {
        (Time::ZERO, want)
    } else {
        let duration = want.min(end);
        (end - duration, duration)
    };
    let (x, y, size, full) = if kind == "outro" { (0.5, 0.5, 1.0, true) } else { (0.5, 0.78, 0.5, false) };
    let mut texts = std::collections::BTreeMap::new();
    let mut fields = Vec::new();
    for f in it.get("fields").and_then(Value::as_array).into_iter().flatten() {
        let Some(fid) = f.get("id").and_then(Value::as_str) else { continue };
        let default = f.get("default");
        let mut words = default.and_then(|d| d.get(lang).or_else(|| d.get("en"))).and_then(Value::as_str).unwrap_or("").to_string();
        if f.get("from").and_then(Value::as_str) == Some("brand.handle") {
            if let Some(b) = tl.brand.as_ref().filter(|b| !b.handle.trim().is_empty()) {
                words = b.handle.clone();
            }
        }
        texts.insert(fid.to_string(), words);
        let num = |v: Option<&Value>| v.and_then(Value::as_f64).unwrap_or(0.0) as f32;
        fields.push(OverlayField {
            id: fid.to_string(),
            max_lines: f.get("maxLines").and_then(Value::as_u64).unwrap_or(1).min(255) as u8,
            w: num(f.get("box").and_then(|b| b.get("w"))),
            size: num(f.get("size")),
        });
    }
    let fixed_colours = it.get("theme").and_then(Value::as_str) == Some("fixed");
    Some(Overlay { id, item: item_id.to_string(), file, x, y, size, start, duration, texts, full, fixed_colours, fields, animate: None })
}
