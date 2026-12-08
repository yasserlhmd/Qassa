//! 3D scenes on the picture: characters that talk and move, everyday
//! objects, and a place around them, drawn in one style. A scene is plain
//! data here; `qassa-stage` builds and draws it. With no place set, the scene
//! is see-through and sits over the video below (B-roll, an ad, a guide).

use crate::model::Id;
use crate::time::Time;
use serde::{Deserialize, Serialize};

/// How the whole scene is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StageStyle {
    /// Soft colours in bands with dark outlines, like a cartoon.
    #[default]
    Cartoon,
    /// Matte and soft, like modelling clay.
    Clay,
    /// Flat-faceted shapes, like a low-poly game.
    LowPoly,
    /// Plain colours, no shading, like a flat illustration.
    Flat,
    /// Shiny, like plastic toys.
    Glossy,
    /// Dark, with glowing edges.
    Neon,
}

impl StageStyle {
    pub const ALL: [StageStyle; 6] = [StageStyle::Cartoon, StageStyle::Clay, StageStyle::LowPoly, StageStyle::Flat, StageStyle::Glossy, StageStyle::Neon];

    fn is_default(&self) -> bool {
        *self == StageStyle::Cartoon
    }
}

/// How close the camera is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shot {
    /// Head and shoulders.
    Close,
    /// From the waist up.
    #[default]
    Medium,
    /// The whole body and the place around.
    Wide,
}

impl Shot {
    fn is_default(&self) -> bool {
        *self == Shot::Medium
    }
}

/// How the camera moves while the scene plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CameraMove {
    Still,
    /// A slow, small sway: feels alive without being noticed.
    #[default]
    Drift,
    /// Goes slowly around the scene.
    Orbit,
    /// Moves slowly closer.
    PushIn,
}

impl CameraMove {
    fn is_default(&self) -> bool {
        *self == CameraMove::Drift
    }
}

/// Who a character is drawn as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FigureKind {
    #[default]
    Woman,
    Man,
    Girl,
    Boy,
    Robot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HairStyle {
    #[default]
    Short,
    Long,
    Bun,
    Curly,
    Ponytail,
    Bald,
}

/// What a character wears on the head.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HeadCover {
    #[default]
    None,
    Hijab,
    /// The Gulf head cloth (ghutra or shemagh) with its black cord.
    Ghutra,
    Cap,
}

/// A move a character makes at a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gesture {
    Wave,
    Point,
    Nod,
    Shrug,
    Think,
    Cheer,
    ThumbsUp,
}

impl Gesture {
    pub const ALL: [Gesture; 7] = [Gesture::Wave, Gesture::Point, Gesture::Nod, Gesture::Shrug, Gesture::Think, Gesture::Cheer, Gesture::ThumbsUp];
}

/// How a character looks. Colours are "#rrggbb".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FigureLook {
    #[serde(default)]
    pub kind: FigureKind,
    pub skin: String,
    #[serde(default)]
    pub hair: HairStyle,
    pub hair_colour: String,
    #[serde(default)]
    pub cover: HeadCover,
    #[serde(default = "white")]
    pub cover_colour: String,
    /// Shirt, dress or thobe.
    pub top: String,
    pub bottom: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub glasses: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub beard: bool,
    /// A long robe (thobe or abaya) instead of a top and trousers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub robe: bool,
    /// Made to look like a real person from their photo or video: only with
    /// their consent, and the ready-to-post check asks for the AI label.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_photo: bool,
}

fn white() -> String {
    "#ffffff".into()
}

impl Default for FigureLook {
    fn default() -> FigureLook {
        FigureLook {
            kind: FigureKind::Woman,
            skin: "#e0ac8a".into(),
            hair: HairStyle::Long,
            hair_colour: "#3b2a20".into(),
            cover: HeadCover::None,
            cover_colour: white(),
            top: "#3d7be0".into(),
            bottom: "#2b2f3a".into(),
            glasses: false,
            beard: false,
            robe: false,
            from_photo: false,
        }
    }
}

/// A move at a moment, counted from the start of the scene.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub at: Time,
    pub gesture: Gesture,
}

/// A character in the scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Figure {
    pub id: Id,
    #[serde(default)]
    pub name: String,
    pub look: FigureLook,
    /// Left (-1) to right (1) across the stage.
    #[serde(default)]
    pub at: f32,
    /// Turned to the side, in degrees (0 faces the camera).
    #[serde(default)]
    pub turn: f32,
    /// The sound clip whose voice moves the lips (None: quiet).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<Move>,
}

/// An object in the scene, from the built-in set, a picture, or a 3D file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prop {
    pub id: Id,
    /// Which object ("desk", "plant", "productBox", "picture", "model" ...).
    pub kind: String,
    /// Left (-1) to right (1).
    #[serde(default)]
    pub x: f32,
    /// Front (0) to back (1).
    #[serde(default = "half")]
    pub depth: f32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f32,
    /// Main colour, else the object's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// A picture on it (a product photo on a box, a photo on a card).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// A 3D file (glTF, GLB or VRM) for kind "model".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Turns slowly while the scene plays (products).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spin: bool,
}

fn half() -> f32 {
    0.5
}

fn one() -> f32 {
    1.0
}

fn is_one(v: &f32) -> bool {
    *v == 1.0
}

