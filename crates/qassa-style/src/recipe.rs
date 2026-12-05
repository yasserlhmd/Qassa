//! A style recipe: the editing choices of a video, as numbers and ids only.
//! The same file is a preset, a copied style and a shared `.qassastyle`
//! file, so nothing of the reference video (its picture, sound or words)
//! is ever kept in it.

use qassa_music::Mood;
use qassa_timeline::{CaptionAnimation, CaptionPlace, TransitionKind};
use serde::{Deserialize, Serialize};

/// The recipe format this build writes. Newer files are refused with a
/// plain message instead of being half read.
pub const RECIPE_VERSION: u32 = 1;
/// The file extension of a shared style.
pub const STYLE_EXTENSION: &str = "qassastyle";

/// A style's name in both languages of the app.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Names {
    pub en: String,
    pub ar: String,
}

/// Whether cuts land on the music's beat, and how many of them do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnBeat {
    pub on: bool,
    /// Part of the cuts within a hair of a beat (0 to 1).
    pub share: f32,
}

/// Push-in zooms on a rhythm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Zoom {
    /// Seconds from one push-in to the next.
    pub every_seconds: f32,
    /// How far each push-in goes (1.15 = 15 % bigger).
    pub scale: f32,
}

/// How shots give way to each other (none in the recipe: straight cuts).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleTransition {
    pub kind: TransitionKind,
    pub seconds: f32,
}

/// How captions look.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleCaptions {
    pub place: CaptionPlace,
    /// Relative to the app's normal caption size (1.0).
    pub size: f32,
    /// "#rrggbb" of the word that lights up, if they light up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,
    pub animation: CaptionAnimation,
    /// A font family from the app's font list ("Reem Kufi"); None keeps the project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
}

/// Colour, in the same amounts as the timeline's Look sliders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StyleLook {
    pub light: f32,
    pub contrast: f32,
    pub colour: f32,
    pub warmth: f32,
    pub fade: f32,
}

impl StyleLook {
    pub fn is_plain(&self) -> bool {
        [self.light, self.contrast, self.colour, self.warmth, self.fade].iter().all(|v| v.abs() < 0.02)
    }
}

/// The frame's shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    #[serde(rename = "9:16")]
    Vertical,
    #[serde(rename = "16:9")]
    Wide,
    #[serde(rename = "1:1")]
    Square,
    #[serde(rename = "4:5")]
    Portrait,
}

impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Vertical, Shape::Wide, Shape::Square, Shape::Portrait];

    /// Width over height.
    pub fn ratio(self) -> f32 {
        match self {
            Shape::Vertical => 9.0 / 16.0,
            Shape::Wide => 16.0 / 9.0,
            Shape::Square => 1.0,
            Shape::Portrait => 4.0 / 5.0,
        }
    }

    /// The export size Qassa uses for this shape.
    pub fn size(self) -> (u32, u32) {
        match self {
            Shape::Vertical => (1080, 1920),
            Shape::Wide => (1920, 1080),
            Shape::Square => (1080, 1080),
            Shape::Portrait => (1080, 1350),
        }
    }

    /// The shape closest to a picture of `w` x `h`.
    pub fn nearest(w: u32, h: u32) -> Shape {
        let r = (w.max(1) as f32 / h.max(1) as f32).ln();
        Shape::ALL.into_iter().min_by(|a, b| (a.ratio().ln() - r).abs().total_cmp(&(b.ratio().ln() - r).abs())).unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            Shape::Vertical => "9:16",
            Shape::Wide => "16:9",
            Shape::Square => "1:1",
            Shape::Portrait => "4:5",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleFraming {
    pub shape: Shape,
    /// The face fills much of the frame.
    pub tight: bool,
}

/// Music under the video.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleMusic {
    /// One of Qassa's own music moods.
    pub mood: Mood,
    pub bpm: f32,
    /// Quieter while someone talks.
    pub duck: bool,
}

/// How a video is edited.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleRecipe {
    pub version: u32,
    /// A preset's id ("fast-hype"), or "copied" for a style measured from a video.
    pub id: String,
    pub name: Names,
    /// Median shot length.
    pub shot_seconds: f32,
    pub cuts_per_minute: f32,
    pub on_beat: OnBeat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<Zoom>,
    /// None: straight cuts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<StyleTransition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captions: Option<StyleCaptions>,
    pub hook_title: bool,
    pub look: StyleLook,
    pub framing: StyleFraming,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<StyleMusic>,
    pub sfx_on_cuts: bool,
    /// Silences longer than this are taken out.
    pub pause_threshold: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words_per_minute: Option<f32>,
    /// A library item that ends the video ("outro-follow-card", "cta-follow").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<String>,
    /// The language written text (the hook) is in when the video has no
    /// words yet: "ar" or "en". None follows the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

