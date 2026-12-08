//! Captions: what was said in each media file, word by word, and how the
//! words look on the video.
//!
//! Words are stored per asset in the asset's own time. Captions on the
//! timeline are worked out from the clips, so cutting, trimming, moving or
//! deleting a clip takes its words with it and nothing has to be redone.

use crate::model::{AssetKind, Id, Timeline, TrackKind};
use crate::time::{Time, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One spoken word, in the source media's time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub text: String,
    pub start: Time,
    pub end: Time,
}

impl Word {
    pub fn new(text: impl Into<String>, start: Time, end: Time) -> Word {
        Word { text: text.into(), start, end }
    }
}

/// Everything said in one media file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    /// ISO 639-1 code, such as "ar" or "en".
    pub language: String,
    pub words: Vec<Word>,
}

impl Transcript {
    /// Words must have text, positive length and be in order.
    pub fn validate(&self) -> Result<(), String> {
        let mut prev = Time::ZERO;
        for (i, w) in self.words.iter().enumerate() {
            if w.text.trim().is_empty() {
                return Err(format!("word {i} is empty"));
            }
            if w.end < w.start || w.start < prev || w.start.is_negative() {
                return Err(format!("word {i} (\"{}\") is out of order", w.text));
            }
            prev = w.start;
        }
        Ok(())
    }
}

/// Ready-made looks, each tuned to read well on a phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptionLook {
    /// Big white words with a dark outline; the spoken word lights up.
    #[default]
    Pop,
    /// White words on a soft dark box.
    Boxed,
    /// Yellow words with a dark outline, classic subtitle style.
    Yellow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptionPlace {
    Top,
    Middle,
    /// Above the bottom edge, clear of the buttons social apps draw there.
    #[default]
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptionStyle {
    pub enabled: bool,
    pub look: CaptionLook,
    pub place: CaptionPlace,
    /// Text size relative to the default (1.0).
    pub size: f32,
    /// Most words shown at once.
    pub max_words: u32,
    /// How each caption comes on screen.
    pub animation: CaptionAnimation,
    /// Numbers and strong words stay in the accent colour.
    pub keywords: bool,
    /// A fitting emoji pops up above a caption when its words call for one.
    pub emoji: bool,
    /// Captions show the translation (when there is one) instead of what was said.
    pub translated: bool,
    /// The font family for captions, titles and covers (and library words);
    /// None for the built-in Cairo. A family that is not on the computer
    /// falls back to Cairo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptionAnimation {
    /// The whole caption is there at once.
    #[default]
    None,
    /// Each caption pops in with a small bounce.
    Pop,
    /// Words appear one by one as they are said (karaoke).
    Words,
}

impl Default for CaptionStyle {
    fn default() -> CaptionStyle {
        CaptionStyle {
            enabled: true,
            look: CaptionLook::Pop,
            place: CaptionPlace::Bottom,
            size: 1.0,
            max_words: 4,
            animation: CaptionAnimation::None,
            keywords: false,
            emoji: false,
            translated: false,
            font: None,
        }
    }
}

impl CaptionStyle {
    pub fn validate(&self) -> Result<(), String> {
        if !(0.4..=3.0).contains(&self.size) {
            return Err(format!("caption size must be between 0.4 and 3, got {}", self.size));
        }
        if !(1..=12).contains(&self.max_words) {
            return Err(format!("words per caption must be between 1 and 12, got {}", self.max_words));
        }
        if let Some(font) = &self.font {
            let fine = !font.trim().is_empty() && font.len() <= 80 && font.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '-');
            if !fine {
                return Err(format!("not a font name: {font:?}"));
            }
        }
        Ok(())
    }
}

/// A word placed on the timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedWord {
    pub text: String,
    pub start: Time,
    pub end: Time,
    /// Where it came from: the asset and its index in that transcript.
    pub asset: Id,
    pub index: usize,
}

/// Words shown together on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionPage {
    pub words: Vec<TimedWord>,
    pub start: Time,
    pub end: Time,
}

impl CaptionPage {
    /// Index of the word being spoken at `t`, if any.
    pub fn active_word(&self, t: Time) -> Option<usize> {
        self.words.iter().rposition(|w| w.start <= t)
    }
}

/// A pause this long starts a new caption.
const PAUSE: Time = Time(TICKS_PER_SECOND * 7 / 10);
/// A caption stays up through gaps shorter than this, so it doesn't flicker.
const HOLD: Time = Time(TICKS_PER_SECOND * 4 / 10);

