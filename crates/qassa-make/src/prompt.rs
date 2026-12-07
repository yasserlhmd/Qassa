//! What the models are asked for, worked out from a scene's own words.
//!
//! - The words are cleaned (numbering, tags, links and emoji out), kept
//!   short, and asked for as a picture with no writing in it: the scene's
//!   words go on top as titles, and made-up letters would look wrong.
//! - In an ad, a picture is a background or a mood only, never the product:
//!   an ad shows the real product from real photos. Words that name the
//!   product (or ask for "the product", "a bottle", ...) are refused, and
//!   every background prompt asks for no product, packaging or logo.
//! - Music is instrumental unless words for singing are given.

use crate::{MakeError, MakeResult};
use serde::{Deserialize, Serialize};

/// How a made picture looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// Like a photograph.
    #[default]
    Photo,
    /// A clean drawing.
    Drawing,
    /// Soft and calm.
    Calm,
    /// Bright and bold.
    Bright,
}

impl Style {
    fn words(self) -> &'static str {
        match self {
            Style::Photo => "realistic photograph, natural light, shallow depth of field",
            Style::Drawing => "clean flat illustration, simple shapes, soft colours",
            Style::Calm => "soft calm photograph, gentle pastel light, lots of empty space",
            Style::Bright => "bright bold photograph, vivid colours, high contrast",
        }
    }
}

/// Never in a picture: letters (titles go on top), watermarks.
const NO_WRITING: &str = "no text, no letters, no writing, no watermark";
/// Never in an ad's background.
const NO_PRODUCT: &str = "background scene only, empty space in the middle, no product, no packaging, no bottle, no box, no logo, no brand";

/// Words that ask for a product itself, in English and Arabic.
const PRODUCT_WORDS: [&str; 22] = [
    "product",
    "products",
    "packaging",
    "package",
    "bottle",
    "box",
    "logo",
    "brand",
    "label",
    "item",
    "merchandise",
    "منتج",
    "المنتج",
    "منتجي",
    "منتجنا",
    "عبوة",
    "العبوة",
    "علبة",
    "العلبة",
    "شعار",
    "الشعار",
    "ماركة",
];

/// Lower case, Arabic marks and tatweel out, alef forms made one, so a name
/// is found however it is written.
pub fn fold(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(*c as u32, 0x064B..=0x065F | 0x0670 | 0x0640))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

fn words_of(s: &str) -> Vec<String> {
    fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// A scene's words made ready to ask for: list numbers, tags, links and
/// emoji out, spaces made single, at most 40 words.
pub fn clean(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for raw in text.split_whitespace() {
        if raw.starts_with('#') || raw.starts_with('@') || raw.contains("://") || raw.starts_with("www.") {
            continue;
        }
        let w = raw.trim_matches(|c: char| !c.is_alphanumeric() && !",.!?؟،'’-".contains(c));
        // "1." or "2)" at the start of a list line.
        if w.is_empty() || (out.is_empty() && w.trim_end_matches(['.', ')']).chars().all(char::is_numeric)) {
            continue;
        }
        out.push(w);
        if out.len() == 40 {
            break;
        }
    }
    out.join(" ")
}

/// Whether `words` name the product or ask for one.
pub fn mentions_product(words: &str, product: &str) -> bool {
    let asked = words_of(words);
    let generic = PRODUCT_WORDS.map(fold);
    if asked.iter().any(|w| generic.contains(w)) {
        return true;
    }
    // The product's own name: any of its words of three letters or more.
    let name: Vec<String> = words_of(product).into_iter().filter(|w| w.chars().count() >= 3 && !STOP.contains(&w.as_str())).collect();
    asked.iter().any(|w| name.contains(w))
}

/// Short words a product's description shares with any sentence.
const STOP: [&str; 14] = ["the", "and", "for", "with", "you", "your", "our", "new", "من", "في", "على", "مع", "هذا", "هذه"];

/// What to ask for to make a picture for a scene. `ad` holds the product's
/// name and description when the picture is for an ad: then only a
/// background or mood is made, and words that ask for the product are
/// refused ([`MakeError::Product`]).
pub fn picture_prompt(words: &str, style: Style, ad: Option<&str>) -> MakeResult<String> {
    let said = clean(words);
    if said.is_empty() {
        return Err(MakeError::NoWords);
    }
    match ad {
        Some(product) => {
            if mentions_product(&said, product) {
                return Err(MakeError::Product);
            }
            Ok(format!("{said}. {}, {NO_PRODUCT}, {NO_WRITING}", style.words()))
        }
        None => Ok(format!("{said}. {}, {NO_WRITING}", style.words())),
    }
}

/// What to ask for to make a short clip: the same words, with steady,
/// gentle movement (a few seconds of a still scene coming alive).
pub fn clip_prompt(words: &str, style: Style, ad: Option<&str>) -> MakeResult<String> {
    let base = picture_prompt(words, style, ad)?;
    Ok(format!("{base}, slow gentle camera movement, smooth motion"))
}

/// What a clip should never look like.
pub const CLIP_AVOID: &str = "blurry, distorted, low quality, flicker, text, watermark, extra limbs, deformed";

/// Music moods offered beside the built-in music.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MusicMood {
    #[default]
    Calm,
    Upbeat,
    Warm,
    Epic,
    Lofi,
}