impl Default for StyleRecipe {
    fn default() -> StyleRecipe {
        StyleRecipe {
            version: RECIPE_VERSION,
            id: "copied".into(),
            name: Names { en: "My style".into(), ar: "نمطي".into() },
            shot_seconds: 3.0,
            cuts_per_minute: 20.0,
            on_beat: OnBeat::default(),
            zoom: None,
            transition: None,
            captions: None,
            hook_title: false,
            look: StyleLook::default(),
            framing: StyleFraming::default(),
            music: None,
            sfx_on_cuts: false,
            pause_threshold: 0.6,
            words_per_minute: None,
            ending: None,
            language: None,
        }
    }
}

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn is_hex_colour(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

impl StyleRecipe {
    /// Reads a recipe (a preset or a `.qassastyle` file) and checks it.
    pub fn from_json(text: &str) -> Result<StyleRecipe, String> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("it is not a style file ({e})"))?;
        let version = value.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
        if version > RECIPE_VERSION as u64 {
            return Err("it was made by a newer Qassa: update Qassa to use it".into());
        }
        let recipe: StyleRecipe = serde_json::from_value(value).map_err(|e| format!("it is not a style file ({e})"))?;
        recipe.validate()?;
        Ok(recipe)
    }

    /// The recipe as a `.qassastyle` file: plain JSON, numbers and ids.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a recipe always turns into JSON")
    }

    /// Every number in range and every id well formed, so a shared file can
    /// never carry anything but a style.
    pub fn validate(&self) -> Result<(), String> {
        let finite = |v: f32| v.is_finite();
        if !is_id(&self.id) {
            return Err("its id is not valid".into());
        }
        if self.name.en.chars().count() > 60 || self.name.ar.chars().count() > 60 {
            return Err("its name is too long".into());
        }
        if !finite(self.shot_seconds) || !(0.1..=120.0).contains(&self.shot_seconds) {
            return Err("its shot length is out of range".into());
        }
        if !finite(self.cuts_per_minute) || !(0.0..=600.0).contains(&self.cuts_per_minute) {
            return Err("its cuts a minute are out of range".into());
        }
        if !finite(self.on_beat.share) || !(0.0..=1.0).contains(&self.on_beat.share) {
            return Err("its beat share is out of range".into());
        }
        if let Some(z) = &self.zoom {
            if !finite(z.every_seconds) || !finite(z.scale) || !(1.0..=120.0).contains(&z.every_seconds) || !(1.0..=2.0).contains(&z.scale) {
                return Err("its zoom is out of range".into());
            }
        }
        if let Some(t) = &self.transition {
            if !finite(t.seconds) || !(0.05..=2.0).contains(&t.seconds) {
                return Err("its transition length is out of range".into());
            }
        }
        if let Some(c) = &self.captions {
            if !finite(c.size) || !(0.4..=3.0).contains(&c.size) {
                return Err("its caption size is out of range".into());
            }
            if c.highlight.as_deref().is_some_and(|h| !is_hex_colour(h)) {
                return Err("its highlight colour is not a colour".into());
            }
            if let Some(f) = &c.font {
                if f.trim().is_empty() || f.len() > 80 || !f.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '-') {
                    return Err("its font is not a font name".into());
                }
            }
        }
        let l = &self.look;
        let sliders = [l.light, l.contrast, l.colour, l.warmth, l.fade];
        if sliders.iter().any(|v| !finite(*v) || !(-1.0..=1.0).contains(v)) || l.fade < 0.0 {
            return Err("its colour is out of range".into());
        }
        if let Some(m) = &self.music {
            if !finite(m.bpm) || !(30.0..=240.0).contains(&m.bpm) {
                return Err("its music tempo is out of range".into());
            }
        }
        if !finite(self.pause_threshold) || !(0.2..=5.0).contains(&self.pause_threshold) {
            return Err("its pause length is out of range".into());
        }
        if self.words_per_minute.is_some_and(|w| !finite(w) || !(20.0..=400.0).contains(&w)) {
            return Err("its speaking pace is out of range".into());
        }
        if self.ending.as_deref().is_some_and(|e| !is_id(e)) {
            return Err("its ending is not a library item".into());
        }
        if self.language.as_deref().is_some_and(|l| l != "ar" && l != "en") {
            return Err("its language is not Arabic or English".into());
        }
        Ok(())
    }
}
