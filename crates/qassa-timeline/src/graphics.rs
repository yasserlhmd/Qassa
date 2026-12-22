//! Things drawn over the picture that are not captions: titles (text on
//! screen for a set time, such as the hook of a short) and the brand kit (a
//! logo and handle in a corner, and an accent colour).

use crate::model::{Id, Timeline, TrackKind};
use crate::time::Time;
use serde::{Deserialize, Serialize};

/// Ready-made title looks, each tuned to read on a phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TitleLook {
    /// Big white words with a dark outline near the top: the hook of a short.
    #[default]
    Hook,
    /// Words on a box in the accent colour, in the middle.
    Banner,
    /// Smaller words on a soft dark box near the top: a note or a label.
    Note,
    /// Very big words in the middle, sized by how many there are: a card
    /// that is only words.
    Card,
}

/// How a title comes on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TitleMotion {
    /// Softly fades in and out.
    #[default]
    Fade,
    /// Grows in with a little bounce.
    Pop,
    /// Rises into place from a little below.
    Slide,
    /// Types itself out, word by word.
    Type,
}

impl TitleMotion {
    fn is_fade(&self) -> bool {
        *self == TitleMotion::Fade
    }
}

/// Where the progress bar runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BarPlace {
    Top,
    #[default]
    Bottom,
}

/// A thin bar in the accent colour that fills as the video plays, so
/// viewers see how much is left (it keeps them watching to the end).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressBar {
    #[serde(default)]
    pub place: BarPlace,
}

/// Text on the video from `start` for `duration`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Title {
    pub id: Id,
    pub text: String,
    pub start: Time,
    pub duration: Time,
    #[serde(default)]
    pub look: TitleLook,
    #[serde(default, skip_serializing_if = "TitleMotion::is_fade")]
    pub motion: TitleMotion,
    /// Follows something moving in the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<crate::pin::Pin>,
}

impl Title {
    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    /// True while the title is on screen.
    pub fn shows_at(&self, t: Time) -> bool {
        self.start <= t && t < self.end()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.text.trim().is_empty() {
            return Err("a title needs some words".into());
        }
        if self.text.chars().count() > 200 {
            return Err("a title can have at most 200 letters".into());
        }
        if self.start < Time::ZERO {
            return Err("a title cannot start before zero".into());
        }
        if self.duration <= Time::ZERO {
            return Err("a title must last some time".into());
        }
        if let Some(p) = &self.pin {
            p.validate()?;
        }
        Ok(())
    }
}

/// What goes behind the person when the background is removed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Backdrop {
    /// The original background, softly blurred: the person stands out.
    Blur,
    /// A plain colour, "#rrggbb".
    Color { color: String },
    /// A picture, filling the frame.
    Image { path: String },
}

impl Backdrop {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Backdrop::Color { color } if parse_hex(color).is_none() => Err(format!("the colour must look like #1fa2ff, got {color}")),
            Backdrop::Image { path } if path.trim().is_empty() => Err("choose a picture for the background".into()),
            _ => Ok(()),
        }
    }

    /// The colour as RGB, for a colour backdrop.
    pub fn rgb(&self) -> Option<[u8; 3]> {
        match self {
            Backdrop::Color { color } => parse_hex(color),
            _ => None,
        }
    }
}

/// A plain-coloured screen (green or blue) behind the person, taken out.
/// What was the screen shows the clips on the tracks below, or the clip's
/// backdrop when it has one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GreenScreen {
    /// The screen's colour, "#rrggbb".
    pub color: String,
    /// How wide a range of shades around the colour goes: 0 only the colour
    /// itself, 1 anything close to it.
    #[serde(default = "half")]
    pub strength: f32,
}

fn half() -> f32 {
    0.5
}

impl GreenScreen {
    /// A green screen at the usual strength.
    pub fn green() -> GreenScreen {
        GreenScreen { color: "#00b140".into(), strength: 0.5 }
    }

    pub fn validate(&self) -> Result<(), String> {
        if parse_hex(&self.color).is_none() {
            return Err(format!("the colour must look like #00b140, got {}", self.color));
        }
        if !(0.0..=1.0).contains(&self.strength) {
            return Err("strength goes from 0 to 1".into());
        }
        Ok(())
    }

    pub fn rgb(&self) -> [u8; 3] {
        parse_hex(&self.color).unwrap_or([0, 177, 64])
    }
}

