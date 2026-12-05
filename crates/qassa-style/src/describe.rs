//! The style card: one plain sentence for each choice of a style, in
//! English or Gulf-friendly Arabic, each with a switch. The ids are what
//! [`crate::plan_apply`] takes back as the parts to apply. Numbers use
//! Western digits, as everywhere else in the app.

use crate::recipe::{Shape, StyleRecipe};
use qassa_music::Mood;
use qassa_timeline::{CaptionAnimation, CaptionPlace, TransitionKind};
use serde::{Deserialize, Serialize};

/// One sentence of the style card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleLine {
    /// "pace", "beat", "zoom", "transition", "captions", "hook", "look",
    /// "framing", "music", "sfx" or "ending".
    pub id: String,
    pub text: String,
    /// Applied unless the creator switches it off.
    pub on: bool,
}

/// Every part a style card can have, in card order.
pub const PARTS: [&str; 11] = ["pace", "beat", "zoom", "transition", "captions", "hook", "look", "framing", "music", "sfx", "ending"];

/// "1.8", "4" (no ".0").
fn num(v: f32) -> String {
    let r = (v * 10.0).round() / 10.0;
    if (r - r.round()).abs() < 1e-4 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r:.1}")
    }
}

fn colour_name(hex: &str, ar: bool) -> &'static str {
    let c = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255) as f32;
    let (r, g, b) = (c(1), c(3), c(5));
    let named: [(&str, &str, [f32; 3]); 8] = [
        ("yellow", "أصفر", [255.0, 214.0, 10.0]),
        ("green", "أخضر", [40.0, 200.0, 80.0]),
        ("red", "أحمر", [230.0, 40.0, 40.0]),
        ("orange", "برتقالي", [255.0, 122.0, 69.0]),
        ("blue", "أزرق", [40.0, 120.0, 240.0]),
        ("pink", "وردي", [255.0, 90.0, 180.0]),
        ("purple", "بنفسجي", [150.0, 70.0, 220.0]),
        ("white", "أبيض", [255.0, 255.0, 255.0]),
    ];
    let d = |p: &[f32; 3]| (p[0] - r).powi(2) + (p[1] - g).powi(2) + (p[2] - b).powi(2);
    let best = named.iter().min_by(|a, b| d(&a.2).total_cmp(&d(&b.2))).unwrap();
    if ar {
        best.1
    } else {
        best.0
    }
}

fn transition_name(k: TransitionKind, ar: bool) -> &'static str {
    match (k, ar) {
        (TransitionKind::Fade, false) => "Soft fades",
        (TransitionKind::Fade, true) => "تلاشٍ ناعم",
        (TransitionKind::Dip, false) => "Dips to black",
        (TransitionKind::Dip, true) => "تعتيم للأسود",
        (TransitionKind::Flash, false) => "White flashes",
        (TransitionKind::Flash, true) => "فلاش أبيض",
        (TransitionKind::ZoomPunch, false) => "Zoom punches",
        (TransitionKind::ZoomPunch, true) => "تقريب سريع",
        (TransitionKind::Shake, false) => "Shakes",
        (TransitionKind::Shake, true) => "اهتزاز",
        (TransitionKind::Spin, false) => "Spins",
        (TransitionKind::Spin, true) => "دوران",
        (TransitionKind::WhipPan, false) => "Whip pans",
        (TransitionKind::WhipPan, true) => "سحب سريع",
        (TransitionKind::Glitch, false) => "Glitches",
        (TransitionKind::Glitch, true) => "تشويش",
    }
}

fn mood_name(m: Mood, ar: bool) -> &'static str {
    match (m, ar) {
        (Mood::Chill, false) => "Laid-back",
        (Mood::Chill, true) => "رايقة",
        (Mood::Upbeat, false) => "Upbeat",
        (Mood::Upbeat, true) => "حماسية",
        (Mood::Inspiring, false) => "Inspiring",
        (Mood::Inspiring, true) => "ملهمة",
        (Mood::Arabic, false) => "Oud and darbuka",
        (Mood::Arabic, true) => "عود ودربوكة",
        (Mood::Calm, false) => "Calm",
        (Mood::Calm, true) => "هادئة",
        (Mood::Drums, false) => "Drum-led",
        (Mood::Drums, true) => "طبول",
    }
}

fn look_text(r: &StyleRecipe, ar: bool) -> String {
    let l = &r.look;
    let mut words: Vec<&str> = Vec::new();
    let pick = |en: &'static str, a: &'static str| if ar { a } else { en };
    if l.colour <= -0.7 {
        words.push(pick("black and white", "أبيض وأسود"));
    } else if l.warmth >= 0.1 {
        words.push(pick("warm", "دافئة"));
    } else if l.warmth <= -0.1 {
        words.push(pick("cool", "باردة"));
    }
    if l.light >= 0.12 {
        words.push(pick("bright", "ساطعة"));
    } else if l.light <= -0.12 {
        words.push(pick("dark", "داكنة"));
    }
    if l.contrast >= 0.12 || l.colour >= 0.15 {
        words.push(pick("punchy", "قوية"));
    } else if l.contrast <= -0.12 {
        words.push(pick("soft", "ناعمة"));
    }
    if l.fade >= 0.15 {
        words.push(pick("filmic", "سينمائية"));
    }
    if words.is_empty() {
        return pick("Natural colour", "ألوان طبيعية").into();
    }
    if ar {
        format!("ألوان {}", words.join(" و"))
    } else {
        let mut s = words.join(", ");
        s[..1].make_ascii_uppercase();
        format!("{s} colour")
    }
}