/// The first transcript with words in it, else the first one: a silent
/// clip's empty transcript says nothing about the video's language.
fn first_heard(transcripts: &BTreeMap<Id, Transcript>) -> Option<&Transcript> {
    transcripts.values().find(|t| !t.words.is_empty()).or_else(|| transcripts.values().next())
}

impl Timeline {
    /// True when the video speaks Arabic (or, with no words yet, its titles
    /// are Arabic): things that fill or move across follow right to left.
    pub fn is_arabic(&self) -> bool {
        if let Some(t) = first_heard(&self.transcripts) {
            return t.language == "ar";
        }
        let text: String = self.titles.iter().map(|t| t.text.as_str()).collect();
        let arabic = text.chars().filter(|c| ('\u{0600}'..='\u{06FF}').contains(c)).count();
        arabic > 0 && arabic * 2 >= text.chars().filter(|c| c.is_alphabetic()).count()
    }

    /// Words heard on the timeline, in order: the transcripts seen through
    /// every audible clip. A word belongs to a clip when its middle is inside it.
    pub fn timed_words(&self) -> Vec<TimedWord> {
        self.words_through_clips(&self.transcripts)
    }

    /// Captions show the translation.
    pub fn shows_translation(&self) -> bool {
        self.captions.translated && !self.translations.is_empty()
    }

    /// The words captions show: the translation when it is chosen, else
    /// what was said. Editing always works on what was said.
    pub fn shown_words(&self) -> Vec<TimedWord> {
        if self.shows_translation() {
            self.words_through_clips(&self.translations)
        } else {
            self.timed_words()
        }
    }

    /// The language of the captions shown, if known.
    pub fn shown_language(&self) -> Option<&str> {
        let from = if self.shows_translation() { &self.translations } else { &self.transcripts };
        first_heard(from).map(|t| t.language.as_str())
    }

    fn words_through_clips(&self, transcripts: &BTreeMap<Id, Transcript>) -> Vec<TimedWord> {
        let mut out = Vec::new();
        for track in &self.tracks {
            if track.muted {
                continue;
            }
            for clip in &track.clips {
                let Some(asset) = self.assets.get(&clip.asset) else { continue };
                let audible = asset.has_audio && (track.kind == TrackKind::Audio || asset.kind == AssetKind::Video);
                let Some(tr) = transcripts.get(&clip.asset) else { continue };
                if !audible {
                    continue;
                }
                for (index, w) in tr.words.iter().enumerate() {
                    let mid = Time((w.start.0 + w.end.0) / 2);
                    if mid < clip.source_in || mid >= clip.source_out() {
                        continue;
                    }
                    let to_tl = |t: Time| clip.timeline_at(t.max(clip.source_in).min(clip.source_out()));
                    out.push(TimedWord { text: w.text.clone(), start: to_tl(w.start), end: to_tl(w.end), asset: clip.asset.clone(), index });
                }
            }
        }
        out.sort_by_key(|w| w.start);
        out
    }

    /// What was said, grouped into pages (for editing captions line by line).
    pub fn caption_pages(&self) -> Vec<CaptionPage> {
        group_pages(self.timed_words(), self.captions.max_words as usize)
    }

    /// The captions on screen, grouped into what is shown together.
    pub fn shown_caption_pages(&self) -> Vec<CaptionPage> {
        group_pages(self.shown_words(), self.captions.max_words as usize)
    }

    /// The captions as a subtitle file (SRT or WebVTT), for posting them as
    /// a separate track instead of burning them into the picture. Cues are a
    /// little longer than on-screen pages, which suits players better.
    pub fn subtitles(&self, format: SubtitleFormat) -> String {
        let mut out = String::new();
        if format == SubtitleFormat::Vtt {
            out.push_str("WEBVTT\n\n");
        }
        let sep = if format == SubtitleFormat::Srt { ',' } else { '.' };
        for (i, c) in self.subtitle_cues().iter().enumerate() {
            if format == SubtitleFormat::Srt {
                out.push_str(&format!("{}\n", i + 1));
            }
            out.push_str(&format!("{} --> {}\n{}\n\n", stamp(c.start, sep), stamp(c.end, sep), c.text));
        }
        out
    }