/// An emoji or sticker placed on the picture for a while.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sticker {
    pub id: Id,
    /// Which picture: the emoji's code points, "1f525" (fire), or a
    /// built-in line icon, "icon-heart".
    pub emoji: String,
    /// Centre, as fractions of the frame's width and height (0 to 1).
    pub x: f32,
    pub y: f32,
    /// Size as a fraction of the frame's shorter side.
    pub size: f32,
    pub start: Time,
    pub duration: Time,
    /// Keeps moving while it is on screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animate: Option<Animate>,
    /// Follows something moving in the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<crate::pin::Pin>,
    /// A line icon's colour ("#rrggbb"); emoji keep their own colours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
}

/// The prefix of a built-in line icon's name.
pub const ICON_PREFIX: &str = "icon-";

/// A loop a sticker or a small library item keeps doing while it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Animate {
    Bounce,
    Pulse,
    Wiggle,
    Spin,
    Float,
    /// A line icon draws itself on, line by line, then stays (others stay still).
    Draw,
}

impl Sticker {
    pub fn validate(&self) -> Result<(), String> {
        let emoji = !self.emoji.is_empty() && self.emoji.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        let icon =
            self.emoji.strip_prefix(ICON_PREFIX).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
        if !emoji && !icon {
            return Err("unknown sticker".into());
        }
        if self.colour.as_deref().is_some_and(|c| parse_hex(c).is_none()) {
            return Err("a colour is #rrggbb".into());
        }
        if !(0.0..=1.0).contains(&self.x) || !(0.0..=1.0).contains(&self.y) || !(0.03..=1.0).contains(&self.size) {
            return Err("a sticker must sit on the picture".into());
        }
        if self.duration.0 <= 0 || self.start.is_negative() {
            return Err("a sticker must last some time".into());
        }
        if let Some(p) = &self.pin {
            p.validate()?;
        }
        Ok(())
    }

    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    pub fn shows_at(&self, t: Time) -> bool {
        self.start <= t && t < self.end()
    }

    /// The built-in line icon's name ("heart"), when it is one.
    pub fn icon(&self) -> Option<&str> {
        self.emoji.strip_prefix(ICON_PREFIX)
    }
}

/// A library item on the picture for a while: a shape, a text holder, a call
/// to action, a sticker, a full-frame card, or an intro or outro.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overlay {
    pub id: Id,
    /// The library item it came from ("card-time-later-sunny").
    pub item: String,
    /// Its file, relative to the library folder ("cards/time-later-sunny.svg").
    pub file: String,
    /// Centre, as fractions of the frame's width and height (0 to 1).
    pub x: f32,
    pub y: f32,
    /// Width as a fraction of the frame's width.
    pub size: f32,
    pub start: Time,
    pub duration: Time,
    /// The words in its text fields, by field id.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub texts: std::collections::BTreeMap<String, String>,
    /// Fills the whole frame (cards, intros, outros).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full: bool,
    /// Keeps its own colours instead of the brand colour.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed_colours: bool,
    /// How each text field fits (from the library).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<OverlayField>,
    /// Keeps moving while it is on screen (small items only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animate: Option<Animate>,
}

/// How a text field of an overlay fits its box.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayField {
    pub id: String,
    /// Lines the words may wrap onto.
    pub max_lines: u8,
    /// The box's width, in the picture's own units (0 when unknown).
    pub w: f32,
    /// The words' size there (0 when unknown).
    pub size: f32,
}

/// Whether `file` names a file inside the library folder: plain names
/// joined by "/", so it can never leave the folder (no "..", no drive or
/// root, on any system).
pub fn is_library_path(file: &str) -> bool {
    !file.is_empty()
        && file
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != ".." && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
}

impl Overlay {
    pub fn validate(&self) -> Result<(), String> {
        let file_ok = is_library_path(&self.file) && (self.file.ends_with(".svg") || self.file.ends_with(".json"));
        if self.item.is_empty() || !file_ok {
            return Err("unknown library item".into());
        }
        if !(0.0..=1.0).contains(&self.x) || !(0.0..=1.0).contains(&self.y) || !(0.03..=1.0).contains(&self.size) {
            return Err("a library item must sit on the picture".into());
        }
        if self.duration.0 <= 0 || self.start.is_negative() {
            return Err("a library item must last some time".into());
        }
        if self.texts.values().any(|t| t.chars().count() > 200) {
            return Err("the words are too long".into());
        }
        Ok(())
    }

    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    pub fn shows_at(&self, t: Time) -> bool {
        self.start <= t && t < self.end()
    }
}

