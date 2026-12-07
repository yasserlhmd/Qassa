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

/// Words that always ask for a product or its pack shot, in English and
/// Arabic (matched by their stems: see [`stem`]).
const PRODUCT_WORDS: [&str; 41] = [
    "product",
    "package",
    "packaging",
    "packshot",
    "bottle",
    "jar",
    "tube",
    "vial",
    "flask",
    "tin",
    "canister",
    "sachet",
    "pouch",
    "carton",
    "perfume",
    "fragrance",
    "cosmetics",
    "serum",
    "lotion",
    "logo",
    "brand",
    "merchandise",
    "packet",
    "jewellery",
    "منتج",
    "عبوة",
    "علبة",
    "زجاجة",
    "قارورة",
    "أنبوب",
    "شعار",
    "ماركة",
    "عطر",
    "سيروم",
    "مستحضر",
    "غلاف",
    "تغليف",
    "قنينة",
    "برطمان",
    "مرطب",
    "كرتونة",
];

/// Words that ask for a product only when the product itself is one
/// ("a gift box" for a box of chocolates; not "a box of old photos" for soap).
const MAYBE_PRODUCT_WORDS: [&str; 8] = ["box", "item", "label", "pack", "bag", "can", "container", "case"];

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
    let mut out: Vec<String> = Vec::new();
    for raw in text.split_whitespace() {
        if raw.starts_with('#') || raw.starts_with('@') || raw.contains("://") || raw.starts_with("www.") {
            continue;
        }
        // "<lora:...>" and other angle-bracket syntax the program reads as orders: gone.
        let raw: String = raw.chars().filter(|c| !matches!(c, '<' | '>' | '[' | ']' | '{' | '}')).collect();
        let w = raw.trim_matches(|c: char| !c.is_alphanumeric() && !",.!?؟،'’-".contains(c));
        // "1." or "2)" at the start of a list line.
        if w.is_empty() || (out.is_empty() && w.trim_end_matches(['.', ')']).chars().all(char::is_numeric)) {
            continue;
        }
        out.push(w.to_owned());
        if out.len() == 40 {
            break;
        }
    }
    out.join(" ")
}

fn arabic(w: &str) -> bool {
    w.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
}

/// A word's stem, so its forms match: Arabic "و/ف", "ب/ل/ك" and "ال" in
/// front and plural or pronoun endings off (العلبة, بالعلبة, علبات: علب);
/// English plural and possessive endings off (bottles, bottle's: bottl).
/// At least three letters (two for short names like "LG") are kept.
pub fn stem(word: &str) -> String {
    let w = fold(word);
    let len = |s: &str| s.chars().count();
    if arabic(&w) {
        let mut s = w.as_str();
        if let Some(r) = s.strip_prefix(['و', 'ف']).filter(|r| len(r) >= 3) {
            s = r;
        }
        if let Some(r) = s.strip_prefix("لل").filter(|r| len(r) >= 3) {
            s = r;
        } else {
            if let Some(r) = s.strip_prefix(['ب', 'ل', 'ك']).filter(|r| len(r) >= 3) {
                s = r;
            }
            if let Some(r) = s.strip_prefix("ال").filter(|r| len(r) >= 3) {
                s = r;
            }
        }
        // A pronoun ending, then a plural one, then the "ت" that "ة" turns
        // into before an ending (علبتها: علبت: علب).
        for ends in [&["ها", "هم", "كم", "نا", "ه", "ي"][..], &["ات", "ون", "ين", "ان"][..], &["ت"][..]] {
            if let Some(r) = ends.iter().find_map(|e| s.strip_suffix(e).filter(|r| len(r) >= 3)) {
                s = r;
            }
        }
        return s.to_owned();
    }
    let mut s = w.trim_end_matches("'s").trim_end_matches('\'').to_owned();
    for end in ["es", "s", "e"] {
        if len(&s) > 3 && s.ends_with(end) && !s.ends_with("ss") {
            s.truncate(s.len() - end.len());
            break;
        }
    }
    s
}

/// The sound of a name in Latin letters, consonants only, so "Najm" and
/// "نجم", or "Samsung" and "سامسونج", are found as one name.
pub fn skeleton(word: &str) -> String {
    let w = fold(word);
    let mut out = String::new();
    let mut chars = w.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        let mapped: &str = match (c, next) {
            ('s' | 'c', Some('h')) | ('k' | 'g' | 'd' | 't' | 'p', Some('h')) => {
                chars.next();
                match c {
                    's' | 'c' => "s",
                    'k' => "k",
                    'g' => "j",
                    'd' => "d",
                    't' => "t",
                    _ => "f",
                }
            }
            ('a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'w' | 'h', _) => "",
            ('c' | 'q' | 'k', _) => "k",
            ('g' | 'j', _) => "j",
            ('v' | 'f', _) => "f",
            ('p' | 'b', _) => "b",
            ('x', _) => "ks",
            ('ب', _) => "b",
            ('ت' | 'ط' | 'ث', _) => "t",
            ('ج' | 'غ', _) => "j",
            ('خ' | 'ق' | 'ك', _) => "k",
            ('د' | 'ض' | 'ذ', _) => "d",
            ('ر', _) => "r",
            ('ز' | 'ظ', _) => "z",
            ('س' | 'ش' | 'ص', _) => "s",
            ('ف', _) => "f",
            ('ل', _) => "l",
            ('م', _) => "m",
            ('ن', _) => "n",
            (c, _) if c.is_ascii_alphabetic() => {
                out.push(c);
                ""
            }
            // Vowels and ا و ي ه ح ع ء: left out.
            _ => "",
        };
        out.push_str(mapped);
    }
    // Doubled letters are one ("Coffee": kf).
    let mut d = String::new();
    for c in out.chars() {
        if !d.ends_with(c) {
            d.push(c);
        }
    }
    d
}