/// The style card's sentences, in `lang` ("ar" for Arabic, anything else English).
pub fn describe(recipe: &StyleRecipe, lang: &str) -> Vec<StyleLine> {
    let ar = lang == "ar";
    let mut out = Vec::new();
    let mut line = |id: &str, en: String, a: String, on: bool| out.push(StyleLine { id: id.into(), text: if ar { a } else { en }, on });
    let shot = num(recipe.shot_seconds);
    let pause = num(recipe.pause_threshold);
    line("pace", format!("New shot every {shot} s, pauses over {pause} s cut"), format!("لقطة جديدة كل {shot} ث، وحذف السكتات فوق {pause} ث"), true);
    if recipe.on_beat.on {
        line("beat", "Cuts land on the music's beat".into(), "القطع على إيقاع الموسيقى".into(), true);
    }
    if let Some(z) = &recipe.zoom {
        let every = num(z.every_seconds);
        line("zoom", format!("Push-in zoom every {every} s"), format!("تقريب على الكادر كل {every} ث"), true);
    }
    if let Some(t) = &recipe.transition {
        let secs = num(t.seconds.max(0.1));
        line(
            "transition",
            format!("{} between shots ({secs} s)", transition_name(t.kind, false)),
            format!("{} بين اللقطات ({secs} ث)", transition_name(t.kind, true)),
            true,
        );
    }
    if let Some(c) = &recipe.captions {
        let (size_en, size_ar) = match c.size {
            s if s >= 1.25 => ("Big", "كبيرة"),
            s if s <= 0.8 => ("Small", "صغيرة"),
            _ => ("Medium", "متوسطة"),
        };
        let (place_en, place_ar) = match c.place {
            CaptionPlace::Top => ("top", "في الأعلى"),
            CaptionPlace::Middle => ("centred", "في الوسط"),
            CaptionPlace::Bottom => ("bottom", "في الأسفل"),
        };
        let mut en = format!("{size_en} {place_en} captions");
        let mut a = format!("ترجمة {size_ar} {place_ar}");
        if let Some(h) = &c.highlight {
            en += &format!(", {} highlight", colour_name(h, false));
            a += &format!("، وتمييز {}", colour_name(h, true));
        }
        match c.animation {
            CaptionAnimation::Pop => {
                en += ", popping in";
                a += "، تظهر بقفزة";
            }
            CaptionAnimation::Words => {
                en += ", word by word";
                a += "، كلمة كلمة";
            }
            CaptionAnimation::None => {}
        }
        line("captions", en, a, true);
    }
    if recipe.hook_title {
        line("hook", "Hook text in the first 2 s".into(), "عنوان يشد الانتباه في أول ثانيتين".into(), true);
    }
    line("look", look_text(recipe, false), look_text(recipe, true), !recipe.look.is_plain());
    let (shape_en, shape_ar) = match recipe.framing.shape {
        Shape::Vertical => ("Vertical", "طولي"),
        Shape::Wide => ("Wide", "عرضي"),
        Shape::Square => ("Square", "مربع"),
        Shape::Portrait => ("Portrait", "عمودي"),
    };
    let label = recipe.framing.shape.label();
    let (tight_en, tight_ar) = if recipe.framing.tight { (", close on the face", "، والوجه قريب") } else { ("", "") };
    line("framing", format!("{shape_en} {label}{tight_en}"), format!("{shape_ar} {label}{tight_ar}"), true);
    if let Some(m) = &recipe.music {
        let bpm = num(m.bpm.round());
        let (duck_en, duck_ar) = if m.duck { (", quieter under the voice", "، وتنخفض تحت الصوت") } else { ("", "") };
        line(
            "music",
            format!("{} music near {bpm} BPM{duck_en}", mood_name(m.mood, false)),
            format!("موسيقى {} قرابة {bpm} نبضة بالدقيقة{duck_ar}", mood_name(m.mood, true)),
            true,
        );
    }
    if recipe.sfx_on_cuts {
        line("sfx", "Whoosh on cuts".into(), "صوت ووش على القطع".into(), true);
    }
    if let Some(e) = &recipe.ending {
        let (en, a) = ending_text(e);
        line("ending", en, a, true);
    }
    out
}

fn ending_text(id: &str) -> (String, String) {
    match id {
        "outro-follow-card" => ("Ends on a follow card".into(), "ينتهي ببطاقة متابعة".into()),
        "outro-subscribe-next" => ("Ends on a subscribe card".into(), "ينتهي ببطاقة اشتراك".into()),
        "outro-thanks-minimal" => ("Ends on a thank-you card".into(), "ينتهي ببطاقة شكر".into()),
        _ => match (crate::library::name(id, "en"), crate::library::name(id, "ar")) {
            (Some(en), Some(a)) => (format!("Ends with a “{en}” button"), format!("ينتهي بزر «{a}»")),
            _ => ("Ends on a card from the library".into(), "ينتهي ببطاقة من المكتبة".into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_plainly() {
        assert_eq!(num(1.8), "1.8");
        assert_eq!(num(4.0), "4");
        assert_eq!(num(0.449), "0.4");
        assert_eq!(colour_name("#ffd60a", false), "yellow");
        assert_eq!(colour_name("#ffd60a", true), "أصفر");
    }
}