/// The overlays, moved along with the picture they start on.
pub(crate) fn follow_overlays(before: &Timeline, after: &Timeline) -> Vec<Overlay> {
    let mut out: Vec<Overlay> = before
        .overlays
        .iter()
        .map(|s| match where_now(before, after, s.start) {
            Some(start) => Overlay { start, ..s.clone() },
            None => s.clone(),
        })
        .collect();
    out.sort_by_key(|s| s.start);
    out
}

/// The stickers, moved along with the picture they start on (see [`follow_titles`]).
pub(crate) fn follow_stickers(before: &Timeline, after: &Timeline) -> Vec<Sticker> {
    let mut out: Vec<Sticker> = before
        .stickers
        .iter()
        .map(|s| match where_now(before, after, s.start) {
            Some(start) => Sticker { start, ..s.clone() },
            None => s.clone(),
        })
        .collect();
    out.sort_by_key(|s| s.start);
    out
}

/// How one clip gives way to the next on the same track. Stored on the
/// clip that comes in; centred on the cut, so it needs no extra footage
/// (each side's edge frame is held if the file runs out).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: crate::Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransitionKind {
    /// The pictures blend into each other and the sounds cross over.
    Fade,
    /// Fade out to black, then in from black (picture and sound).
    Dip,
    /// A white flash over the cut.
    Flash,
    /// A quick push in on the cut.
    ZoomPunch,
    /// The picture shakes over the cut.
    Shake,
    /// The picture spins away and the next spins in.
    Spin,
    /// A fast blurred slide sideways.
    WhipPan,
    /// Colour split and torn lines over the cut.
    Glitch,
}

impl TransitionKind {
    /// The meme kinds cut in the middle and play an effect over the cut.
    pub fn is_effect(self) -> bool {
        !matches!(self, TransitionKind::Fade | TransitionKind::Dip)
    }
}

/// Longest transition offered.
pub const MAX_TRANSITION: crate::Time = crate::Time(crate::TICKS_PER_SECOND * 2);

impl Transition {
    pub fn validate(&self) -> Result<(), String> {
        if self.duration.0 <= 0 || self.duration > MAX_TRANSITION {
            return Err("a transition lasts between a moment and 2 seconds".into());
        }
        Ok(())
    }
}

/// How a clip's picture is coloured. Every amount is from -1 to 1 and 0
/// leaves the picture as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    /// Which ready-made look this came from, for the interface ("warm").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Brighter or darker, mostly in the middle tones.
    #[serde(default)]
    pub light: f32,
    #[serde(default)]
    pub contrast: f32,
    /// Saturation: -1 is black and white.
    #[serde(default)]
    pub colour: f32,
    /// Warmer (orange) or cooler (blue).
    #[serde(default)]
    pub warmth: f32,
    /// Lifts the blacks for a soft, filmic look (0 to 1).
    #[serde(default)]
    pub fade: f32,
    /// Film grain, a fine moving noise (0 to 1). Not colour: a LUT cannot hold it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub grain: f32,
    /// Darker edges that draw the eye to the middle (0 to 1).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub vignette: f32,
    /// Black bars above and below for a 2.39:1 cinema frame.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub letterbox: bool,
    /// Green (-1) to magenta (1), the other half of white balance.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tint: f32,
    /// Opens up (1) or deepens (-1) the dark parts only.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub shadows: f32,
    /// Brings back (-1) or brightens (1) the bright parts only.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub highlights: f32,
    /// A colour grade from another app or a colourist: a .cube file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lut: Option<String>,
    /// How much of the .cube grade shows (0 to 1; unset is all of it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lut_mix: Option<f32>,
    /// Colour steps after the main look, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<crate::grade::GradeNode>,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// The width-to-height shape inside letterbox bars.
pub const LETTERBOX_ASPECT: f32 = 2.39;

impl Look {
    pub fn validate(&self) -> Result<(), String> {
        let all = [self.light, self.contrast, self.colour, self.warmth, self.fade, self.grain, self.vignette, self.tint, self.shadows, self.highlights];
        if all.iter().any(|v| !v.is_finite() || !(-1.0..=1.0).contains(v)) || self.fade < 0.0 || self.grain < 0.0 || self.vignette < 0.0 {
            return Err("look amounts go from -1 to 1".into());
        }
        if self.lut_mix.is_some_and(|m| !m.is_finite() || !(0.0..=1.0).contains(&m)) {
            return Err("the .cube grade's strength goes from 0 to 1".into());
        }
        if self.lut.as_deref().is_some_and(|p| p.trim().is_empty()) {
            return Err("pick a .cube file".into());
        }
        if self.nodes.len() > crate::grade::MAX_NODES {
            return Err(format!("a clip can have at most {} colour steps", crate::grade::MAX_NODES));
        }
        for n in &self.nodes {
            n.validate()?;
        }
        Ok(())
    }

