//! The variant grid (hooks × lengths × shapes) with clear file names, a
//! caption per platform, and each platform's safe zone for text.

use crate::brief::{AdBrief, Owner, Placement};
use crate::card::ProductCard;
use crate::check::TIKTOK_CAPTION_MAX;
use crate::plan::{library, Angle, Hook};
use crate::text::{cut, is_arabic};
use crate::Lang;
use serde::{Deserialize, Serialize};

/// The export shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    /// 9:16, 1080×1920: TikTok, Reels, Stories, Shorts.
    Tall9x16,
    /// 4:5, 1080×1350: the Facebook and Instagram feed.
    Feed4x5,
    /// 1:1, 1080×1080.
    Square,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Tall9x16, Shape::Feed4x5, Shape::Square];

    /// Width and height in pixels.
    pub fn size(self) -> (u32, u32) {
        match self {
            Shape::Tall9x16 => (1080, 1920),
            Shape::Feed4x5 => (1080, 1350),
            Shape::Square => (1080, 1080),
        }
    }

    /// "9x16", "4x5" or "1x1", as in file names.
    pub fn tag(self) -> &'static str {
        match self {
            Shape::Tall9x16 => "9x16",
            Shape::Feed4x5 => "4x5",
            Shape::Square => "1x1",
        }
    }

    /// The shape a placement wants.
    pub fn for_placement(p: Placement) -> Shape {
        match p {
            Placement::Feed => Shape::Feed4x5,
            _ => Shape::Tall9x16,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    /// Such as "Hydro-Bottle_ProblemFix_Hook2_15s_9x16.mp4".
    pub file_name: String,
    pub hook_id: String,
    pub seconds: u32,
    pub shape: Shape,
    pub width: u32,
    pub height: u32,
}

/// Every hook × length × shape, in that order. Hooks are numbered by their
/// place in the angle (the "Hook 2" the user saw); hooks from "another
/// hook" are numbered after them.
pub fn grid(product: &str, angle: &Angle, hooks: &[&Hook], lengths: &[u32], shapes: &[Shape]) -> Vec<Variant> {
    let product = file_part(product, 40).unwrap_or_else(|| "Ad".into());
    let angle_part = pascal(&angle.id);
    let mut extra = angle.hooks.len();
    let mut out: Vec<Variant> = Vec::new();
    for hook in hooks {
        let number = match angle.hooks.iter().position(|h| h.id == hook.id) {
            Some(i) => i + 1,
            None => {
                extra += 1;
                extra
            }
        };
        for &seconds in lengths {
            for &shape in shapes {
                let mut file_name = format!("{product}_{angle_part}_Hook{number}_{seconds}s_{}.mp4", shape.tag());
                let mut n = 2;
                while out.iter().any(|v| v.file_name == file_name) {
                    file_name = format!("{product}_{angle_part}_Hook{number}_{seconds}s_{}_{n}.mp4", shape.tag());
                    n += 1;
                }
                let (width, height) = shape.size();
                out.push(Variant { file_name, hook_id: hook.id.clone(), seconds, shape, width, height });
            }
        }
    }
    out
}

/// A name safe in a file name on every system: letters and digits of any
/// script, words joined with "-", nothing else.
fn file_part(text: &str, max: usize) -> Option<String> {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if (c.is_whitespace() || matches!(c, '-' | '_' | '.' | '/' | '\\' | ':' | '|' | '+' | '&')) && !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_end_matches('-').chars().take(max).collect::<String>().trim_end_matches('-').to_owned();
    (!out.is_empty()).then_some(out)
}

/// "problemFix" becomes "ProblemFix".
fn pascal(id: &str) -> String {
    let clean = file_part(id, 40).unwrap_or_else(|| "Angle".into());
    clean.split('-').map(capitalise).collect()
}

/// A hashtag from the product name: "#HydroBottle", "#عطر_العود".
fn hashtag(name: &str) -> Option<String> {
    let words: Vec<String> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect();
    if words.is_empty() {
        return None;
    }
    let arabic = name.chars().any(is_arabic);
    let joined = if arabic { words.join("_") } else { words.iter().map(|w| capitalise(w)).collect() };
    let tag: String = joined.chars().take(30).collect();
    Some(format!("#{}", tag.trim_end_matches('_')))
}

/// A caption for one platform in `lang`. TikTok's stays under 100
/// characters; "#ad" / "#إعلان" comes first when it is for a brand.
pub fn caption(card: &ProductCard, brief: &AdBrief, platform: Placement, lang: Lang) -> String {
    let words = &library(lang).caption;
    let product = card.short_name();
    let paid = (brief.owner == Owner::Brand).then(|| lang.pick("#إعلان", "#ad").to_owned());
    let benefits: Vec<String> = brief
        .difference
        .iter()
        .cloned()
        .chain(card.benefits.iter().map(|b| b.text.clone()))
        .map(|b| cut(b.trim().trim_end_matches('.'), 70))
        .filter(|b| !b.is_empty())
        .collect();
    let tag = product.as_deref().and_then(hashtag);
    let price = card.price.as_ref().filter(|p| p.amount > 0.0).map(|p| format!("{} {}", lang.pick("السعر:", "Price:"), p.display(lang)));
    let offer = brief.offer_text().map(str::to_owned);
    let head = match (&product, benefits.first()) {
        (Some(p), Some(b)) => format!("{p}: {b}"),
        (Some(p), None) => p.clone(),
        (None, Some(b)) => b.clone(),
        (None, None) => words.first_look.clone(),
    };

    match platform {
        Placement::TikTok | Placement::Shorts => {
            let extra_tag = (platform == Placement::Shorts).then(|| "#shorts".to_owned());
            // Drop the least needed parts first, then shorten the head.
            let mut optional: Vec<Option<String>> = vec![offer.map(|o| format!("· {o}")), tag, extra_tag];
            loop {
                let line = join_line(&paid, &head, &optional);
                if line.chars().count() <= TIKTOK_CAPTION_MAX {
                    return line;
                }
                if let Some(slot) = optional.iter_mut().find(|o| o.is_some()) {
                    *slot = None;
                    continue;
                }
                let room = TIKTOK_CAPTION_MAX - paid.as_ref().map_or(0, |p| p.chars().count() + 1);
                return join_line(&paid, &cut(&head, room), &[]);
            }
        }
        Placement::Reels | Placement::Feed => {
            let mut lines = Vec::new();
            let first = match (&paid, &product) {
                (Some(p), Some(name)) => format!("{p} {name}"),
                (Some(p), None) => p.clone(),
                (None, Some(name)) => name.clone(),
                (None, None) => words.first_look.clone(),
            };
            lines.push(first);
            for b in benefits.iter().take(3) {
                lines.push(format!("• {b}"));
            }
            if let Some(o) = offer {
                lines.push(capitalise(&o));
            }
            if let Some(p) = price {
                lines.push(p);
            }
            lines.push(words.order.clone());
            let tags: Vec<String> = tag.into_iter().collect();
            if !tags.is_empty() {
                lines.push(String::new());
                lines.push(tags.join(" "));
            }
            lines.join("\n")
        }
    }
}

fn capitalise(text: &str) -> String {
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn join_line(paid: &Option<String>, head: &str, optional: &[Option<String>]) -> String {
    paid.iter().map(String::as_str).chain(std::iter::once(head)).chain(optional.iter().flatten().map(String::as_str)).collect::<Vec<_>>().join(" ")
}

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The part of the frame that the platform's buttons and captions never
/// cover, as fractions of a 9:16 frame: (top, bottom, left, right).
pub fn safe_margins(placement: Placement) -> (f32, f32, f32, f32) {
    match placement {
        // TikTok on 1080×1920: top 240 px, bottom 660 px, 120 px at the
        // left, and the 180 px button column at the right.
        Placement::TikTok => (240.0 / 1920.0, 660.0 / 1920.0, 120.0 / 1080.0, 180.0 / 1080.0),
        // Reels and Stories: top 14 %, bottom 35 %, 6 % each side. Shorts
        // are close to Reels; Feed uses Reels' zone inside its 9:16 crop.
        Placement::Reels | Placement::Shorts | Placement::Feed => (0.14, 0.35, 0.06, 0.06),
    }
}

/// Where text can go in a `w`×`h` frame. For the feed, Meta can show the
/// video in Reels too, so the Reels zone is laid inside the frame's centred
/// 9:16 crop.
pub fn safe_zone(placement: Placement, w: u32, h: u32) -> Rect {
    let (w, h) = (w as f32, h as f32);
    let (top, bottom, left, right) = safe_margins(placement);
    let (cx, cy, cw, ch) = if placement == Placement::Feed {
        let tall_w = h * 9.0 / 16.0;
        if tall_w <= w {
            ((w - tall_w) / 2.0, 0.0, tall_w, h)
        } else {
            let tall_h = w * 16.0 / 9.0;
            (0.0, (h - tall_h) / 2.0, w, tall_h)
        }
    } else {
        (0.0, 0.0, w, h)
    };
    let x = cx + cw * left;
    let y = (cy + ch * top).max(0.0);
    let bottom_edge = (cy + ch * (1.0 - bottom)).min(h);
    Rect { x, y, width: cw * (1.0 - left - right), height: (bottom_edge - y).max(0.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brief::Dialect;
    use crate::card::{Fact, Price};
    use crate::plan::{plan, Format};

    fn angle_with(ids: &[&str]) -> Angle {
        let hooks = ids
            .iter()
            .map(|id| Hook { id: (*id).into(), family: crate::HookFamily::Problem, spoken: "x".into(), on_screen: "x".into(), first_shot: "x".into() })
            .collect();
        Angle {
            id: "problemFix".into(),
            name: "Problem, then the fix".into(),
            reason: String::new(),
            format: Format::ProblemFix,
            scripts: vec![],
            hooks,
            shots: vec![],
        }
    }

    #[test]
    fn grid_names_and_count() {
        let angle = angle_with(&["a", "b", "c", "d", "e"]);
        let hooks: Vec<&Hook> = angle.hooks.iter().collect();
        let g = grid("Hydro Bottle 750ml", &angle, &hooks, &[15, 30], &[Shape::Tall9x16, Shape::Feed4x5]);
        assert_eq!(g.len(), 20);
        assert_eq!(g[0].file_name, "Hydro-Bottle-750ml_ProblemFix_Hook1_15s_9x16.mp4");
        assert_eq!((g[0].width, g[0].height), (1080, 1920));
        assert_eq!(g[7].file_name, "Hydro-Bottle-750ml_ProblemFix_Hook2_30s_4x5.mp4");
        assert_eq!(g[7].hook_id, "b");
        let names: std::collections::HashSet<_> = g.iter().map(|v| &v.file_name).collect();
        assert_eq!(names.len(), 20);
    }

    #[test]
    fn grid_names_are_safe() {
        let angle = angle_with(&["a", "b"]);
        let extra = Hook { id: "z".into(), ..angle.hooks[0].clone() };
        let hooks = vec![&angle.hooks[1], &extra];
        let g = grid("عطر العود/الملكي: 100 مل?*<>", &angle, &hooks, &[15], &[Shape::Square]);
        assert_eq!(g[0].file_name, "عطر-العود-الملكي-100-مل_ProblemFix_Hook2_15s_1x1.mp4");
        assert_eq!(g[1].file_name, "عطر-العود-الملكي-100-مل_ProblemFix_Hook3_15s_1x1.mp4");
        for v in &g {
            assert!(!v.file_name.contains(['/', '\\', ':', '?', '*', '<', '>', '|', '"', ' ']));
        }
        assert!(grid("../..", &angle, &hooks, &[15], &[Shape::Square])[0].file_name.starts_with("Ad_ProblemFix"));
    }

    #[test]
    fn safe_zone_maths() {
        let t = safe_zone(Placement::TikTok, 1080, 1920);
        assert!((t.x - 120.0).abs() < 0.01 && (t.y - 240.0).abs() < 0.01);
        assert!((t.width - (1080.0 - 120.0 - 180.0)).abs() < 0.01);
        assert!((t.height - (1920.0 - 240.0 - 660.0)).abs() < 0.01);
        let r = safe_zone(Placement::Reels, 1080, 1920);
        assert!((r.x - 64.8).abs() < 0.01 && (r.y - 268.8).abs() < 0.01);
        assert!((r.width - 950.4).abs() < 0.01 && (r.height - 979.2).abs() < 0.01);
        // Half size, same fractions.
        let half = safe_zone(Placement::Reels, 540, 960);
        assert!((half.width * 2.0 - r.width).abs() < 0.01);
        // Feed 4:5: the Reels zone inside the centred 9:16 crop (759.375 wide).
        let f = safe_zone(Placement::Feed, 1080, 1350);
        let crop_w = 1350.0 * 9.0 / 16.0;
        assert!((f.x - ((1080.0 - crop_w) / 2.0 + crop_w * 0.06)).abs() < 0.01);
        assert!((f.width - crop_w * 0.88).abs() < 0.01);
        assert!((f.y - 1350.0 * 0.14).abs() < 0.01 && (f.height - 1350.0 * 0.51).abs() < 0.01);
        for p in Placement::ALL {
            for s in Shape::ALL {
                let (w, h) = s.size();
                let z = safe_zone(p, w, h);
                assert!(z.x >= 0.0 && z.y >= 0.0 && z.x + z.width <= w as f32 + 0.01 && z.y + z.height <= h as f32 + 0.01, "{p:?} {s:?} {z:?}");
            }
        }
    }

    fn card() -> ProductCard {
        ProductCard {
            name: Some(Fact::page("Hydro Bottle 750ml - Matte Black")),
            price: Some(Price { amount: 99.0, currency: "SAR".into() }),
            benefits: vec![
                Fact::page("Keeps drinks cold for 24 hours with double-wall stainless steel and a powder coat that does not sweat"),
                Fact::page("Leak-proof lid"),
            ],
            ..ProductCard::default()
        }
    }

    #[test]
    fn captions_per_platform() {
        let brand = AdBrief { owner: Owner::Brand, offer: Some("Free delivery this week only for new customers".into()), ..AdBrief::default() };
        for lang in [Lang::En, Lang::Ar] {
            for p in [Placement::TikTok, Placement::Shorts] {
                let c = caption(&card(), &brand, p, lang);
                assert!(c.chars().count() <= TIKTOK_CAPTION_MAX, "{c}");
                assert!(c.starts_with(lang.pick("#إعلان", "#ad")), "{c}");
            }
            let reels = caption(&card(), &brand, Placement::Reels, lang);
            assert!(reels.starts_with(lang.pick("#إعلان", "#ad")));
            assert!(reels.contains("#HydroBottle750ml") && reels.contains("• Leak-proof lid"), "{reels}");
            assert!(reels.contains(&card().price.unwrap().display(lang)));
        }
        let mine = AdBrief::default();
        let c = caption(&card(), &mine, Placement::TikTok, Lang::En);
        assert!(!c.contains("#ad"));
        assert!(c.starts_with("Hydro Bottle 750ml:"), "{c}");
        let ar = ProductCard { name: Some(Fact::page("عطر العود الملكي")), ..ProductCard::default() };
        assert_eq!(caption(&ar, &mine, Placement::TikTok, Lang::Ar), "عطر العود الملكي #عطر_العود_الملكي");
        assert!(caption(&ProductCard::default(), &mine, Placement::Feed, Lang::En).starts_with("First look"));
    }

    #[test]
    fn grid_from_a_real_plan() {
        let brief = AdBrief { used_it: Some(false), dialect: Dialect::English, ..AdBrief::default() };
        let p = plan(&card(), &brief, Lang::En);
        let a = &p.angles[0];
        let hooks: Vec<&Hook> = a.hooks.iter().collect();
        let g = grid(&card().short_name().unwrap(), a, &hooks, &[15, 30], &[Shape::Tall9x16, Shape::Feed4x5]);
        assert_eq!(g.len(), 20);
        assert!(g.iter().all(|v| v.file_name.ends_with(".mp4") && v.file_name.contains(&format!("_{}_", pascal(&a.id)))));
    }
}