    /// The shown captions as subtitle cues, in timeline time.
    pub fn subtitle_cues(&self) -> Vec<Cue> {
        let pages = group_pages(self.shown_words(), (self.captions.max_words as usize).max(8));
        let mut out = Vec::new();
        for (i, p) in pages.iter().enumerate() {
            let end = pages.get(i + 1).map_or(p.end, |n| n.start.min(p.end));
            if end <= p.start {
                continue;
            }
            let text = p.words.iter().map(|w| w.text.trim()).collect::<Vec<_>>().join(" ");
            out.push(Cue { start: p.start, end, text });
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitleFormat {
    Srt,
    Vtt,
}

/// One cue of a subtitle file: shown from `start` to `end`.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: Time,
    pub end: Time,
    pub text: String,
}

/// Text of a subtitle file in whatever encoding it was saved: UTF-8 or
/// UTF-16 (with or without a mark), else Windows Arabic when that reads as
/// Arabic letters, else Windows Latin.
pub fn decode_subtitle_bytes(bytes: &[u8]) -> String {
    if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode_with_bom_removal(bytes).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let arabic = encoding_rs::WINDOWS_1256.decode_without_bom_handling(bytes).0;
    if arabic.chars().filter(|c| ('\u{0621}'..='\u{064a}').contains(c)).count() * 4 >= arabic.chars().filter(|c| !c.is_ascii()).count() * 3 {
        return arabic.into_owned();
    }
    encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned()
}

/// Reads an SRT or WebVTT file into cues. Styling tags (`<i>`, `{\an8}`),
/// cue numbers, VTT settings, NOTE and STYLE blocks are dropped. Lines of
/// one cue are joined with a space. Fails when no cue could be read.
pub fn parse_subtitles(text: &str) -> Result<Vec<Cue>, String> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    // Blocks are separated by lines that are empty, or hold only spaces.
    let mut blocks: Vec<Vec<&str>> = vec![Vec::new()];
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            blocks.push(Vec::new());
        } else {
            blocks.last_mut().expect("one block").push(line);
        }
    }
    let mut cues = Vec::new();
    for lines in blocks {
        let Some(at) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let (Some(start), Some(end)) = ({
            let mut parts = lines[at].split("-->");
            (parts.next().and_then(read_stamp), parts.next().and_then(|r| read_stamp(r.split_whitespace().next().unwrap_or(""))))
        }) else {
            continue;
        };
        let words: Vec<String> = lines[at + 1..].iter().map(|l| strip_tags(l)).filter(|l| !l.trim().is_empty()).collect();
        let text = words.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() || end <= start {
            continue;
        }
        cues.push(Cue { start, end, text });
    }
    if cues.is_empty() {
        return Err("no subtitles found in this file".into());
    }
    cues.sort_by_key(|c| c.start);
    Ok(cues)
}

/// "01:02:03,456", "01:02:03.456", "02:03.456" (WebVTT may leave out hours).
fn read_stamp(s: &str) -> Option<Time> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec) = match parts.as_slice() {
        [h, m, s] => (h.parse::<f64>().ok()?, m.parse::<f64>().ok()?, s.parse::<f64>().ok()?),
        [m, s] => (0.0, m.parse::<f64>().ok()?, s.parse::<f64>().ok()?),
        _ => return None,
    };
    let seconds = h * 3600.0 + m * 60.0 + sec;
    (seconds.is_finite() && seconds >= 0.0).then(|| Time::from_seconds(seconds))
}

fn strip_tags(line: &str) -> String {
    let mut out = String::new();
    let mut depth = None;
    for c in line.chars() {
        match (depth, c) {
            (None, '<') => depth = Some('>'),
            (None, '{') => depth = Some('}'),
            (Some(close), c) if c == close => depth = None,
            (Some(_), _) => {}
            (None, c) => out.push(c),
        }
    }
    // A leading "- " marks a speaker change; keep the words only.
    out.trim().trim_start_matches("- ").to_string()
}

/// The language of subtitle text, from its letters and most common words:
/// "ar", "fa", "ur", "en", "fr", "es", "de", "tr", "id", or "und" when unsure.
pub fn guess_language(text: &str) -> &'static str {
    let has = |set: &str| text.chars().any(|c| set.contains(c));
    if text.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c)) {
        return if has("ٹڈڑںے") {
            "ur"
        } else if has("پچژگ") || (has("ی") && !has("ي")) {
            "fa"
        } else {
            "ar"
        };
    }
    const COMMON: [(&str, &[&str]); 6] = [
        ("en", &["the", "and", "you", "is", "to", "it", "that", "of", "i", "what"]),
        ("fr", &["le", "la", "les", "et", "est", "je", "vous", "pas", "une", "de"]),
        ("es", &["el", "la", "que", "y", "es", "no", "los", "una", "por", "de"]),
        ("de", &["der", "die", "und", "ist", "nicht", "das", "ich", "sie", "ein", "zu"]),
        ("tr", &["bir", "ve", "bu", "ne", "da", "de", "için", "ben", "sen", "çok"]),
        ("id", &["yang", "dan", "ini", "itu", "tidak", "saya", "aku", "kamu", "di", "ada"]),
    ];
    let words: Vec<String> = text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let score = |list: &[&str]| words.iter().filter(|w| list.contains(&w.as_str())).count();
    let (best, n) = COMMON.iter().map(|(l, list)| (*l, score(list))).max_by_key(|(_, n)| *n).unwrap_or(("und", 0));
    if n * 10 >= words.len().max(1) && n >= 2 {
        best
    } else {
        "und"
    }
}

