//! The ready-to-post check: a short checklist before export. Every line
//! passes or warns with a reason, and most warnings carry a one-click fix
//! (a list of ordinary [`Command`]s, applied as one undo step). Nothing here
//! blocks the export: it is advice.
//!
//! What is on screen and where comes from [`crate::measure::measure_post`]
//! (rendered frames); the decisions are pure and tested here.

use crate::text::{fix_direction, fix_punctuation, mostly_arabic, starts_latin, wrong_direction};
use qassa_ads::{safe_zone, Placement};
use qassa_timeline::{CaptionLook, CaptionPlace, CaptionStyle, Command, Id, Time, Timeline, TitleLook, Transcript, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Text must stand out from what is behind it at least this much (WCAG's
/// contrast ratio for large text).
pub const MIN_CONTRAST: f32 = 3.0;
/// Social apps play videos at about this loudness (LUFS).
pub const TARGET_LUFS: f32 = qassa_engine::loudness::TARGET_LUFS;
/// The export levels the sound to the target but boosts by at most this.
pub const MAX_BOOST_DB: f32 = 12.0;
/// After levelling, quieter than this is too quiet next to other videos.
pub const QUIET_AFTER: f32 = -16.0;
/// People read about this many words a second on a phone.
pub const READ_WORDS_PER_SECOND: f32 = 2.5;
/// Most words a caption should show at once on a tall video.
pub const MAX_CAPTION_WORDS: u32 = 6;
/// A rectangle as shares of the frame: left, top, width, height.
pub type Frac = [f32; 4];

/// Where the video is going, as the export choices name it.
pub fn placement_for(where_to: &str) -> Option<Placement> {
    match where_to {
        "tiktok" => Some(Placement::TikTok),
        "reels" => Some(Placement::Reels),
        "shorts" => Some(Placement::Shorts),
        _ => None,
    }
}

fn is_tall(w: u32, h: u32) -> bool {
    h as f32 >= w as f32 * 1.5
}

/// The part of a tall frame no app button or caption covers, as shares of
/// the frame; None for wide and square videos (the zones are for 9:16).
/// With no platform picked, the part that is safe on TikTok and Reels both.
pub fn safe_area(placement: Option<Placement>, w: u32, h: u32) -> Option<Frac> {
    if !is_tall(w, h) {
        return None;
    }
    let frac = |p: Placement| {
        let r = safe_zone(p, w, h);
        [r.x / w as f32, r.y / h as f32, r.width / w as f32, r.height / h as f32]
    };
    Some(match placement {
        Some(p) => frac(p),
        None => {
            let (a, b) = (frac(Placement::TikTok), frac(Placement::Reels));
            let (x0, y0) = (a[0].max(b[0]), a[1].max(b[1]));
            let (x1, y1) = ((a[0] + a[2]).min(b[0] + b[2]), (a[1] + a[3]).min(b[1] + b[3]));
            [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
        }
    })
}

/// What kind of thing is on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SeenKind {
    Title,
    Captions,
    Sticker,
    Overlay,
}

/// One thing seen on screen at one moment, measured from rendered frames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    pub kind: SeenKind,
    /// The title, sticker or library item (None for captions).
    pub id: Option<Id>,
    pub at: Time,
    /// Where it was drawn, as shares of the frame.
    pub rect: Frac,
    /// How much it stands out from the picture behind it (1 to 21).
    pub contrast: f32,
    /// Faces in the picture at that moment, as shares of the frame.
    pub faces: Vec<Frac>,
}

/// A fix: commands that run as one undo step named `label`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostFix {
    /// The undo step's name ("Fix punctuation").
    pub label: String,
    pub commands: Vec<Command>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostItem {
    /// "safeArea", "punctuation", "direction", "contrast", "faces",
    /// "loudness", "length" or "aiLabel".
    pub code: String,
    pub ok: bool,
    /// Which reason, for the sentence shown ("outside", "notTall",
    /// "quiet", "silent", "title", "captionWords", "tooLong"…).
    pub reason: String,
    /// How many things it is about.
    pub count: u32,
    /// A number for the sentence (LUFS, seconds, a limit).
    pub value: Option<f32>,
    /// A short example of the text it is about.
    pub sample: Option<String>,
    /// Where to look on the timeline.
    pub at: Option<Time>,
    pub fix: Option<PostFix>,
}

impl PostItem {
    fn pass(code: &str, reason: &str) -> PostItem {
        PostItem { code: code.into(), ok: true, reason: reason.into(), count: 0, value: None, sample: None, at: None, fix: None }
    }
    fn warn(code: &str, reason: &str, count: usize) -> PostItem {
        PostItem { ok: false, count: count as u32, ..PostItem::pass(code, reason) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostReport {
    pub items: Vec<PostItem>,
    /// The safe area drawn over the preview (None for wide videos).
    pub safe: Option<Frac>,
}

/// Inside `zone`, allowing a hair (anti-aliasing and soft shadows).
fn inside(r: Frac, zone: Frac) -> bool {
    let e = 0.006;
    r[0] >= zone[0] - e && r[1] >= zone[1] - e && r[0] + r[2] <= zone[0] + zone[2] + e && r[1] + r[3] <= zone[1] + zone[3] + e
}

/// Share of `face` covered by `r`.
fn covers(r: Frac, face: Frac) -> f32 {
    let w = ((r[0] + r[2]).min(face[0] + face[2]) - r[0].max(face[0])).max(0.0);
    let h = ((r[1] + r[3]).min(face[1] + face[3]) - r[1].max(face[1])).max(0.0);
    w * h / (face[2] * face[3]).max(1e-6)
}

/// The centre that puts a `w`×`h` box at `centre` inside `zone`, moving as little as possible.
fn clamp_centre(centre: f32, size: f32, lo: f32, len: f32) -> f32 {
    if size >= len {
        lo + len / 2.0
    } else {
        centre.clamp(lo + size / 2.0, lo + len - size / 2.0)
    }
}

/// Where captions sit for each place, as the painter draws them on a tall
/// frame (the middle of the text).
fn caption_centre(place: CaptionPlace) -> f32 {
    match place {
        CaptionPlace::Top => 0.2,
        CaptionPlace::Middle => 0.5,
        CaptionPlace::Bottom => 0.7,
    }
}

/// A place for captions that is inside the safe area and clear of faces.
fn better_caption_place(current: CaptionPlace, height: f32, zone: Option<Frac>, faces: &[Frac]) -> Option<CaptionPlace> {
    [CaptionPlace::Middle, CaptionPlace::Top, CaptionPlace::Bottom].into_iter().filter(|p| *p != current).find(|p| {
        let c = caption_centre(*p);
        let band = [0.07, c - height / 2.0, 0.86, height];
        zone.is_none_or(|z| band[1] >= z[1] && band[1] + band[3] <= z[1] + z[3]) && faces.iter().all(|f| covers(band, *f) < 0.2)
    })
}

fn style_command(tl: &Timeline, change: impl FnOnce(&mut CaptionStyle)) -> Command {
    let mut style = tl.captions.clone();
    change(&mut style);
    Command::SetCaptionStyle { style }
}

fn short(text: &str) -> String {
    let t: String = text.chars().filter(|c| *c != crate::text::RLM).collect();
    let t = t.trim();
    if t.chars().count() > 32 {
        format!("{}…", t.chars().take(30).collect::<String>())
    } else {
        t.to_string()
    }
}

/// What the check needs besides the timeline.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostInput {
    /// Where it is going (None: anywhere).
    pub placement: Option<Placement>,
    /// True when it is going to YouTube as a wide video.
    #[serde(default)]
    pub wide_target: bool,
    /// Integrated loudness of the mix (None: silent).
    pub loudness: Option<f32>,
    pub seen: Vec<Seen>,
}

/// Runs the whole checklist.
pub fn post_check(tl: &Timeline, input: &PostInput) -> PostReport {
    let (w, h) = (tl.settings.width, tl.settings.height);
    let zone = if input.wide_target { None } else { safe_area(input.placement, w, h) };
    let items = vec![
        safe_area_item(tl, input, zone),
        punctuation_item(tl),
        direction_item(tl),
        contrast_item(tl, input),
        faces_item(tl, input, zone),
        loudness_item(tl, input.loudness),
        length_item(tl, input),
        ai_label_item(tl),
    ];
    PostReport { items, safe: zone }
}

fn safe_area_item(tl: &Timeline, input: &PostInput, zone: Option<Frac>) -> PostItem {
    let Some(zone) = zone else { return PostItem::pass("safeArea", "notTall") };
    let out: Vec<&Seen> = input.seen.iter().filter(|s| !inside(s.rect, zone)).collect();
    if out.is_empty() {
        return PostItem::pass("safeArea", "inside");
    }
    let mut commands = Vec::new();
    let mut done: Vec<(SeenKind, Option<Id>)> = Vec::new();
    for s in &out {
        let key = (s.kind, s.id.clone());
        if done.contains(&key) {
            continue;
        }
        done.push(key);
        let (cx, cy) = (s.rect[0] + s.rect[2] / 2.0, s.rect[1] + s.rect[3] / 2.0);
        let (nx, ny) = (clamp_centre(cx, s.rect[2], zone[0], zone[2]), clamp_centre(cy, s.rect[3], zone[1], zone[3]));
        match s.kind {
            SeenKind::Sticker => {
                if let Some(st) = tl.stickers.iter().find(|x| Some(&x.id) == s.id.as_ref()) {
                    let sticker = qassa_timeline::Sticker { x: (st.x + nx - cx).clamp(0.0, 1.0), y: (st.y + ny - cy).clamp(0.0, 1.0), ..st.clone() };
                    commands.push(Command::EditSticker { sticker });
                }
            }
            SeenKind::Overlay => {
                if let Some(o) = tl.overlays.iter().find(|x| Some(&x.id) == s.id.as_ref()) {
                    let overlay = qassa_timeline::Overlay { x: (o.x + nx - cx).clamp(0.0, 1.0), y: (o.y + ny - cy).clamp(0.0, 1.0), ..o.clone() };
                    commands.push(Command::EditOverlay { overlay });
                }
            }
            SeenKind::Title => {
                // Titles sit where their look puts them: the hook look sits lowest
                // near the top, inside the area.
                if let Some(t) = tl.titles.iter().find(|x| Some(&x.id) == s.id.as_ref()).filter(|t| t.look == TitleLook::Note) {
                    commands.push(Command::EditTitle { title: qassa_timeline::Title { look: TitleLook::Hook, ..t.clone() } });
                }
            }
            SeenKind::Captions => {
                let faces: Vec<Frac> = input.seen.iter().filter(|x| x.kind == SeenKind::Captions).flat_map(|x| x.faces.clone()).collect();
                if let Some(place) = better_caption_place(tl.captions.place, s.rect[3], Some(zone), &faces) {
                    commands.push(style_command(tl, |st| st.place = place));
                }
            }
        }
    }
    let mut item = PostItem::warn("safeArea", "outside", done.len());
    item.at = out.first().map(|s| s.at);
    if !commands.is_empty() {
        item.fix = Some(PostFix { label: "Move inside safe area".into(), commands });
    }
    item
}

/// Every piece of on-screen text the person wrote or that was said, with a
/// command that would replace it, for one text fix (`fix`).
fn text_fixes(tl: &Timeline, fix: &dyn Fn(&str, bool) -> String) -> (Vec<Command>, usize, Option<String>, Option<Time>) {
    let mut commands = Vec::new();
    let mut count = 0;
    let mut sample = None;
    let mut at = None;
    let mut note = |text: &str, when: Option<Time>| {
        count += 1;
        if sample.is_none() {
            sample = Some(short(text));
            at = when;
        }
    };
    for t in &tl.titles {
        let fixed = fix(&t.text, false);
        if fixed != t.text {
            note(&t.text, Some(t.start));
            commands.push(Command::EditTitle { title: qassa_timeline::Title { text: fixed, ..t.clone() } });
        }
    }
    for o in &tl.overlays {
        let texts: BTreeMap<String, String> = o.texts.iter().map(|(k, v)| (k.clone(), fix(v, false))).collect();
        if texts != o.texts {
            if let Some((_, v)) = o.texts.iter().find(|(k, v)| texts.get(*k) != Some(*v)) {
                note(v, Some(o.start));
            }
            commands.push(Command::EditOverlay { overlay: qassa_timeline::Overlay { texts, ..o.clone() } });
        }
    }
    let fix_transcript = |tr: &Transcript| -> Option<(Transcript, String)> {
        let arabic = tr.language == "ar" || mostly_arabic(&tr.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "));
        if !arabic {
            return None;
        }
        let mut first = None;
        let words = tr
            .words
            .iter()
            .map(|w| {
                let text = fix(&w.text, true);
                if text != w.text && first.is_none() {
                    first = Some(w.text.clone());
                }
                qassa_timeline::Word { text, ..w.clone() }
            })
            .collect();
        first.map(|f| (Transcript { words, ..tr.clone() }, f))
    };
    if tl.captions.enabled && !tl.captions.translated {
        for (asset, tr) in &tl.transcripts {
            if let Some((fixed, first)) = fix_transcript(tr) {
                note(&first, None);
                commands.push(Command::EditCaptions { asset: asset.clone(), transcript: fixed });
            }
        }
    }
    if tl.captions.enabled && tl.captions.translated {
        let fixed: Vec<(Id, Transcript)> = tl
            .translations
            .iter()
            .filter_map(|(a, tr)| {
                fix_transcript(tr).map(|(f, first)| {
                    note(&first, None);
                    (a.clone(), f)
                })
            })
            .collect();
        if !fixed.is_empty() {
            commands.push(Command::SetTranslations { translations: fixed, show: true });
        }
    }
    (commands, count, sample, at)
}

fn punctuation_item(tl: &Timeline) -> PostItem {
    let (commands, count, sample, at) = text_fixes(tl, &|t, ctx| fix_punctuation(t, ctx));
    if commands.is_empty() {
        return PostItem::pass("punctuation", "fine");
    }
    PostItem { sample, at, fix: Some(PostFix { label: "Fix punctuation".into(), commands }), ..PostItem::warn("punctuation", "latinMarks", count) }
}

fn direction_item(tl: &Timeline) -> PostItem {
    // Titles and library words: one line each.
    let (mut commands, mut count, mut sample, mut at) = text_fixes(tl, &|t, _| fix_direction(t));
    // Captions: a page that starts with a Latin word gets the mark on its first word.
    if tl.captions.enabled {
        let source = if tl.captions.translated { &tl.translations } else { &tl.transcripts };
        let mut changed: BTreeMap<Id, Transcript> = BTreeMap::new();
        for page in tl.caption_pages() {
            let text = page.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            let Some(first) = page.words.first() else { continue };
            let Some(tr) = source.get(&first.asset) else { continue };
            // In Arabic speech, a page starting with an English word is laid out backwards.
            let arabic = tr.language == "ar" || mostly_arabic(&tr.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "));
            if !(wrong_direction(&text) || (arabic && starts_latin(&text))) {
                continue;
            }
            let entry = changed.entry(first.asset.clone()).or_insert_with(|| tr.clone());
            if let Some(w) = entry.words.get_mut(first.index) {
                w.text = format!("{}{}", crate::text::RLM, w.text);
                count += 1;
                if sample.is_none() {
                    sample = Some(short(&text));
                    at = Some(page.start);
                }
            }
        }
        if tl.captions.translated && !changed.is_empty() {
            commands.push(Command::SetTranslations { translations: changed.into_iter().collect(), show: true });
        } else {
            commands.extend(changed.into_iter().map(|(asset, transcript)| Command::EditCaptions { asset, transcript }));
        }
    }
    if commands.is_empty() {
        return PostItem::pass("direction", "fine");
    }
    PostItem { sample, at, fix: Some(PostFix { label: "Fix text direction".into(), commands }), ..PostItem::warn("direction", "startsLatin", count) }
}

fn contrast_item(tl: &Timeline, input: &PostInput) -> PostItem {
    let low: Vec<&Seen> = input.seen.iter().filter(|s| s.kind != SeenKind::Sticker && s.contrast < MIN_CONTRAST).collect();
    if low.is_empty() {
        return PostItem::pass("contrast", "fine");
    }
    let mut commands = Vec::new();
    if low.iter().any(|s| s.kind == SeenKind::Captions) && tl.captions.look != CaptionLook::Boxed {
        commands.push(style_command(tl, |st| st.look = CaptionLook::Boxed));
    }
    let mut titles: Vec<&Id> = low.iter().filter(|s| s.kind == SeenKind::Title).filter_map(|s| s.id.as_ref()).collect();
    titles.dedup();
    for id in titles {
        if let Some(t) = tl.titles.iter().find(|t| &t.id == id).filter(|t| t.look == TitleLook::Hook) {
            commands.push(Command::EditTitle { title: qassa_timeline::Title { look: TitleLook::Note, ..t.clone() } });
        }
    }
    let worst = low.iter().map(|s| s.contrast).fold(f32::MAX, f32::min);
    PostItem {
        value: Some((worst * 10.0).round() / 10.0),
        at: low.first().map(|s| s.at),
        fix: (!commands.is_empty()).then(|| PostFix { label: "Make text stand out".into(), commands }),
        ..PostItem::warn("contrast", "low", low.len())
    }
}

fn faces_item(tl: &Timeline, input: &PostInput, zone: Option<Frac>) -> PostItem {
    let any_face = input.seen.iter().any(|s| !s.faces.is_empty());
    let over: Vec<&Seen> =
        input.seen.iter().filter(|s| matches!(s.kind, SeenKind::Captions | SeenKind::Title) && s.faces.iter().any(|f| covers(s.rect, *f) >= 0.2)).collect();
    if over.is_empty() {
        return PostItem::pass("faces", if any_face { "clear" } else { "noFaces" });
    }
    let mut item = PostItem::warn("faces", "covered", over.len());
    item.at = over.first().map(|s| s.at);
    if let Some(c) = over.iter().find(|s| s.kind == SeenKind::Captions) {
        let faces: Vec<Frac> = input.seen.iter().filter(|x| x.kind == SeenKind::Captions).flat_map(|x| x.faces.clone()).collect();
        if let Some(place) = better_caption_place(tl.captions.place, c.rect[3], zone, &faces) {
            item.fix = Some(PostFix { label: "Move captions off the face".into(), commands: vec![style_command(tl, |st| st.place = place)] });
        }
    }
    item
}

fn loudness_item(tl: &Timeline, loudness: Option<f32>) -> PostItem {
    let Some(l) = loudness else { return PostItem::pass("loudness", "silent") };
    let after = l + (TARGET_LUFS - l).min(MAX_BOOST_DB);
    if after >= QUIET_AFTER {
        return PostItem { value: Some(TARGET_LUFS), ..PostItem::pass("loudness", "levelled") };
    }
    // Turn every clip with sound up so the levelling can reach the target.
    let need = 10f32.powf((TARGET_LUFS - MAX_BOOST_DB - l) / 20.0);
    let commands: Vec<Command> = tl
        .tracks
        .iter()
        .filter(|t| !t.muted && !t.locked)
        .flat_map(|t| t.clips.iter())
        .filter(|c| tl.assets.get(&c.asset).is_some_and(|a| a.has_audio) && c.volume > 0.0)
        .map(|c| Command::SetVolume { clips: vec![c.id.clone()], volume: ((c.volume * need).min(4.0) * 100.0).round() / 100.0 })
        .collect();
    PostItem {
        value: Some((after * 10.0).round() / 10.0),
        fix: (!commands.is_empty()).then(|| PostFix { label: "Make it louder".into(), commands }),
        ..PostItem::warn("loudness", "quiet", 1)
    }
}

/// Most letters a title should have for each place (it must be read in a glance).
fn title_limit(placement: Option<Placement>, tall: bool) -> usize {
    match placement {
        Some(Placement::TikTok) => 40,
        Some(_) => 50,
        None if tall => 45,
        None => 70,
    }
}

/// Longest video each place takes, in seconds.
fn length_limit(placement: Option<Placement>) -> Option<f32> {
    match placement {
        Some(Placement::TikTok) => Some(600.0),
        Some(Placement::Reels) | Some(Placement::Shorts) => Some(180.0),
        _ => None,
    }
}

fn length_item(tl: &Timeline, input: &PostInput) -> PostItem {
    let tall = is_tall(tl.settings.width, tl.settings.height);
    let end = tl.duration();
    let mut commands = Vec::new();
    let mut count = 0;
    let mut reason = "fine";
    let mut sample = None;
    let mut at = None;
    let mut value = None;
    let limit = title_limit(input.placement, tall);
    for t in &tl.titles {
        let letters = t.text.chars().filter(|c| !c.is_whitespace() && *c != crate::text::RLM).count();
        let words = t.text.split_whitespace().count() as f32;
        let seconds = t.duration.as_seconds() as f32;
        let too_fast = words / seconds.max(0.1) > READ_WORDS_PER_SECOND * 1.2;
        if letters > limit || too_fast {
            count += 1;
            if sample.is_none() {
                sample = Some(short(&t.text));
                at = Some(t.start);
                reason = if letters > limit { "titleLong" } else { "titleFast" };
                value = Some(if letters > limit { limit as f32 } else { seconds });
            }
        }
        if too_fast {
            let want = Time::from_seconds((words / READ_WORDS_PER_SECOND).max(1.5) as f64);
            let room = if end > t.start { end - t.start } else { want };
            let duration = want.min(room).max(t.duration);
            if duration > t.duration {
                commands.push(Command::EditTitle { title: qassa_timeline::Title { duration, ..t.clone() } });
            }
        }
    }
    if tall && tl.captions.enabled && !tl.transcripts.is_empty() && tl.captions.max_words > MAX_CAPTION_WORDS {
        count += 1;
        if reason == "fine" {
            reason = "captionWords";
            value = Some(tl.captions.max_words as f32);
        }
        commands.push(style_command(tl, |st| st.max_words = 4));
    }
    if let Some(max) = length_limit(input.placement) {
        let secs = end.0 as f32 / TICKS_PER_SECOND as f32;
        if secs > max {
            count += 1;
            if reason == "fine" {
                reason = "videoLong";
                value = Some(max);
            }
        }
    }
    if count == 0 {
        return PostItem { value: Some(limit as f32), ..PostItem::pass("length", "fine") };
    }
    PostItem {
        sample,
        at,
        value,
        fix: (!commands.is_empty()).then(|| PostFix { label: "Easier to read".into(), commands }),
        ..PostItem::warn("length", reason, count)
    }
}

/// How the files Qassa reads aloud with a computer voice are named in the
/// "voice-overs" folder: "Read aloud" ("spoken-…"), the idea maker's
/// text-and-voice cards ("idea-…"), and what copied voices made ("cloned-…",
/// a changed voice "converted-…", a word said by a copied voice "fix-ai-…";
/// those are marked in the project too). Anything that makes a computer
/// voice names its files with one of these, so the AI label is never missed,
/// even when a mark is lost.
pub const COMPUTER_VOICE_PREFIXES: [&str; 5] = ["spoken-", "idea-", "cloned-", "converted-", "fix-ai-"];

/// Files Qassa read aloud with a computer voice ("Read aloud", the idea
/// maker's text-and-voice video).
pub fn is_computer_voice(path: &str) -> bool {
    let p = std::path::Path::new(path);
    let in_voice_overs = p.parent().and_then(|d| d.file_name()).and_then(|n| n.to_str()).is_some_and(|n| n.trim_start_matches('.') == "voice-overs");
    in_voice_overs && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| COMPUTER_VOICE_PREFIXES.iter().any(|pre| n.starts_with(pre)))
}

fn ai_label_item(tl: &Timeline) -> PostItem {
    let used: Vec<&Id> = tl.tracks.iter().flat_map(|t| t.clips.iter()).map(|c| &c.asset).collect();
    let in_use = |a: &&qassa_timeline::Asset| used.contains(&&a.id);
    // Marked in the project as made from a person's voice or face: the strongest case.
    let copied = tl.assets.values().filter(in_use).filter(|a| tl.ai_made.contains_key(&a.id)).count();
    let faces = tl.assets.values().filter(in_use).filter(|a| tl.ai_made.get(&a.id).is_some_and(|m| m.kind.is_picture())).count();
    // Made from words, or a photo moved in depth (v1.11).
    let made = tl.assets.values().filter(in_use).filter(|a| tl.ai_made.get(&a.id).is_some_and(|m| m.kind.is_made())).count();
    let copied = copied - made;
    let voices = tl.assets.values().filter(in_use).filter(|a| tl.ai_made.contains_key(&a.id) || is_computer_voice(&a.path)).count();
    // A 3D character made from a real person's photo counts as a copied face.
    let faces = faces + tl.stages.iter().filter(|s| s.copies_a_person()).count();
    if voices == 0 && faces == 0 {
        PostItem::pass("aiLabel", "none")
    } else if faces > 0 {
        PostItem::warn("aiLabel", "aiFace", voices.max(1))
    } else if copied > 0 {
        PostItem::warn("aiLabel", "aiVoice", voices)
    } else if made > 0 {
        PostItem::warn("aiLabel", "aiMade", voices)
    } else {
        PostItem::warn("aiLabel", "computerVoice", voices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::{Asset, AssetKind, Clip, Settings, Sticker, Title, Track, TrackKind, Word};

    fn tall() -> Timeline {
        Timeline { settings: Settings::default(), ..Timeline::default() }
    }

    fn secs(s: f64) -> Time {
        Time::from_seconds(s)
    }

    fn seen(kind: SeenKind, id: Option<&str>, rect: Frac) -> Seen {
        Seen { kind, id: id.map(Id::from), at: secs(1.0), rect, contrast: 8.0, faces: vec![] }
    }

    fn item<'a>(r: &'a PostReport, code: &str) -> &'a PostItem {
        r.items.iter().find(|i| i.code == code).unwrap()
    }

    fn title(id: &str, text: &str, look: TitleLook) -> Title {
        Title { id: id.into(), text: text.into(), start: secs(0.0), duration: secs(3.0), look, motion: Default::default(), pin: Default::default() }
    }

    /// Runs a fix's commands as the app would: one step.
    fn apply(tl: &Timeline, fix: &PostFix) -> Timeline {
        let mut ed = qassa_timeline::Editor::new(tl.clone());
        ed.execute_all(&fix.label, &fix.commands).unwrap();
        assert!(ed.can_undo());
        let after = ed.timeline().clone();
        ed.undo();
        assert_eq!(ed.timeline(), tl, "one undo puts it all back");
        after
    }

    #[test]
    fn the_safe_area_follows_the_platform() {
        let t = safe_area(Some(Placement::TikTok), 1080, 1920).unwrap();
        assert!((t[1] - 0.125).abs() < 1e-3 && (t[0] - 120.0 / 1080.0).abs() < 1e-3);
        let any = safe_area(None, 1080, 1920).unwrap();
        let r = safe_area(Some(Placement::Reels), 1080, 1920).unwrap();
        // Anywhere: inside both.
        assert!(any[1] >= t[1] && any[1] >= r[1] && any[0] + any[2] <= t[0] + t[2] + 1e-6);
        assert!(safe_area(None, 1920, 1080).is_none());
        assert_eq!(placement_for("reels"), Some(Placement::Reels));
        assert_eq!(placement_for("youtube"), None);
    }

    #[test]
    fn things_outside_the_safe_area_move_inside_in_one_step() {
        let mut tl = tall();
        tl.stickers.push(Sticker {
            id: "s1".into(),
            emoji: "1f525".into(),
            x: 0.95,
            y: 0.9,
            size: 0.1,
            start: secs(0.0),
            duration: secs(2.0),
            animate: None,
            pin: Default::default(),
            colour: None,
        });
        tl.titles.push(title("t1", "Note", TitleLook::Note));
        let input = PostInput {
            seen: vec![
                seen(SeenKind::Sticker, Some("s1"), [0.9, 0.87, 0.1, 0.06]),
                seen(SeenKind::Title, Some("t1"), [0.3, 0.09, 0.4, 0.06]),
                seen(SeenKind::Captions, None, [0.1, 0.66, 0.8, 0.08]),
            ],
            ..PostInput::default()
        };
        let r = post_check(&tl, &input);
        let i = item(&r, "safeArea");
        assert!(!i.ok);
        assert_eq!(i.count, 3);
        let fix = i.fix.as_ref().unwrap();
        assert_eq!(fix.label, "Move inside safe area");
        let after = apply(&tl, fix);
        let s = &after.stickers[0];
        let zone = r.safe.unwrap();
        assert!(s.x + 0.05 <= zone[0] + zone[2] + 1e-4 && s.y + 0.03 <= zone[1] + zone[3] + 1e-4, "{s:?} {zone:?}");
        assert_eq!(after.titles[0].look, TitleLook::Hook);
        assert_eq!(after.captions.place, CaptionPlace::Middle);
        // Everything inside: a pass.
        let ok = PostInput { seen: vec![seen(SeenKind::Sticker, Some("s1"), [0.4, 0.4, 0.1, 0.06])], ..PostInput::default() };
        assert!(item(&post_check(&tl, &ok), "safeArea").ok);
        // Wide videos have no zones.
        let mut wide = tl.clone();
        wide.settings.width = 1920;
        wide.settings.height = 1080;
        let i = item(&post_check(&wide, &input), "safeArea").clone();
        assert!(i.ok && i.reason == "notTall");
    }

    #[test]
    fn arabic_punctuation_and_direction_are_fixed_everywhere() {
        let mut tl = with_clip(1.0);
        tl.titles.push(title("t1", "هل جربت هذا?", TitleLook::Hook));
        tl.titles.push(title("t2", "iPhone جديد وصل", TitleLook::Hook));
        tl.titles.push(title("t3", "Ready, set?", TitleLook::Hook));
        tl.transcripts.insert(
            "a1".into(),
            Transcript { language: "ar".into(), words: vec![Word::new("Qassa", secs(0.0), secs(0.4)), Word::new("صح?", secs(0.5), secs(0.9))] },
        );
        let r = post_check(&tl, &PostInput::default());
        let p = item(&r, "punctuation");
        assert!(!p.ok);
        assert_eq!(p.count, 2, "the Arabic title and the caption word");
        assert_eq!(p.sample.as_deref(), Some("هل جربت هذا?"));
        let after = apply(&tl, p.fix.as_ref().unwrap());
        assert_eq!(after.titles[0].text, "هل جربت هذا؟");
        assert_eq!(after.titles[2].text, "Ready, set?");
        assert_eq!(after.transcripts[&Id::from("a1")].words[1].text, "صح؟");

        let d = item(&r, "direction");
        assert!(!d.ok);
        let after = apply(&tl, d.fix.as_ref().unwrap());
        assert!(after.titles[1].text.starts_with(crate::text::RLM));
        // The caption page "Qassa صح?" starts with a Latin word.
        assert!(after.transcripts[&Id::from("a1")].words[0].text.starts_with(crate::text::RLM));
        // Fixed text passes.
        let mut clean = tall();
        clean.titles.push(title("t1", "هل جربت هذا؟", TitleLook::Hook));
        let r = post_check(&clean, &PostInput::default());
        assert!(item(&r, "punctuation").ok && item(&r, "direction").ok);
    }

    #[test]
    fn low_contrast_and_faces_under_captions() {
        let mut tl = tall();
        tl.titles.push(title("t1", "Sale", TitleLook::Hook));
        let face = [0.35, 0.62, 0.3, 0.16];
        let mut cap = seen(SeenKind::Captions, None, [0.1, 0.65, 0.8, 0.08]);
        cap.contrast = 1.4;
        cap.faces = vec![face];
        let mut t = seen(SeenKind::Title, Some("t1"), [0.2, 0.2, 0.6, 0.06]);
        t.contrast = 2.0;
        let r = post_check(&tl, &PostInput { seen: vec![cap, t], ..PostInput::default() });
        let c = item(&r, "contrast");
        assert!(!c.ok && c.count == 2 && c.value == Some(1.4));
        let after = apply(&tl, c.fix.as_ref().unwrap());
        assert_eq!(after.captions.look, CaptionLook::Boxed);
        assert_eq!(after.titles[0].look, TitleLook::Note);
        let f = item(&r, "faces");
        assert!(!f.ok);
        let after = apply(&tl, f.fix.as_ref().unwrap());
        assert_eq!(after.captions.place, CaptionPlace::Middle);
        // A face found, nothing over it.
        let mut clear = seen(SeenKind::Captions, None, [0.1, 0.45, 0.8, 0.08]);
        clear.faces = vec![[0.35, 0.1, 0.3, 0.16]];
        let r = post_check(&tl, &PostInput { seen: vec![clear], ..PostInput::default() });
        assert_eq!(item(&r, "faces").reason, "clear");
        // Better place picked around the face: middle covers it, top is free.
        assert_eq!(better_caption_place(CaptionPlace::Bottom, 0.08, None, &[[0.3, 0.45, 0.4, 0.15]]), Some(CaptionPlace::Top));
    }

    fn with_clip(volume: f32) -> Timeline {
        let mut tl = tall();
        tl.assets.insert(
            "a1".into(),
            Asset {
                id: "a1".into(),
                kind: AssetKind::Video,
                path: "/v/a.mp4".into(),
                duration: secs(10.0),
                width: 1080,
                height: 1920,
                has_audio: true,
                audio: Default::default(),
            },
        );
        let mut track = Track::new("v1", TrackKind::Video);
        let mut clip = Clip::new("c1", "a1", Time::ZERO, Time::ZERO, secs(10.0));
        clip.volume = volume;
        track.clips.push(clip);
        tl.tracks.push(track);
        tl
    }

    #[test]
    fn loudness_after_levelling() {
        let tl = with_clip(1.0);
        let r = post_check(&tl, &PostInput { loudness: Some(-20.0), ..PostInput::default() });
        assert!(item(&r, "loudness").ok);
        let r = post_check(&tl, &PostInput { loudness: None, ..PostInput::default() });
        assert_eq!(item(&r, "loudness").reason, "silent");
        // -34 LUFS: levelling stops at -22, too quiet. Turned up by 8 dB first.
        let r = post_check(&tl, &PostInput { loudness: Some(-34.0), ..PostInput::default() });
        let l = item(&r, "loudness");
        assert!(!l.ok && l.value == Some(-22.0));
        let after = apply(&tl, l.fix.as_ref().unwrap());
        let v = after.tracks[0].clips[0].volume;
        assert!((v - 10f32.powf(8.0 / 20.0)).abs() < 0.01, "{v}");
        // Never past the engine's limit.
        let r = post_check(&with_clip(3.0), &PostInput { loudness: Some(-40.0), ..PostInput::default() });
        let after = apply(&with_clip(3.0), item(&r, "loudness").fix.as_ref().unwrap());
        assert_eq!(after.tracks[0].clips[0].volume, 4.0);
    }

    #[test]
    fn lengths_per_platform() {
        let mut tl = with_clip(1.0);
        tl.titles.push(Title { duration: secs(1.0), ..title("t1", "Five quick tips to make much better phone videos today", TitleLook::Hook) });
        let r = post_check(&tl, &PostInput { placement: Some(Placement::TikTok), ..PostInput::default() });
        let l = item(&r, "length");
        assert!(!l.ok);
        assert_eq!(l.reason, "titleLong");
        assert_eq!(l.value, Some(40.0));
        let after = apply(&tl, l.fix.as_ref().unwrap());
        assert!(after.titles[0].duration >= secs(3.0), "shown long enough to read");
        tl.titles.clear();
        tl.captions.max_words = 9;
        tl.transcripts.insert("a1".into(), Transcript { language: "en".into(), words: vec![Word::new("hi", secs(0.0), secs(0.5))] });
        let l = item(&post_check(&tl, &PostInput::default()), "length").clone();
        assert_eq!(l.reason, "captionWords");
        assert_eq!(apply(&tl, l.fix.as_ref().unwrap()).captions.max_words, 4);
        // A 4-minute video is too long for Reels, fine for TikTok.
        let mut long = with_clip(1.0);
        long.tracks[0].clips[0].duration = secs(240.0);
        long.assets.get_mut(&Id::from("a1")).unwrap().duration = secs(240.0);
        let reels = PostInput { placement: Some(Placement::Reels), ..PostInput::default() };
        assert_eq!(item(&post_check(&long, &reels), "length").reason, "videoLong");
        let tiktok = PostInput { placement: Some(Placement::TikTok), ..PostInput::default() };
        assert!(item(&post_check(&long, &tiktok), "length").ok);
    }

    #[test]
    fn a_computer_voice_asks_for_the_ai_label() {
        assert!(is_computer_voice("/home/u/.local/share/qassa/voice-overs/spoken-1712.wav"));
        assert!(is_computer_voice("/lib/.voice-overs/spoken-1.wav"));
        assert!(!is_computer_voice("/lib/.voice-overs/voice-over-1.wav"), "your own recorded voice");
        assert!(!is_computer_voice("/videos/spoken-word.mp4"));
        // The idea maker's read cards are a computer voice too.
        assert!(is_computer_voice("/home/u/.local/share/qassa/voice-overs/idea-1712-3.wav"));
        assert!(!is_computer_voice("/videos/idea-board.mp4"));
        assert!(is_computer_voice("/lib/.voice-overs/cloned-1.wav"), "a copied voice, even without its mark");
        assert!(is_computer_voice("/lib/.voice-overs/converted-1.wav") && is_computer_voice("/lib/.voice-overs/fix-ai-1.wav"));
        assert!(!is_computer_voice("/lib/.voice-overs/fix-1.wav"), "a word said again by the person");
        let mut tl = with_clip(1.0);
        assert!(item(&post_check(&tl, &PostInput::default()), "aiLabel").ok);
        tl.assets.get_mut(&Id::from("a1")).unwrap().path = "/d/voice-overs/spoken-9.wav".into();
        let a = item(&post_check(&tl, &PostInput::default()), "aiLabel").clone();
        assert!(!a.ok && a.count == 1 && a.fix.is_none());
    }

    #[test]
    fn a_copy_of_a_voice_is_flagged_by_its_mark_whatever_the_file_is_called() {
        let mut tl = with_clip(1.0);
        tl.assets.get_mut(&Id::from("a1")).unwrap().path = "/elsewhere/renamed.wav".into();
        assert!(item(&post_check(&tl, &PostInput::default()), "aiLabel").ok);
        tl.ai_made.insert(Id::from("a1"), qassa_timeline::AiMade { kind: qassa_timeline::AiKind::ClonedVoice, voice: "Me".into() });
        let a = item(&post_check(&tl, &PostInput::default()), "aiLabel").clone();
        assert!(!a.ok && a.count == 1);
        assert_eq!(a.reason, "aiVoice");
        // Moved lips are named first: the picture itself was changed.
        tl.ai_made.insert(Id::from("a1"), qassa_timeline::AiMade { kind: qassa_timeline::AiKind::LipSync, voice: "Me".into() });
        assert_eq!(item(&post_check(&tl, &PostInput::default()), "aiLabel").reason, "aiFace");
        // A mark on a file no clip uses does not count.
        tl.tracks[0].clips.clear();
        assert!(item(&post_check(&tl, &PostInput::default()), "aiLabel").ok);
    }

    #[test]
    fn things_made_from_words_ask_for_the_ai_label() {
        let mut tl = with_clip(1.0);
        tl.assets.get_mut(&Id::from("a1")).unwrap().path = "/m/made-1.png".into();
        assert!(item(&post_check(&tl, &PostInput::default()), "aiLabel").ok);
        for kind in
            [qassa_timeline::AiKind::MadePicture, qassa_timeline::AiKind::MadeClip, qassa_timeline::AiKind::MadeMusic, qassa_timeline::AiKind::DepthMotion]
        {
            tl.ai_made.insert(Id::from("a1"), qassa_timeline::AiMade { kind, voice: String::new() });
            let a = item(&post_check(&tl, &PostInput::default()), "aiLabel").clone();
            assert!(!a.ok, "{kind:?}");
            assert_eq!(a.reason, "aiMade", "{kind:?}");
        }
    }

    #[test]
    fn a_3d_character_made_from_a_photo_asks_for_the_ai_label() {
        let mut tl = tall();
        let mut stage: qassa_timeline::Stage = serde_json::from_value(serde_json::json!({
            "id": "s1", "start": 0, "duration": 1000, "place": "studio",
            "figures": [{ "id": "f1", "look": { "skin": "#c68e6b", "hairColour": "#222222", "top": "#ffffff", "bottom": "#333333" } }],
            "props": [], "x": 0.5, "y": 0.5, "size": 1.0
        }))
        .unwrap();
        tl.stages.push(stage.clone());
        assert!(item(&post_check(&tl, &PostInput::default()), "aiLabel").ok);
        stage.figures[0].look.from_photo = true;
        tl.stages[0] = stage;
        let a = item(&post_check(&tl, &PostInput::default()), "aiLabel").clone();
        assert!(!a.ok);
        assert_eq!(a.reason, "aiFace");
    }
}