/// Whether `words` name the product or ask for one. `product` is what
/// names it: its name and brand (not its description, whose words —
/// "summer", "skin" — any background may share).
pub fn mentions_product(words: &str, product: &str) -> bool {
    let asked: Vec<String> = words_of(words).iter().map(|w| stem(w)).collect();
    let always: Vec<String> = PRODUCT_WORDS.iter().map(|w| stem(w)).collect();
    if asked.iter().any(|w| always.contains(w)) {
        return true;
    }
    let name: Vec<String> = words_of(product).into_iter().filter(|w| w.chars().count() >= 2 && !STOP.contains(&w.as_str())).collect();
    let name_stems: Vec<String> = name.iter().map(|w| stem(w)).collect();
    // "box" asks for the product only when the product is a box.
    let maybe: Vec<String> = MAYBE_PRODUCT_WORDS.iter().map(|w| stem(w)).collect();
    if asked.iter().any(|w| maybe.contains(w) && name_stems.contains(w)) {
        return true;
    }
    if asked.iter().any(|w| name_stems.contains(w)) {
        return true;
    }
    // The name written in the other script ("Najm" for "نجم").
    let sounds: Vec<String> = name.iter().map(|w| skeleton(w)).filter(|k| k.chars().count() >= 3).collect();
    words_of(words).iter().filter(|w| w.chars().count() >= 3).any(|w| {
        let k = skeleton(w);
        let other = |n: &String| arabic(w) != arabic(n);
        name.iter().zip(&sounds).any(|(n, s)| other(n) && *s == k)
    })
}

/// Short words any name or sentence has.
const STOP: [&str; 30] = [
    "the", "and", "for", "with", "you", "your", "our", "new", "my", "a", "an", "of", "in", "on", "to", "is", "it", "by", "at", "or", "من", "في", "على", "مع",
    "هذا", "هذه", "عن", "او", "ما", "لا",
];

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
        // The program's own syntax never gets through.
        let lora = clean("a beach <lora:style:1.0> at [dawn] {x}");
        assert!(!lora.contains('<') && !lora.contains('>') && !lora.contains('[') && !lora.contains('{'), "{lora}");
        assert!(clean("<lora:x:1>").chars().all(|c| c.is_alphanumeric() || c == ':' || c == '.' || c == ' ') && !clean("a<b>c").contains('>'));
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
        // Arabic with its little words in front and its endings.
        for asked in ["بالعلبة على الطاولة", "وعلبتها في المطبخ", "علبات ملونة", "للمنتجات", "زجاجات عطر", "قارورة صغيرة", "أنبوب"]
        {
            assert!(mentions_product(asked, "صابون"), "{asked}");
        }
        assert!(mentions_product("قهوة نجم الصباحية", "نجم"), "the name with Arabic endings");
        assert!(mentions_product("بنجمة على الرف", "نجمة"));
        // Pack shots: jars, tubes, vials, perfume, cosmetics.
        for asked in ["two jars on a shelf", "a tube of cream", "glass vials", "perfume on silk", "cosmetics flat lay", "the serum's dropper"] {
            assert!(mentions_product(asked, "Lumi"), "{asked}");
        }
        // The brand written in the other script.
        assert!(mentions_product("كوب نجم على الطاولة", "Najm Coffee"));
        assert!(mentions_product("Najm cup on a table", "قهوة نجم"));
        assert!(mentions_product("سامسونج على مكتب", "Samsung"));
        // Short names, as whole words only.
        assert!(mentions_product("an LG screen in a living room", "LG"));
        assert!(!mentions_product("a glowing sunset", "LG"));
        // Over-blocking: only the name and brand count, not the description's words.
        assert!(!mentions_product("summer beach", "Handmade soap"));
        assert!(mentions_product("a bar of handmade soap", "Handmade soap"));
        // "box" or "label" ask for the product only when it is one.
        assert!(!mentions_product("a box of old photos", "Lumi soap"));
        assert!(mentions_product("a gift box with a ribbon", "Najm gift box"));
        assert!(!mentions_product("a calm kitchen counter", "Najm Coffee"));
        assert!(!mentions_product("كريم يبتسم في المطبخ", "صابون"), "a name like Kareem is not a product word");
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