/// Turns cues into words for one media file, spreading each cue's time over
/// its words by length so word-by-word captions still roughly follow speech.
pub fn transcript_from_cues(cues: &[Cue]) -> Transcript {
    let all: String = cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
    let mut words = Vec::new();
    let mut last = Time::ZERO;
    for cue in cues {
        let start = cue.start.max(last);
        if cue.end <= start {
            continue;
        }
        let parts: Vec<&str> = cue.text.split_whitespace().collect();
        let total: usize = parts.iter().map(|p| p.chars().count() + 1).sum();
        let span = (cue.end - start).0 as f64;
        let mut at = 0usize;
        for p in parts {
            let from = start + Time((span * at as f64 / total as f64) as i64);
            at += p.chars().count() + 1;
            let to = start + Time((span * at as f64 / total as f64) as i64);
            words.push(Word::new(p, from, to));
        }
        last = cue.end;
    }
    Transcript { language: guess_language(&all).into(), words }
}

/// "00:01:02,345": hours, minutes, seconds and milliseconds.
fn stamp(t: Time, sep: char) -> String {
    let ms = (t.as_seconds() * 1000.0).round().max(0.0) as u64;
    format!("{:02}:{:02}:{:02}{}{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, sep, ms % 1000)
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end().ends_with(['.', '!', '?', '؟', '،', ',', ';', '؛', ':', '…'])
}

/// Groups words into pages: at most `max_words`, broken at pauses and at the
/// end of sentences. Each page stays up until the next starts if the gap is short.
pub fn group_pages(words: Vec<TimedWord>, max_words: usize) -> Vec<CaptionPage> {
    let max_words = max_words.max(1);
    let mut pages: Vec<CaptionPage> = Vec::new();
    let mut current: Vec<TimedWord> = Vec::new();
    for w in words {
        let breaks = current.last().is_some_and(|last| {
            current.len() >= max_words
                || w.start - last.end > PAUSE
                || ends_sentence(&last.text)
                || w.start < last.end
                || w.asset != last.asset
                || w.index != last.index + 1
        });
        if breaks {
            pages.push(page(std::mem::take(&mut current)));
        }
        current.push(w);
    }
    if !current.is_empty() {
        pages.push(page(current));
    }
    for i in 1..pages.len() {
        let next_start = pages[i].start;
        let prev = &mut pages[i - 1];
        if next_start > prev.end && next_start - prev.end < HOLD {
            prev.end = next_start;
        }
    }
    pages
}

fn page(words: Vec<TimedWord>) -> CaptionPage {
    let start = words[0].start;
    let end = words.iter().map(|w| w.end).max().unwrap_or(start);
    CaptionPage { words, start, end }
}

/// The page on screen at `t`.
pub fn page_at(pages: &[CaptionPage], t: Time) -> Option<&CaptionPage> {
    let i = pages.partition_point(|p| p.start <= t);
    pages[..i].last().filter(|p| t < p.end)
}

/// Replaces the words of one caption line after the user edited its text,
/// keeping its timing: words are spread over the old span by their length.
pub fn retime_line(old: &[Word], new_text: &str) -> Vec<Word> {
    let texts: Vec<&str> = new_text.split_whitespace().collect();
    if texts.is_empty() || old.is_empty() {
        return Vec::new();
    }
    // Same number of words: keep each word's own timing.
    if texts.len() == old.len() {
        return old.iter().zip(&texts).map(|(w, t)| Word::new(*t, w.start, w.end)).collect();
    }
    let start = old[0].start;
    let end = old.iter().map(|w| w.end).max().unwrap_or(start);
    let weights: Vec<i64> = texts.iter().map(|t| t.chars().count() as i64 + 1).collect();
    let total: i64 = weights.iter().sum();
    let span = (end - start).0;
    let mut acc = 0i64;
    texts
        .iter()
        .zip(&weights)
        .map(|(t, w)| {
            let a = start.0 + (span as i128 * acc as i128 / total as i128) as i64;
            acc += w;
            let b = start.0 + (span as i128 * acc as i128 / total as i128) as i64;
            Word::new(*t, Time(a), Time(b))
        })
        .collect()
}