/// A 3D scene shown from `start` for `duration`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stage {
    pub id: Id,
    pub start: Time,
    pub duration: Time,
    #[serde(default, skip_serializing_if = "StageStyle::is_default")]
    pub style: StageStyle,
    #[serde(default, skip_serializing_if = "Shot::is_default")]
    pub shot: Shot,
    #[serde(default, skip_serializing_if = "CameraMove::is_default")]
    pub camera: CameraMove,
    /// The place around ("studio", "office", "kitchen" ...). Empty: none,
    /// the scene is see-through over the video below.
    #[serde(default)]
    pub place: String,
    /// A picture behind everything (a photo, or a frame of a video).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<String>,
    /// The place's main colour, else its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    #[serde(default)]
    pub figures: Vec<Figure>,
    #[serde(default)]
    pub props: Vec<Prop>,
    /// When see-through: its centre, as shares of the frame, and its width
    /// as a share of the frame's width.
    #[serde(default = "half")]
    pub x: f32,
    #[serde(default = "half")]
    pub y: f32,
    #[serde(default = "one")]
    pub size: f32,
}

/// At most this many characters and objects in one scene, so it stays fast.
pub const MAX_FIGURES: usize = 6;
pub const MAX_PROPS: usize = 40;

/// "#rrggbb" as numbers.
pub fn hex_rgb(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

impl FigureLook {
    pub fn validate(&self) -> Result<(), String> {
        for (what, c) in [("skin", &self.skin), ("hair", &self.hair_colour), ("head cover", &self.cover_colour), ("top", &self.top), ("bottom", &self.bottom)] {
            if hex_rgb(c).is_none() {
                return Err(format!("the {what} colour {c:?} is not #rrggbb"));
            }
        }
        Ok(())
    }
}

impl Stage {
    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    pub fn shows_at(&self, t: Time) -> bool {
        self.start <= t && t < self.end()
    }

    /// Whether it covers the whole frame (a place or a picture behind).
    pub fn is_full(&self) -> bool {
        !self.place.is_empty() || self.backdrop.is_some()
    }

    pub fn figure(&self, id: &Id) -> Option<&Figure> {
        self.figures.iter().find(|f| &f.id == id)
    }

    /// Whether a character looks like a real person (needs the AI label).
    pub fn copies_a_person(&self) -> bool {
        self.figures.iter().any(|f| f.look.from_photo)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.duration.0 <= 0 || self.start.is_negative() {
            return Err(format!("scene {} needs a start and a length", self.id));
        }
        if self.figures.len() > MAX_FIGURES {
            return Err(format!("a scene holds at most {MAX_FIGURES} characters"));
        }
        if self.props.len() > MAX_PROPS {
            return Err(format!("a scene holds at most {MAX_PROPS} objects"));
        }
        if !(self.size > 0.05 && self.size <= 2.0) || !(0.0..=1.0).contains(&self.x) || !(0.0..=1.0).contains(&self.y) {
            return Err("the scene's place on the frame is off the picture".into());
        }
        if let Some(t) = &self.tint {
            hex_rgb(t).ok_or_else(|| format!("the scene colour {t:?} is not #rrggbb"))?;
        }
        for (i, f) in self.figures.iter().enumerate() {
            f.look.validate()?;
            if self.figures[..i].iter().any(|g| g.id == f.id) {
                return Err(format!("two characters share the id {}", f.id));
            }
            if !(-1.5..=1.5).contains(&f.at) || !f.turn.is_finite() {
                return Err(format!("character {} is off the stage", f.id));
            }
        }
        for (i, p) in self.props.iter().enumerate() {
            if p.kind.trim().is_empty() {
                return Err("an object needs a kind".into());
            }
            if self.props[..i].iter().any(|q| q.id == p.id) {
                return Err(format!("two objects share the id {}", p.id));
            }
            if !(0.05..=10.0).contains(&p.scale) || !(-2.0..=2.0).contains(&p.x) || !(0.0..=1.0).contains(&p.depth) {
                return Err(format!("object {} is off the stage", p.id));
            }
            if let Some(c) = &p.colour {
                hex_rgb(c).ok_or_else(|| format!("the object colour {c:?} is not #rrggbb"))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage() -> Stage {
        Stage {
            id: "s".into(),
            start: Time::ZERO,
            duration: Time::from_seconds(3.0),
            style: StageStyle::Cartoon,
            shot: Shot::Medium,
            camera: CameraMove::Drift,
            place: String::new(),
            backdrop: None,
            tint: None,
            figures: vec![Figure { id: "f".into(), name: String::new(), look: FigureLook::default(), at: 0.0, turn: 0.0, voice: None, moves: vec![] }],
            props: vec![],
            x: 0.5,
            y: 0.5,
            size: 1.0,
        }
    }

    #[test]
    fn small_json_round_trip() {
        let s = stage();
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("style"), "defaults stay out of the file: {json}");
        let back: Stage = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        assert!(!s.is_full());
        assert!(s.validate().is_ok());
    }

    #[test]
    fn bad_colours_and_twins_are_refused() {
        let mut s = stage();
        s.figures[0].look.skin = "pink".into();
        assert!(s.validate().is_err());
        let mut s = stage();
        s.figures.push(s.figures[0].clone());
        assert!(s.validate().is_err());
        let mut s = stage();
        s.duration = Time::ZERO;
        assert!(s.validate().is_err());
    }

    #[test]
    fn hex_colours() {
        assert_eq!(hex_rgb("#ff8000"), Some([255, 128, 0]));
        assert_eq!(hex_rgb("ff8000"), None);
        assert_eq!(hex_rgb("#ff80"), None);
    }
}