impl MusicMood {
    pub fn caption(self) -> &'static str {
        match self {
            MusicMood::Calm => "calm ambient instrumental, soft piano, warm pads, gentle and relaxing",
            MusicMood::Upbeat => "upbeat pop instrumental, bright synths, claps, driving beat, happy",
            MusicMood::Warm => "warm acoustic instrumental, guitar and light percussion, hopeful",
            MusicMood::Epic => "cinematic epic instrumental, strings, big drums, rising and powerful",
            MusicMood::Lofi => "lo-fi hip hop instrumental, mellow keys, soft vinyl crackle, relaxed beat",
        }
    }
    fn bpm(self) -> u32 {
        match self {
            MusicMood::Calm => 72,
            MusicMood::Upbeat => 120,
            MusicMood::Warm => 96,
            MusicMood::Epic => 110,
            MusicMood::Lofi => 82,
        }
    }
}

/// The shortest and longest music made (acestep.cpp makes 10 s to 10 min).
pub const MUSIC_SECONDS: (f32, f32) = (10.0, 300.0);

/// acestep.cpp's request: the mood's words with the person's own, the
/// length, and no singing ("[Instrumental]") unless `lyrics` are given.
pub fn music_request(words: &str, mood: MusicMood, seconds: f32, seed: i64, lyrics: Option<&str>) -> serde_json::Value {
    let said = clean(words);
    let caption = if said.is_empty() { mood.caption().to_owned() } else { format!("{}, {said}", mood.caption()) };
    let lyrics = lyrics.map(str::trim).filter(|l| !l.is_empty()).unwrap_or("[Instrumental]");
    serde_json::json!({
        "caption": caption,
        "lyrics": lyrics,
        "duration": seconds.clamp(MUSIC_SECONDS.0, MUSIC_SECONDS.1),
        "seed": seed,
        "bpm": mood.bpm(),
        "inference_steps": 8,
        "output_format": "wav16",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_line_becomes_a_picture_without_writing() {
        let p = picture_prompt("1. Wake up early 🌅 #morning https://x.y", Style::Photo, None).unwrap();
        assert!(p.starts_with("Wake up early."), "{p}");
        assert!(p.contains("no text") && p.contains("photograph"), "{p}");
        assert!(!p.contains("#morning") && !p.contains("https"), "{p}");
        let ar = picture_prompt("٢. صوِّر قرب النافذة", Style::Calm, None).unwrap();
        assert!(ar.contains("صوِّر قرب النافذة"), "Arabic words kept as typed: {ar}");
        assert!(matches!(picture_prompt("  ✨ ", Style::Photo, None), Err(MakeError::NoWords)));
        let long = "word ".repeat(80);
        assert_eq!(clean(&long).split(' ').count(), 40);
    }

    #[test]
    fn an_ad_never_makes_the_product() {
        let product = "Nour Glow face serum";
        assert!(matches!(picture_prompt("Nour Glow on a marble table", Style::Photo, Some(product)), Err(MakeError::Product)));
        assert!(matches!(picture_prompt("the serum bottle in sunlight", Style::Photo, Some(product)), Err(MakeError::Product)));
        assert!(matches!(picture_prompt("our new product", Style::Photo, Some("Zeta")), Err(MakeError::Product)));
        assert!(matches!(picture_prompt("المنتج على طاولة", Style::Photo, Some("سيروم نور")), Err(MakeError::Product)));
        assert!(matches!(picture_prompt("سيروم على الرف", Style::Photo, Some("سيروم نور")), Err(MakeError::Product)));
        let ok = picture_prompt("a calm bathroom shelf in morning light", Style::Calm, Some(product)).unwrap();
        assert!(ok.contains("no product") && ok.contains("no logo") && ok.contains("background scene only"), "{ok}");
        // Words shared by any sentence don't count as the name.
        assert!(picture_prompt("a kitchen with plants", Style::Photo, Some("The best kitchen")).is_err(), "kitchen is in the name");
        assert!(picture_prompt("sunlight with plants", Style::Photo, Some("The new one")).is_ok());
        // Arabic written another way is still found.
        assert!(mentions_product("إعلان سيرُوم", "سيروم"));
        // A clip in an ad follows the same rule.
        assert!(matches!(clip_prompt("Nour Glow", Style::Photo, Some(product)), Err(MakeError::Product)));
    }

    #[test]
    fn music_is_instrumental_by_default_and_stays_in_range() {
        let r = music_request("for a cooking video", MusicMood::Warm, 45.0, 7, None);
        assert_eq!(r["lyrics"], "[Instrumental]");
        assert!(r["caption"].as_str().unwrap().contains("acoustic") && r["caption"].as_str().unwrap().ends_with("for a cooking video"));
        assert_eq!(r["duration"], 45.0);
        assert_eq!(r["output_format"], "wav16");
        assert_eq!(music_request("", MusicMood::Calm, 2.0, 1, None)["duration"], 10.0);
        assert_eq!(music_request("", MusicMood::Calm, 9999.0, 1, None)["duration"], 300.0);
        assert_eq!(music_request("", MusicMood::Calm, 30.0, 1, Some("la la"))["lyrics"], "la la");
    }
}