    /// True when it changes nothing and holds nothing to keep: a colour step
    /// turned off, or a .cube grade turned all the way down, is kept for later.
    pub fn is_plain(&self) -> bool {
        self.colour_is_plain() && !self.has_finish() && self.nodes.is_empty() && self.lut.is_none()
    }

    /// True when it leaves the colours alone (grain, edges and bars aside).
    pub fn colour_is_plain(&self) -> bool {
        [self.light, self.contrast, self.colour, self.warmth, self.fade, self.tint, self.shadows, self.highlights].iter().all(|v| v.abs() < 1e-4)
            && self.lut_strength() < 1e-4
            && self.nodes.iter().all(|n| n.is_plain())
    }

    /// How much of the .cube grade shows (0 without one).
    pub fn lut_strength(&self) -> f32 {
        if self.lut.is_some() {
            self.lut_mix.unwrap_or(1.0).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// True when it adds grain, dark edges or bars.
    pub fn has_finish(&self) -> bool {
        self.grain > 1e-4 || self.vignette > 1e-4 || self.letterbox
    }

    /// The letterbox bar height in pixels for a `w` by `h` picture: what
    /// leaves a 2.39:1 band in the middle, or 0 when the picture is already
    /// that wide or wider. Bars are for wide pictures only: on a tall or
    /// square one they would black out most of it.
    pub fn letterbox_bar(w: u32, h: u32) -> u32 {
        if h >= w {
            return 0;
        }
        let band = (w as f32 / LETTERBOX_ASPECT).round() as u32;
        if band >= h {
            0
        } else {
            (h - band) / 2
        }
    }
}

/// Which corner the logo and handle sit in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Corner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

/// The creator's look, set once and put on every video.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Brand {
    /// A picture file (PNG with a clear background works best).
    pub logo: Option<String>,
    /// Such as "@yaser". Shown next to the logo.
    pub handle: String,
    pub corner: Corner,
    /// "#rrggbb": lights up the spoken word in captions and fills banners.
    pub accent: String,
    /// Whether the logo and handle are drawn on this video.
    pub show: bool,
    /// The brand's other colours ("#rrggbb"), offered first wherever a
    /// colour is picked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colours: Vec<String>,
}

impl Default for Brand {
    fn default() -> Brand {
        Brand { logo: None, handle: String::new(), corner: Corner::TopRight, accent: DEFAULT_ACCENT.into(), show: true, colours: Vec::new() }
    }
}

pub const DEFAULT_ACCENT: &str = "#ff7a45";

impl Brand {
    /// The accent as RGB, if it is a valid "#rrggbb".
    pub fn accent_rgb(&self) -> Option<[u8; 3]> {
        parse_hex(&self.accent)
    }

    /// True when there is anything to draw in the corner.
    pub fn has_mark(&self) -> bool {
        self.show && (self.logo.as_deref().is_some_and(|l| !l.is_empty()) || !self.handle.trim().is_empty())
    }

    pub fn validate(&self) -> Result<(), String> {
        if parse_hex(&self.accent).is_none() {
            return Err(format!("the accent colour must look like #ff7a45, got {}", self.accent));
        }
        if self.handle.chars().count() > 40 {
            return Err("the handle can have at most 40 letters".into());
        }
        if self.colours.len() > 8 {
            return Err("a brand can have at most 8 colours".into());
        }
        if let Some(bad) = self.colours.iter().find(|c| parse_hex(c).is_none()) {
            return Err(format!("brand colours must look like #ff7a45, got {bad}"));
        }
        Ok(())
    }
}

/// The titles of `before`, moved to where the picture each one starts on
/// went in `after` (after cuts or a part moved). A title whose start was cut
/// away moves to the next picture that is kept.
pub(crate) fn follow_titles(before: &Timeline, after: &Timeline) -> Vec<Title> {
    let mut out: Vec<Title> = before
        .titles
        .iter()
        .map(|t| match where_now(before, after, t.start) {
            Some(start) => Title { start, ..t.clone() },
            None => t.clone(),
        })
        .collect();
    out.sort_by_key(|t| t.start);
    out
}

fn where_now(before: &Timeline, after: &Timeline, t: Time) -> Option<Time> {
    let video = |tl: &Timeline| tl.tracks.iter().filter(|tr| tr.kind == TrackKind::Video).flat_map(|tr| tr.clips.iter()).cloned().collect::<Vec<_>>();
    let clip = video(before).into_iter().find(|c| c.start <= t && t < c.end())?;
    let src = clip.source_at(t);
    let mut next: Option<(Time, Time)> = None; // (source_in, timeline start) of the next kept piece
    for c in video(after).into_iter().filter(|c| c.asset == clip.asset) {
        if c.source_in <= src && src < c.source_out() {
            return Some(c.timeline_at(src));
        }
        if c.source_in > src && next.is_none_or(|(s, _)| c.source_in < s) {
            next = Some((c.source_in, c.start));
        }
    }
    next.map(|(_, start)| start)
}

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([v(0)?, v(2)?, v(4)?])
}

