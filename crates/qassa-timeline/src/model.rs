//! The timeline document: what a project *is*, independent of any engine.

use crate::captions::{CaptionStyle, Transcript};
use crate::framing::Framing;
use crate::graphics::{Brand, Title};
use crate::time::{Rational, Time};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Current version of the serialized format. Bump when the JSON shape changes
/// and add a migration in [`crate::Timeline::from_json`].
///
/// 2: AI marks may hold kinds this version doesn't know ([`AiKind::Unknown`]).
/// A project from a newer format opens read-only and is never saved, so an
/// older Qassa can't drop what it doesn't understand (such as an AI mark).
pub const FORMAT_VERSION: u32 = 2;

/// A stable identifier chosen by whoever creates the object (UI, AI agent,
/// importer). Ids are part of operations, so replaying the same operations
/// always gives the same document.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Id(pub String);

impl Id {
    pub fn new(s: impl Into<String>) -> Id {
        Id(s.into())
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for Id {
    fn from(s: &str) -> Id {
        Id(s.to_owned())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub fps: Rational,
    pub sample_rate: u32,
}

impl Default for Settings {
    /// Vertical 1080x1920 at 30 fps: the shape most creators publish in.
    fn default() -> Settings {
        Settings { width: 1080, height: 1920, fps: Rational::new(30, 1), sample_rate: 48_000 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AssetKind {
    Video,
    Audio,
    Image,
}

/// A media file the project uses. The file itself is never copied in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: Id,
    pub kind: AssetKind,
    /// Absolute path or URI of the original media.
    pub path: String,
    /// Length of the media. Images use [`Time::ZERO`] (any duration allowed).
    pub duration: Time,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub has_audio: bool,
    /// Which sound to use when the file has more than one, and which ears.
    #[serde(default, skip_serializing_if = "AudioSetup::is_plain")]
    pub audio: AudioSetup,
}

impl Asset {
    /// Whether the media limits how long a clip of it can be.
    pub fn is_bounded(&self) -> bool {
        self.kind != AssetKind::Image
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrackKind {
    Video,
    Audio,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: Id,
    pub kind: TrackKind,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub locked: bool,
    /// Music on this track gets quieter while someone talks on the others.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub duck: bool,
    /// Clips sorted by `start`, never overlapping.
    #[serde(default)]
    pub clips: Vec<Clip>,
}

impl Track {
    pub fn new(id: impl Into<Id>, kind: TrackKind) -> Track {
        Track { id: id.into(), kind, name: String::new(), muted: false, hidden: false, locked: false, duck: false, clips: Vec::new() }
    }

    /// End of the last clip.
    pub fn end(&self) -> Time {
        self.clips.last().map(|c| c.end()).unwrap_or(Time::ZERO)
    }
}

/// A piece of an asset placed on a track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: Id,
    pub asset: Id,
    /// Position on the timeline.
    pub start: Time,
    /// Where in the source media the clip begins.
    pub source_in: Time,
    pub duration: Time,
    /// Linear gain, 1.0 = unchanged.
    #[serde(default = "one")]
    pub volume: f32,
    /// Fill the frame and follow these focus points; None shows the whole picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framing: Option<Framing>,
    /// Play a cleaned-up copy of the voice: less noise, even loudness.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clean_voice: bool,
    /// How the cleaned voice sounds.
    #[serde(default, skip_serializing_if = "VoicePreset::is_default")]
    pub voice: VoicePreset,
    /// The person stays and what is behind them is replaced by this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<crate::graphics::Backdrop>,
    /// A green or blue screen taken out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub green_screen: Option<crate::graphics::GreenScreen>,
    /// Shake taken out (a little zoomed in to hide the moved edges).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub steady: bool,
    /// Colour: light, contrast, saturation, warmth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<crate::graphics::Look>,
    /// How the clip before it on the track gives way to this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<crate::graphics::Transition>,
    /// Keyframes: zoom, position and fade over time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<crate::motion::Motion>,
    /// Turned, mirrored or cropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<crate::graphics::Picture>,
    /// Playback speed: 2.0 plays twice as fast (the clip lasts half as long).
    #[serde(default = "one_f64", skip_serializing_if = "is_one")]
    pub speed: f64,
    /// In a box instead of filling the frame (picture in picture, split screen).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<crate::graphics::Layout>,
    /// Fades, left/right balance, bass and treble, volume over time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<crate::mix::Sound>,
    /// Blend mode and shape mask over what is below.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<crate::mix::Layer>,
    /// Speed changing as it plays (takes the place of `speed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp: Option<crate::ramp::Ramp>,
    /// Sound or picture plugins, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<crate::plugin::PluginUse>,
}

fn one_f64() -> f64 {
    1.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

/// Slowest and fastest speeds offered.
pub const MIN_SPEED: f64 = 0.25;
pub const MAX_SPEED: f64 = 4.0;

fn one() -> f32 {
    1.0
}

impl Clip {
    /// This clip with the sound settings of `other` (its volume, voice
    /// clean-up and how the cleaned voice sounds), for new sound that takes
    /// the place of `other`'s, so it sounds the way the person set it.
    pub fn with_sound_of(mut self, other: &Clip) -> Clip {
        self.volume = other.volume;
        self.clean_voice = other.clean_voice;
        self.voice = other.voice;
        self
    }

    pub fn new(id: impl Into<Id>, asset: impl Into<Id>, start: Time, source_in: Time, duration: Time) -> Clip {
        Clip {
            id: id.into(),
            asset: asset.into(),
            start,
            source_in,
            duration,
            volume: 1.0,
            framing: None,
            clean_voice: false,
            voice: VoicePreset::Studio,
            backdrop: None,
            green_screen: None,
            steady: false,
            look: None,
            transition: None,
            motion: None,
            picture: None,
            speed: 1.0,
            layout: None,
            sound: None,
            layer: None,
            ramp: None,
            plugins: Vec::new(),
        }
    }

    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    pub fn source_out(&self) -> Time {
        self.source_in + self.scaled(self.duration)
    }

    /// A stretch of timeline time as source time (at this clip's speed).
    pub fn scaled(&self, d: Time) -> Time {
        if let Some(r) = &self.ramp {
            return r.source_after(self.source_in, d.0 as f64) - self.source_in;
        }
        if self.speed == 1.0 {
            d
        } else {
            Time((d.0 as f64 * self.speed).round() as i64)
        }
    }

    /// A stretch of source time as timeline time.
    pub fn unscaled(&self, d: Time) -> Time {
        if let Some(r) = &self.ramp {
            return Time(r.play_length(self.source_in, self.source_in + d).floor() as i64);
        }
        if self.speed == 1.0 {
            d
        } else {
            Time((d.0 as f64 / self.speed).floor() as i64)
        }
    }

    /// The source time shown at timeline time `t`.
    pub fn source_at(&self, t: Time) -> Time {
        self.source_in + self.scaled(t - self.start)
    }

    /// Where source time `src` lands on the timeline.
    pub fn timeline_at(&self, src: Time) -> Time {
        self.start + self.unscaled(src - self.source_in)
    }
}

/// The whole editable project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub format_version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub assets: BTreeMap<Id, Asset>,
    /// Top of the list is drawn on top (for video tracks).
    #[serde(default)]
    pub tracks: Vec<Track>,
    /// What was said in each asset, by asset id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub transcripts: BTreeMap<Id, Transcript>,
    /// What was said, translated: per asset, in the asset's own time. The
    /// words are spread over the time of the sentence they translate.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub translations: BTreeMap<Id, Transcript>,
    /// How captions look.
    #[serde(default)]
    pub captions: CaptionStyle,
    /// Text on screen for a set time, in timeline time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub titles: Vec<Title>,
    /// Emoji and stickers on the picture, in time order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stickers: Vec<crate::graphics::Sticker>,
    /// Nested clips: groups of clips shown as one clip (by id).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub groups: BTreeMap<Id, crate::group::Group>,
    /// Confetti, snow, sparkles over the picture, in time order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub particles: Vec<crate::particles::Particles>,
    /// Library items on the picture, in time order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<crate::graphics::Overlay>,
    /// Notes at moments of the timeline, in time order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<crate::graphics::Marker>,
    /// The creator's logo, handle and accent colour, if this video uses them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<Brand>,
    /// A bar that fills as the video plays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<crate::graphics::ProgressBar>,
    /// Which series this video is an episode of, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<crate::Episode>,
    /// Files made by AI from a person's voice or face (a copy of a voice
    /// reading text, a reading changed into another voice, lips moved to new
    /// words, a talking photo), by asset id. The ready-to-post check asks
    /// for the platforms' AI label when one is used.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ai_made: BTreeMap<Id, AiMade>,
    /// 3D scenes (characters, objects, a place) on the picture, in time order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stages: Vec<crate::stage::Stage>,
    /// Pictures and clips found online (free stock), by asset id: where each
    /// came from, who made it and its licence. The ready-to-post check lists
    /// the credits they ask for and warns about share-alike licences.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub credits: BTreeMap<Id, Credit>,
}

/// Where a file found online came from and on what terms it may be used.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Credit {
    /// The page it was found on.
    pub source_url: String,
    /// Who made it, as the site names them.
    pub author: String,
    /// The licence's short name ("CC BY-SA 4.0", "CC0", "Pexels License").
    pub licence: String,
    /// The site it came from ("Openverse", "Wikimedia Commons", "Pexels", "Pixabay").
    #[serde(default)]
    pub site: String,
    /// Its title, if it has one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Where the licence can be read.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub licence_url: String,
}

impl Credit {
    /// The licence asks for the maker to be named (CC BY and CC BY-SA do;
    /// CC0 and the Pexels and Pixabay licences do not).
    pub fn needs_credit(&self) -> bool {
        let l = self.licence.to_ascii_lowercase().replace('-', " ");
        l.starts_with("cc by")
    }
    /// Share-alike: what is made with it must carry the same licence.
    pub fn share_alike(&self) -> bool {
        let l = self.licence.to_ascii_lowercase().replace('-', " ");
        l.starts_with("cc by sa")
    }
    /// Where a Creative Commons licence ("CC BY-SA 4.0", "CC0") can be read;
    /// None for any other.
    pub fn cc_url(licence: &str) -> Option<String> {
        let l = licence.trim().to_ascii_lowercase().replace('-', " ");
        if l.starts_with("cc0") {
            return Some("https://creativecommons.org/publicdomain/zero/1.0/".into());
        }
        let rest = l.strip_prefix("cc ")?;
        let (kind, version) = match rest.split_once(' ') {
            Some((k, v)) if k == "by" && v.starts_with("sa") => ("by-sa", v.trim_start_matches("sa").trim()),
            Some(("by", v)) => ("by", v.trim()),
            None if rest == "by" => ("by", ""),
            _ => return None,
        };
        let version = if version.is_empty() { "4.0" } else { version };
        version.chars().all(|c| c.is_ascii_digit() || c == '.').then(|| format!("https://creativecommons.org/licenses/{kind}/{version}/"))
    }
}

/// How a file was made with AI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AiKind {
    /// Text read by a copy of someone's voice.
    ClonedVoice,
    /// Someone's reading changed into another (consenting) person's voice.
    ConvertedVoice,
    /// A video of a (consenting) person whose lips were moved to match new words.
    LipSync,
    /// A still photo of a (consenting) person made to talk.
    TalkingPhoto,
    /// A picture made from words (v1.11): no real camera took it.
    MadePicture,
    /// A short video made from words.
    MadeClip,
    /// Music made from words.
    MadeMusic,
    /// A real photo moved in depth (2.5D): the photo is real, its movement
    /// and the parts it reveals are made up.
    DepthMotion,
    /// Made with AI in a way this version doesn't know (written by a newer
    /// Qassa). Still counted as AI, so the label is never dropped.
    #[serde(other)]
    Unknown,
}

impl AiKind {
    /// The picture was changed (a face), not only the sound. A kind this
    /// version doesn't know counts as a changed face: asking for the stricter
    /// label is the safe side.
    pub fn is_picture(self) -> bool {
        matches!(self, AiKind::LipSync | AiKind::TalkingPhoto | AiKind::Unknown)
    }

    /// Made from words or moved by AI (no person's voice or face copied).
    pub fn is_made(self) -> bool {
        matches!(self, AiKind::MadePicture | AiKind::MadeClip | AiKind::MadeMusic | AiKind::DepthMotion)
    }
}

/// The AI mark of one file: what made it and whose voice it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMade {
    pub kind: AiKind,
    /// Whose voice (or face) it is, as they gave their name.
    pub voice: String,
}

impl Default for Timeline {
    fn default() -> Timeline {
        Timeline {
            format_version: FORMAT_VERSION,
            settings: Settings::default(),
            assets: BTreeMap::new(),
            tracks: Vec::new(),
            transcripts: BTreeMap::new(),
            translations: BTreeMap::new(),
            captions: CaptionStyle::default(),
            titles: Vec::new(),
            stickers: Vec::new(),
            particles: Vec::new(),
            groups: BTreeMap::new(),
            overlays: Vec::new(),
            markers: Vec::new(),
            brand: None,
            progress: None,
            episode: None,
            ai_made: BTreeMap::new(),
            stages: Vec::new(),
            credits: BTreeMap::new(),
        }
    }
}

impl Timeline {
    /// The same video in a frame of another shape (`w` by `h`): boxes on
    /// the picture (picture in picture, split screen) are fitted again.
    pub fn reshape(&mut self, w: u32, h: u32) {
        let from = (self.settings.width, self.settings.height);
        for c in self.tracks.iter_mut().flat_map(|t| t.clips.iter_mut()) {
            c.layout = c.layout.map(|l| l.refit(from, (w, h)));
        }
        self.settings.width = w;
        self.settings.height = h;
    }

    pub fn duration(&self) -> Time {
        let tracks = self.tracks.iter().map(Track::end).max().unwrap_or(Time::ZERO);
        // A 3D scene can make a video on its own, with nothing filmed.
        self.stages.iter().map(|s| s.end()).fold(tracks, |a, b| a.max(b))
    }

    pub fn track(&self, id: &Id) -> Option<&Track> {
        self.tracks.iter().find(|t| &t.id == id)
    }

    pub fn track_index(&self, id: &Id) -> Option<usize> {
        self.tracks.iter().position(|t| &t.id == id)
    }

    /// Finds a clip and returns (track index, clip index).
    pub fn find_clip(&self, id: &Id) -> Option<(usize, usize)> {
        self.tracks.iter().enumerate().find_map(|(ti, t)| t.clips.iter().position(|c| &c.id == id).map(|ci| (ti, ci)))
    }

    pub fn clip(&self, id: &Id) -> Option<&Clip> {
        self.find_clip(id).map(|(t, c)| &self.tracks[t].clips[c])
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("timeline always serializes")
    }

    pub fn from_json(s: &str) -> Result<Timeline, serde_json::Error> {
        let mut tl: Timeline = serde_json::from_str(s)?;
        // 1 -> 2 changes nothing in the shape: older files are simply raised.
        // A newer number is kept, so `newer_format` can tell the app not to
        // save over what this version can't fully read.
        if tl.format_version < FORMAT_VERSION {
            tl.format_version = FORMAT_VERSION;
        }
        tl.sanitize();
        Ok(tl)
    }

    /// The file was written by a newer Qassa: it can be watched and exported
    /// but must not be saved, or what this version doesn't know is lost.
    pub fn newer_format(&self) -> bool {
        self.format_version > FORMAT_VERSION
    }

    /// Repairs what a damaged or hand-edited project file could hold, so it
    /// opens instead of breaking the app: impossible settings get defaults,
    /// clips that can't play and items that can't show are left out, and
    /// odd values come back into range. Returns how many things it changed.
    pub fn sanitize(&mut self) -> usize {
        let mut fixed = 0;
        let defaults = Settings::default();
        if self.settings.width < 16 || self.settings.width > 8192 || self.settings.height < 16 || self.settings.height > 8192 {
            self.settings.width = defaults.width;
            self.settings.height = defaults.height;
            fixed += 1;
        }
        // Even sizes: video encoders need them.
        if self.settings.width % 2 == 1 || self.settings.height % 2 == 1 {
            self.settings.width -= self.settings.width % 2;
            self.settings.height -= self.settings.height % 2;
            fixed += 1;
        }
        let fps = &self.settings.fps;
        if fps.num <= 0 || fps.den <= 0 || fps.num / fps.den > 240 || fps.num < fps.den {
            self.settings.fps = defaults.fps;
            fixed += 1;
        }
        if !(8_000..=192_000).contains(&self.settings.sample_rate) {
            self.settings.sample_rate = defaults.sample_rate;
            fixed += 1;
        }
        let before: usize = self.assets.len();
        self.assets.retain(|_, a| !a.duration.is_negative());
        fixed += before - self.assets.len();
        let assets = self.assets.clone();
        for track in &mut self.tracks {
            let before = track.clips.len();
            track.clips.retain(|c| {
                let Some(a) = assets.get(&c.asset) else { return false };
                let kind_fits = match (a.kind, track.kind) {
                    (AssetKind::Video | AssetKind::Image, TrackKind::Video) | (AssetKind::Audio, TrackKind::Audio) => true,
                    (AssetKind::Video, TrackKind::Audio) => a.has_audio,
                    _ => false,
                };
                kind_fits && c.duration.0 > 0 && !c.start.is_negative() && !c.source_in.is_negative()
            });
            fixed += before - track.clips.len();
            for c in &mut track.clips {
                if !c.volume.is_finite() || !(0.0..=4.0).contains(&c.volume) {
                    c.volume = if c.volume.is_finite() { c.volume.clamp(0.0, 4.0) } else { 1.0 };
                    fixed += 1;
                }
                if !c.speed.is_finite() || !(0.1..=16.0).contains(&c.speed) {
                    c.speed = 1.0;
                    fixed += 1;
                }
                if c.look.as_ref().is_some_and(|l| l.validate().is_err()) {
                    c.look = None;
                    fixed += 1;
                }
                if c.picture.as_ref().is_some_and(|x| x.validate().is_err()) {
                    c.picture = None;
                    fixed += 1;
                }
                if c.layout.as_ref().is_some_and(|x| x.validate().is_err()) {
                    c.layout = None;
                    fixed += 1;
                }
                if c.motion.as_ref().is_some_and(|x| x.validate().is_err()) {
                    c.motion = None;
                    fixed += 1;
                }
                if c.transition.as_ref().is_some_and(|x| x.validate().is_err()) {
                    c.transition = None;
                    fixed += 1;
                }
                if c.green_screen.as_ref().is_some_and(|x| x.validate().is_err()) {
                    c.green_screen = None;
                    fixed += 1;
                }
                if c.backdrop.as_ref().is_some_and(|x| x.validate().is_err()) {
                    c.backdrop = None;
                    fixed += 1;
                }
            }
            // In time order, and never two at once on a track: a clip that
            // starts under the one before it is left out.
            track.clips.sort_by_key(|c| c.start);
            let before = track.clips.len();
            let mut end = Time(i64::MIN);
            track.clips.retain(|c| {
                let ok = c.start >= end;
                if ok {
                    end = c.end();
                }
                ok
            });
            fixed += before - track.clips.len();
        }
        let n = self.titles.len() + self.stickers.len() + self.overlays.len() + self.markers.len();
        self.titles.retain(|x| x.validate().is_ok());
        self.stickers.retain(|x| x.validate().is_ok());
        self.particles.retain(|x| x.validate().is_ok());
        self.overlays.retain(|x| x.validate().is_ok());
        self.markers.retain(|m| !m.at.is_negative());
        fixed += n - (self.titles.len() + self.stickers.len() + self.overlays.len() + self.markers.len());
        if self.captions.validate().is_err() {
            self.captions = CaptionStyle { enabled: self.captions.enabled, ..CaptionStyle::default() };
            fixed += 1;
        }
        if self.brand.as_ref().is_some_and(|b| b.validate().is_err()) {
            self.brand = None;
            fixed += 1;
        }
        if self.episode.as_ref().is_some_and(|e| e.validate().is_err()) {
            self.episode = None;
            fixed += 1;
        }
        fixed
    }
}

/// Which ears a sound plays in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ears {
    /// As recorded.
    #[default]
    Both,
    /// The left side of the recording in both ears (the right was empty).
    Left,
    /// The right side of the recording in both ears.
    Right,
}

/// The sound of a file: how many sound tracks it has (OBS can record
/// several), which one plays, and in which ears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSetup {
    /// Number of sound tracks in the file; 0 or 1 means one.
    #[serde(default)]
    pub tracks: u32,
    /// The track that plays, counted from 0.
    #[serde(default)]
    pub track: u32,
    #[serde(default)]
    pub ears: Ears,
}

impl AudioSetup {
    /// The first track in both ears: nothing to remember.
    pub fn is_plain(&self) -> bool {
        self.track == 0 && self.ears == Ears::Both && self.tracks <= 1
    }
    /// What changes the sound itself (not the track count).
    pub fn is_default_pick(&self) -> bool {
        self.track == 0 && self.ears == Ears::Both
    }
}

/// How a cleaned voice sounds. Every one takes the noise out and evens the
/// loudness; they differ in how much room is kept and how it is shaped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VoicePreset {
    /// Clear and close, as if recorded in a quiet room with a good microphone.
    #[default]
    Studio,
    /// Noise turned down rather than out: the room still sounds like itself.
    Natural,
    /// Warm, full and even, like a podcast or radio voice.
    Podcast,
}

impl VoicePreset {
    pub const ALL: [VoicePreset; 3] = [VoicePreset::Studio, VoicePreset::Natural, VoicePreset::Podcast];
    pub fn name(self) -> &'static str {
        match self {
            VoicePreset::Studio => "studio",
            VoicePreset::Natural => "natural",
            VoicePreset::Podcast => "podcast",
        }
    }
    fn is_default(&self) -> bool {
        *self == VoicePreset::Studio
    }
}