/// Turning, mirroring and cropping a clip's picture, applied to the source
/// before it is fitted into the frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Picture {
    /// Quarter turns clockwise: 0, 90, 180 or 270.
    pub rotate: u16,
    /// Mirror left to right.
    pub flip_x: bool,
    /// Upside down.
    pub flip_y: bool,
    /// How much is cut off each side, as a part of the source (before
    /// turning): left, top, right, bottom.
    pub crop: [f32; 4],
}

impl Picture {
    pub fn validate(&self) -> Result<(), String> {
        if ![0, 90, 180, 270].contains(&self.rotate) {
            return Err("turn by quarter turns only".into());
        }
        let [l, t, r, b] = self.crop;
        if self.crop.iter().any(|c| !(0.0..0.9).contains(c)) || l + r > 0.9 || t + b > 0.9 {
            return Err("the crop leaves too little of the picture".into());
        }
        Ok(())
    }

    pub fn is_plain(&self) -> bool {
        self.rotate == 0 && !self.flip_x && !self.flip_y && self.crop.iter().all(|c| *c < 1e-4)
    }

    /// The part of a `w` x `h` source that stays, in pixels: x, y, width, height.
    pub fn crop_rect(&self, w: u32, h: u32) -> (u32, u32, u32, u32) {
        let [l, t, r, b] = self.crop;
        let x = (l * w as f32).round() as u32;
        let y = (t * h as f32).round() as u32;
        let cw = ((1.0 - l - r) * w as f32).round().max(1.0) as u32;
        let ch = ((1.0 - t - b) * h as f32).round().max(1.0) as u32;
        (x.min(w - 1), y.min(h - 1), cw.min(w - x.min(w - 1)), ch.min(h - y.min(h - 1)))
    }

    /// Width and height after cropping and turning a `w` x `h` source.
    pub fn shown_size(&self, w: u32, h: u32) -> (u32, u32) {
        let (_, _, cw, ch) = self.crop_rect(w, h);
        if self.rotate % 180 == 90 {
            (ch, cw)
        } else {
            (cw, ch)
        }
    }
}

/// A note on the timeline at one moment ("good bit", "add B-roll here").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub id: Id,
    pub at: Time,
    #[serde(default)]
    pub label: String,
}

/// Where a clip's picture sits instead of filling the frame: a box, in
/// parts of the frame (picture in picture, split screen).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    /// Left and top edges of the box.
    pub x: f32,
    pub y: f32,
    /// Width and height of the box.
    pub w: f32,
    pub h: f32,
    /// Rounded corners, as a part of the box's short side (0 to 0.5).
    #[serde(default)]
    pub round: f32,
    /// A thin white edge around the box.
    #[serde(default)]
    pub border: bool,
}

impl Layout {
    pub fn validate(&self) -> Result<(), String> {
        let ok = |v: f32| v.is_finite();
        if ![self.x, self.y, self.w, self.h, self.round].into_iter().all(ok) {
            return Err("the box is not a number".into());
        }
        if !(0.05..=1.0).contains(&self.w) || !(0.05..=1.0).contains(&self.h) {
            return Err("the box is too small or too big".into());
        }
        if self.x < -1e-4 || self.y < -1e-4 || self.x + self.w > 1.0 + 1e-4 || self.y + self.h > 1.0 + 1e-4 {
            return Err("the box goes outside the frame".into());
        }
        if !(0.0..=0.5).contains(&self.round) {
            return Err("corners can be rounded up to half the box".into());
        }
        Ok(())
    }

    /// The whole frame, as without a layout.
    pub fn is_full(&self) -> bool {
        self.x.abs() < 1e-4 && self.y.abs() < 1e-4 && (self.w - 1.0).abs() < 1e-4 && (self.h - 1.0).abs() < 1e-4 && self.round < 1e-4 && !self.border
    }

    /// A small picture in a corner, `size` of the frame's short side wide
    /// (for a picture as wide as it is tall), keeping the picture's shape
    /// (`aspect` = its width / height) in a `frame_w` x `frame_h` frame.
    pub fn corner(corner: Corner, size: f32, aspect: f32, frame_w: u32, frame_h: u32) -> Layout {
        let (fw, fh) = (frame_w.max(1) as f32, frame_h.max(1) as f32);
        let short = fw.min(fh);
        let area = (size.clamp(0.15, 0.6) * short).powi(2);
        let aspect = aspect.clamp(0.25, 4.0);
        // Pixels, same area whatever the shape, never wider or taller than most of the frame.
        let mut pw = (area * aspect).sqrt();
        let mut ph = pw / aspect;
        let fit = (fw * 0.6 / pw).min(fh * 0.6 / ph).min(1.0);
        pw *= fit;
        ph *= fit;
        let margin = short * 0.04;
        let (w, h) = (pw / fw, ph / fh);
        let (mx, my) = (margin / fw, margin / fh);
        let x = if matches!(corner, Corner::TopLeft | Corner::BottomLeft) { mx } else { 1.0 - mx - w };
        let y = if matches!(corner, Corner::TopLeft | Corner::TopRight) { my } else { 1.0 - my - h };
        Layout { x, y, w, h, round: 0.08, border: true }
    }

    /// The same box for a frame of another shape: halves turn into the
    /// halves that suit the new frame, and a box keeps its corner, its
    /// picture's shape and its size against the frame's short side.
    pub fn refit(&self, from: (u32, u32), to: (u32, u32)) -> Layout {
        if self.is_full() {
            return *self;
        }
        let half = self.round == 0.0 && !self.border && ((self.w == 0.5 && self.h == 1.0) || (self.w == 1.0 && self.h == 0.5));
        if half {
            return Layout::half(self.x == 0.0 && self.y == 0.0, to.0 >= to.1);
        }
        let (fw, fh) = (from.0.max(1) as f32, from.1.max(1) as f32);
        let (pw, ph) = (self.w * fw, self.h * fh);
        let size = (pw * ph).sqrt() / fw.min(fh);
        let (cx, cy) = (self.x + self.w / 2.0, self.y + self.h / 2.0);
        let corner = match (cx < 0.5, cy < 0.5) {
            (true, true) => Corner::TopLeft,
            (false, true) => Corner::TopRight,
            (true, false) => Corner::BottomLeft,
            (false, false) => Corner::BottomRight,
        };
        Layout { round: self.round, border: self.border, ..Layout::corner(corner, size, pw / ph.max(1.0), to.0, to.1) }
    }

    /// One half of the frame: left/right side by side, or top/bottom.
    pub fn half(first: bool, side_by_side: bool) -> Layout {
        let o = if first { 0.0 } else { 0.5 };
        if side_by_side {
            Layout { x: o, y: 0.0, w: 0.5, h: 1.0, round: 0.0, border: false }
        } else {
            Layout { x: 0.0, y: o, w: 1.0, h: 0.5, round: 0.0, border: false }
        }
    }
}

/// Where to put clips, as the buttons offer it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Place {
    /// Fill the frame again.
    Full,
    /// Small, in a corner; `size` is a part of the frame's short side.
    Corner { corner: Corner, size: f32 },
    /// Two clips share the frame: the first on the left (or top in a tall
    /// frame), the second on the other half.
    Split,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_parses_only_full_hex() {
        let b = |a: &str| Brand { accent: a.into(), ..Brand::default() };
        assert_eq!(b("#FF7a45").accent_rgb(), Some([255, 122, 69]));
        assert_eq!(b("ff7a45").accent_rgb(), None);
        assert_eq!(b("#fff").accent_rgb(), None);
        assert!(b("#zzzzzz").validate().is_err());
    }

    #[test]
    fn a_mark_needs_a_logo_or_handle_and_show() {
        assert!(!Brand::default().has_mark());
        assert!(Brand { handle: "@me".into(), ..Brand::default() }.has_mark());
        assert!(!Brand { handle: "@me".into(), show: false, ..Brand::default() }.has_mark());
    }
}
