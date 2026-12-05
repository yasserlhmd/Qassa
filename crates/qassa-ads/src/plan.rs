//! The ad plan, the rules way (no language model): three ranked angles,
//! each with a format, a 15 s and a 30 s script, five hooks and a shot list.
//!
//! Scripts and hooks come from the bundled library (`hooks/ar.json`,
//! `hooks/en.json`), filled from the Product card and the brief. A template
//! whose slots we cannot fill is skipped for one we can, or filled with a
//! neutral wording; an unfilled "{slot}" never reaches the user.
//!
//! Honesty is decided here first: formats that need real experience are
//! only offered when the user said they used the product, "Founder story"
//! only for the user's own product, and hooks that describe results only
//! when the product was used.

use crate::brief::{AdBrief, Dialect, Owner, Who};
use crate::card::{ProductCard, Source};
use crate::text::fold;
use crate::Lang;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

/// The ten ad formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    HonestReview,
    ProblemFix,
    FirstTry,
    ShowAndTell,
    Routine,
    ThreeReasons,
    BeforeAfter,
    PageReact,
    FounderStory,
    QuestionAnswered,
}

impl Format {
    pub const ALL: [Format; 10] = [
        Format::HonestReview,
        Format::ProblemFix,
        Format::FirstTry,
        Format::ShowAndTell,
        Format::Routine,
        Format::ThreeReasons,
        Format::BeforeAfter,
        Format::PageReact,
        Format::FounderStory,
        Format::QuestionAnswered,
    ];

    /// The camelCase name, as in JSON.
    pub fn id(self) -> &'static str {
        match self {
            Format::HonestReview => "honestReview",
            Format::ProblemFix => "problemFix",
            Format::FirstTry => "firstTry",
            Format::ShowAndTell => "showAndTell",
            Format::Routine => "routine",
            Format::ThreeReasons => "threeReasons",
            Format::BeforeAfter => "beforeAfter",
            Format::PageReact => "pageReact",
            Format::FounderStory => "founderStory",
            Format::QuestionAnswered => "questionAnswered",
        }
    }

    /// Needs the person on camera to have really used the product.
    pub fn needs_use(self) -> bool {
        matches!(self, Format::HonestReview | Format::ProblemFix | Format::Routine | Format::BeforeAfter)
    }

    /// Needs a face on camera.
    pub fn needs_face(self) -> bool {
        matches!(self, Format::HonestReview | Format::Routine | Format::PageReact | Format::FounderStory | Format::QuestionAnswered)
    }

    /// Whether this format is honest to offer for this brief.
    pub fn allowed(self, brief: &AdBrief) -> bool {
        if self.needs_use() && brief.used_it != Some(true) {
            return false;
        }
        if self == Format::FounderStory && brief.owner != Owner::Mine {
            return false;
        }
        !(self.needs_face() && brief.who_appears == Who::HandsOnly)
    }
}

/// The nine hook families.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HookFamily {
    Problem,
    DirectAddress,
    Curiosity,
    Scenario,
    Reaction,
    Claim,
    Contrarian,
    ThirdPerson,
    BeforeAfter,
}

impl HookFamily {
    pub const ALL: [HookFamily; 9] = [
        HookFamily::Problem,
        HookFamily::DirectAddress,
        HookFamily::Curiosity,
        HookFamily::Scenario,
        HookFamily::Reaction,
        HookFamily::Claim,
        HookFamily::Contrarian,
        HookFamily::ThirdPerson,
        HookFamily::BeforeAfter,
    ];

    pub fn id(self) -> &'static str {
        match self {
            HookFamily::Problem => "problem",
            HookFamily::DirectAddress => "directAddress",
            HookFamily::Curiosity => "curiosity",
            HookFamily::Scenario => "scenario",
            HookFamily::Reaction => "reaction",
            HookFamily::Claim => "claim",
            HookFamily::Contrarian => "contrarian",
            HookFamily::ThirdPerson => "thirdPerson",
            HookFamily::BeforeAfter => "beforeAfter",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BeatKind {
    Hook,
    Problem,
    Fix,
    Proof,
    Cta,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Beat {
    pub kind: BeatKind,
    /// What is said, in the script's language.
    pub spoken: String,
    /// The words on screen (most people watch muted).
    pub on_screen: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Script {
    /// 15 or 30.
    pub seconds: u32,
    pub beats: Vec<Beat>,
    /// Spoken words in all beats.
    pub words: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hook {
    /// "family-template", stable for one library version.
    pub id: String,
    pub family: HookFamily,
    pub spoken: String,
    pub on_screen: String,
    /// How to film the first second, in the app's language.
    pub first_shot: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    pub id: String,
    pub beat: BeatKind,
    /// What to film, in the app's language.
    pub what: String,
    pub tip: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Angle {
    /// The format's id, such as "problemFix".
    pub id: String,
    /// The format's name, in the app's language.
    pub name: String,
    /// Why it is recommended, one line in the app's language.
    pub reason: String,
    pub format: Format,
    /// A 15 s and a 30 s script.
    pub scripts: Vec<Script>,
    /// Five hooks from at least three families; the first opens the scripts.
    pub hooks: Vec<Hook>,
    pub shots: Vec<Shot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdPlan {
    /// Best first.
    pub angles: Vec<Angle>,
    /// The language the scripts and hooks are written in.
    pub script_language: Lang,
    /// "rules" here; "ai" when the model path writes it.
    pub by: String,
}

pub const HOOKS_PER_ANGLE: usize = 5;
pub const ANGLES: usize = 3;

// ---- The library ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Library {
    neutral: HashMap<String, String>,
    #[serde(default)]
    neutral_msa: HashMap<String, String>,
    shots: HashMap<String, String>,
    pub(crate) families: BTreeMap<HookFamily, Vec<Line>>,
    pub(crate) formats: BTreeMap<Format, FormatData>,
    cta: Vec<Line>,
    cta_long: Vec<Line>,
    pub(crate) caption: CaptionText,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Line {
    pub(crate) spoken: String,
    #[serde(default)]
    pub(crate) msa: Option<String>,
    pub(crate) on_screen: String,
    #[serde(default)]
    shot: Option<String>,
    /// Describes using the product or its results: only when used.
    #[serde(default)]
    used: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FormatData {
    pub(crate) name: String,
    reasons: Vec<Reason>,
    families: Vec<HookFamily>,
    pub(crate) beats: BeatLines,
    #[serde(default)]
    pub(crate) more: BeatLines,
    shots: Vec<ShotLine>,
}

impl FormatData {
    /// "Three reasons" needs all three, so its proof line is never cut.
    fn trim_proof(&self) -> bool {
        !self.beats.proof.iter().any(|l| l.spoken.contains("{benefit3}"))
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct BeatLines {
    pub(crate) problem: Vec<Line>,
    pub(crate) fix: Vec<Line>,
    pub(crate) proof: Vec<Line>,
    pub(crate) cta: Vec<Line>,
}

#[derive(Deserialize)]
struct Reason {
    #[serde(default)]
    when: Option<String>,
    text: String,
}

#[derive(Deserialize)]
struct ShotLine {
    beat: BeatKind,
    what: String,
    tip: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptionText {
    pub(crate) order: String,
    pub(crate) first_look: String,
}

pub(crate) fn library(lang: Lang) -> &'static Library {
    static AR: OnceLock<Library> = OnceLock::new();
    static EN: OnceLock<Library> = OnceLock::new();
    match lang {
        Lang::Ar => AR.get_or_init(|| serde_json::from_str(include_str!("../hooks/ar.json")).expect("hooks/ar.json is valid")),
        Lang::En => EN.get_or_init(|| serde_json::from_str(include_str!("../hooks/en.json")).expect("hooks/en.json is valid")),
    }
}

// ---- Slots ----

/// The values templates are filled with.
pub(crate) struct Slots {
    values: HashMap<&'static str, String>,
    lang: Lang,
}

impl Slots {
    pub(crate) fn new(card: &ProductCard, brief: &AdBrief) -> Slots {
        let lang = brief.dialect.lang();
        let mut values = HashMap::new();
        let mut put = |key: &'static str, v: Option<String>| {
            if let Some(v) = v.map(|v| v.trim().trim_end_matches(['.', '。', '؛', ';']).trim().to_owned()).filter(|v| !v.is_empty()) {
                values.insert(key, v);
            }
        };
        put("product", card.short_name());
        put("problem", brief.problem.as_deref().map(|p| soften(p, lang)));
        put("audience", brief.audience.as_deref().map(|a| soften(a, lang)));
        put("offer", brief.offer_text().map(|o| soften(o, lang)));
        put("price", card.price.as_ref().filter(|p| p.amount > 0.0).map(|p| p.display(lang)));
        let mut benefits: Vec<String> = Vec::new();
        for b in brief.difference.iter().cloned().chain(card.usable_benefits().map(|b| b.text.clone())) {
            let short = soften(&shorten(&b), lang);
            if !short.is_empty() && !benefits.iter().any(|x| x.eq_ignore_ascii_case(&short)) {
                benefits.push(short);
            }
        }
        let fact = card.usable_benefits().filter(|b| b.source == Source::Page && b.text.chars().any(|c| c.is_numeric())).map(|b| shorten(&b.text)).next();
        put("fact", fact);
        let mut it = benefits.into_iter();
        put("benefit", it.next());
        put("benefit2", it.next());
        put("benefit3", it.next());
        Slots { values, lang }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Fills every "{slot}". With `neutral`, missing slots that have a
    /// neutral wording get it; otherwise any missing slot means no text.
    pub(crate) fn fill(&self, template: &str, neutral: Option<&HashMap<String, String>>) -> Option<String> {
        let mut out = String::new();
        let mut rest = template;
        while let Some(i) = rest.find('{') {
            out.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            let j = after.find('}')?;
            let key = &after[..j];
            let value = self.get(key).or_else(|| neutral.and_then(|n| n.get(key)).map(String::as_str).filter(|v| !v.is_empty()))?;
            out.push_str(value);
            rest = &after[j + 1..];
        }
        out.push_str(rest);
        if out.contains(['{', '}']) {
            return None;
        }
        Some(if self.lang == Lang::En { capitalise_sentences(&out) } else { out })
    }
}

/// A page bullet short enough to say: up to ten words, else up to the first
/// comma or dash, else the first eight words.
fn shorten(text: &str) -> String {
    let t = text.trim().trim_end_matches(['.', '!', '؟', '?']);
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.len() <= 10 {
        return words.join(" ");
    }
    for sep in [",", ";", ":", " - ", " – ", "،", "؛", " (", "("] {
        if let Some(i) = t.find(sep) {
            let head = t[..i].trim();
            if head.split_whitespace().count() >= 3 {
                return head.to_owned();
            }
        }
    }
    words[..8].join(" ")
}

/// "Busy mums" becomes "busy mums" so it reads mid-sentence; "TV" stays.
fn soften(text: &str, lang: Lang) -> String {
    let t = text.trim();
    if lang != Lang::En {
        return t.to_owned();
    }
    let mut chars = t.chars();
    match (chars.next(), chars.next()) {
        (Some(a), Some(b)) if a.is_uppercase() && b.is_lowercase() => a.to_lowercase().chain(t.chars().skip(1)).collect(),
        _ => t.to_owned(),
    }
}

/// Upper case at the start of each English sentence.
fn capitalise_sentences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    let mut prev_end = false;
    for c in text.chars() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.push(c);
            if c.is_alphanumeric() {
                start = false;
            }
        }
        if matches!(c, '.' | '!' | '?') {
            prev_end = true;
        } else if c == ' ' && prev_end {
            start = true;
            prev_end = false;
        } else if c != ' ' {
            prev_end = false;
        }
    }
    out
}

// ---- Building ----

struct Ctx<'a> {
    card: &'a ProductCard,
    brief: &'a AdBrief,
    lang: Lang,
    ui: &'static Library,
    script: &'static Library,
    slots: Slots,
}

impl<'a> Ctx<'a> {
    fn new(card: &'a ProductCard, brief: &'a AdBrief, lang: Lang) -> Ctx<'a> {
        Ctx { card, brief, lang, ui: library(lang), script: library(brief.dialect.lang()), slots: Slots::new(card, brief) }
    }

    fn used(&self) -> bool {
        self.brief.used_it == Some(true)
    }

    fn neutral(&self) -> &'static HashMap<String, String> {
        if self.brief.dialect == Dialect::Msa && !self.script.neutral_msa.is_empty() {
            &self.script.neutral_msa
        } else {
            &self.script.neutral
        }
    }

    fn spoken<'l>(&self, line: &'l Line) -> &'l str {
        match (&self.brief.dialect, &line.msa) {
            (Dialect::Msa, Some(m)) => m,
            _ => &line.spoken,
        }
    }

    /// Fills one template line: (spoken, on screen).
    fn fill_line(&self, line: &Line, neutral: bool) -> Option<(String, String)> {
        if line.used && !self.used() {
            return None;
        }
        let n = neutral.then(|| self.neutral());
        Some((self.slots.fill(self.spoken(line), n)?, self.slots.fill(&line.on_screen, n)?))
    }

    /// The first line that fills with real values, else the first that
    /// fills with neutral wording.
    fn pick(&self, lines: &[Line]) -> Option<(String, String)> {
        lines.iter().find_map(|l| self.fill_line(l, false)).or_else(|| lines.iter().find_map(|l| self.fill_line(l, true)))
    }

    /// Optional extra lines for the 30 s script: only fully filled ones.
    fn extras(&self, lines: &[Line]) -> Vec<(String, String)> {
        lines.iter().filter_map(|l| self.fill_line(l, false)).collect()
    }

    fn first_shot(&self, key: Option<&str>) -> String {
        let key = key.unwrap_or("productHero");
        let key = if self.brief.who_appears == Who::HandsOnly && matches!(key, "faceClose" | "phoneMessages") { "handsProduct" } else { key };
        self.ui.shots.get(key).cloned().unwrap_or_default()
    }

    /// Third-person hooks ("my sister wouldn't stop sending me this") tell
    /// a story Qassa can't know happened, so they are never written; the
    /// library keeps them only for the Ad check's tests.
    fn family_allowed(&self, family: HookFamily) -> bool {
        match family {
            HookFamily::BeforeAfter => self.used(),
            HookFamily::ThirdPerson => false,
            _ => true,
        }
    }

    /// Every hook of a family that can be filled: those filled with real
    /// values (the ones using more of them first), then those that needed
    /// neutral wording.
    fn family_hooks(&self, family: HookFamily) -> (Vec<Hook>, Vec<Hook>) {
        let mut strict = Vec::new();
        let mut neutral = Vec::new();
        for (i, line) in self.script.families.get(&family).map(Vec::as_slice).unwrap_or_default().iter().enumerate() {
            let make = |(spoken, on_screen): (String, String)| Hook {
                id: format!("{}-{}", family.id(), i + 1),
                family,
                spoken,
                on_screen,
                first_shot: self.first_shot(line.shot.as_deref()),
            };
            if let Some(f) = self.fill_line(line, false) {
                strict.push((line.spoken.matches('{').count(), make(f)));
            } else if let Some(f) = self.fill_line(line, true) {
                neutral.push(make(f));
            }
        }
        // Stable sort: equally specific templates keep the library's order.
        strict.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        (strict.into_iter().map(|(_, h)| h).collect(), neutral)
    }
}

/// Takes `count` hooks from the pools, cycling through them so that at
/// least three families are used when three have hooks.
fn take_hooks(mut pools: Vec<Vec<Hook>>, count: usize, pattern: &[usize]) -> Vec<Hook> {
    pools.retain(|p| !p.is_empty());
    let mut out = Vec::new();
    let mut k = 0;
    while out.len() < count && pools.iter().any(|p| !p.is_empty()) {
        let want = pattern.get(k).copied().unwrap_or(k) % pools.len().max(1);
        k += 1;
        if let Some(i) = (0..pools.len()).map(|d| (want + d) % pools.len()).find(|i| !pools[*i].is_empty()) {
            out.push(pools[i].remove(0));
        }
    }
    out
}

fn plan_hooks(ctx: &Ctx, prefs: &[HookFamily], exclude: &HashSet<String>) -> Vec<Hook> {
    let mut order: Vec<HookFamily> = Vec::new();
    for f in prefs.iter().chain(HookFamily::ALL.iter()) {
        if ctx.family_allowed(*f) && !order.contains(f) {
            order.push(*f);
        }
    }
    let pools: Vec<Vec<Hook>> = order
        .iter()
        .map(|f| {
            let (strict, neutral) = ctx.family_hooks(*f);
            strict.into_iter().chain(neutral).filter(|h| !exclude.contains(&h.id)).collect()
        })
        .filter(|p: &Vec<Hook>| !p.is_empty())
        .collect();
    let mut hooks = take_hooks(pools, HOOKS_PER_ANGLE, &[0, 1, 2, 0, 1, 3, 4]);
    // The first hook opens the scripts: prefer one made for this product
    // over a line with no product facts in it.
    let generic = |h: &Hook| {
        let n: usize = h.id.rsplit('-').next().and_then(|n| n.parse().ok()).unwrap_or(1);
        ctx.script.families.get(&h.family).and_then(|l| l.get(n - 1)).is_none_or(|l| !l.spoken.contains('{'))
    };
    if let Some(i) = hooks.iter().position(|h| !generic(h)) {
        let first = hooks.remove(i);
        hooks.insert(0, first);
    }
    hooks
}

fn build_script(ctx: &Ctx, data: &FormatData, hook: Option<&Hook>, seconds: u32) -> Script {
    let long = seconds >= 30;
    let mut beats = Vec::new();
    if let Some(h) = hook {
        beats.push(Beat { kind: BeatKind::Hook, spoken: h.spoken.clone(), on_screen: h.on_screen.clone() });
    }
    let parts: [(BeatKind, &[Line], &[Line]); 3] = [
        (BeatKind::Problem, &data.beats.problem, &data.more.problem),
        (BeatKind::Fix, &data.beats.fix, &data.more.fix),
        (BeatKind::Proof, &data.beats.proof, &data.more.proof),
    ];
    for (kind, main, more) in parts {
        let Some((mut spoken, on_screen)) = ctx.pick(main) else { continue };
        if long {
            for (s, _) in ctx.extras(more) {
                spoken.push(' ');
                spoken.push_str(&s);
            }
        }
        beats.push(Beat { kind, spoken, on_screen });
    }
    let cta_lines: &[Line] = if !data.beats.cta.is_empty() {
        &data.beats.cta
    } else if long {
        &ctx.script.cta_long
    } else {
        &ctx.script.cta
    };
    if let Some((spoken, on_screen)) = ctx.pick(cta_lines) {
        beats.push(Beat { kind: BeatKind::Cta, spoken, on_screen });
    }
    // A short script that runs long loses its proof line.
    let rate = if ctx.brief.dialect.lang() == Lang::En { 2.5 } else { 2.2 };
    let target = seconds as f32 * rate;
    let count = |b: &[Beat]| b.iter().map(|x| x.spoken.split_whitespace().count()).sum::<usize>();
    if !long && data.trim_proof() && count(&beats) as f32 > target * 1.2 {
        beats.retain(|b| b.kind != BeatKind::Proof);
    }
    let words = count(&beats);
    Script { seconds, beats, words }
}

/// Words that hint at the kind of product, for ranking.
fn kind_of(card: &ProductCard) -> HashSet<&'static str> {
    let all = fold(&card.usable_facts().map(|f| f.text.as_str()).collect::<Vec<_>>().join(" "));
    let mut out = HashSet::new();
    let groups: [(&str, &[&str]); 4] = [
        (
            "daily",
            &[
                "coffee",
                "tea",
                "skin",
                "hair",
                "cream",
                "serum",
                "perfume",
                "makeup",
                "breakfast",
                "snack",
                "قهوه",
                "شاي",
                "بشره",
                "شعر",
                "كريم",
                "سيروم",
                "عطر",
                "مكياج",
                "بخور",
                "تمر",
            ],
        ),
        ("clean", &["clean", "stain", "polish", "skin", "hair", "teeth", "tile", "تنظيف", "بقع", "منظف", "اسنان", "بشره", "شعر", "تلميع"]),
        ("gadget", &["charger", "cable", "phone", "bluetooth", "wireless", "battery", "usb", "gadget", "سماعه", "شاحن", "جوال", "كيبل", "لاسلكي", "بطاريه"]),
        ("gift", &["gift", "box", "set", "هديه", "بوكس", "طقم", "عطر", "perfume"]),
    ];
    for (name, words) in groups {
        if words.iter().any(|w| all.contains(w)) {
            out.insert(name);
        }
    }
    out
}

fn expensive(card: &ProductCard) -> bool {
    card.price.as_ref().is_some_and(|p| {
        let limit = match p.currency.as_str() {
            "USD" | "EUR" | "GBP" => 50.0,
            "KWD" | "BHD" | "OMR" => 20.0,
            _ => 200.0,
        };
        p.amount >= limit
    })
}

fn condition(ctx: &Ctx, kinds: &HashSet<&str>, when: &str) -> bool {
    let b = ctx.brief;
    match when {
        "problem" => b.problem.is_some(),
        "notUsed" => b.used_it != Some(true),
        "used" => b.used_it == Some(true),
        "handsOnly" => b.who_appears == Who::HandsOnly,
        "mine" => b.owner == Owner::Mine,
        "brand" => b.owner == Owner::Brand,
        "expensive" => expensive(ctx.card),
        "url" => ctx.card.url.is_some(),
        "benefits" => ctx.card.usable_benefits().count() >= 2,
        k => kinds.contains(k),
    }
}

fn score(ctx: &Ctx, kinds: &HashSet<&str>, format: Format) -> i32 {
    let b = ctx.brief;
    let card = ctx.card;
    let page_benefits = card.usable_benefits().count().min(3) as i32;
    match format {
        Format::HonestReview => 5,
        Format::ProblemFix => 4 + if b.problem.is_some() { 3 } else { 0 },
        Format::FirstTry => 3 + if b.used_it != Some(true) { 3 } else { 0 } + i32::from(kinds.contains("gift")),
        Format::ShowAndTell => 2 + if b.who_appears == Who::HandsOnly { 4 } else { 0 } + if kinds.contains("gadget") { 2 } else { 0 },
        Format::Routine => 1 + if kinds.contains("daily") { 4 } else { 0 },
        Format::ThreeReasons => 1 + 2 * page_benefits,
        Format::BeforeAfter => {
            if kinds.contains("clean") {
                4
            } else {
                0
            }
        }
        Format::PageReact => 2 + i32::from(card.url.is_some()) + i32::from(card.price.is_some()),
        Format::FounderStory => 3 + if b.difference.is_some() { 2 } else { 0 },
        Format::QuestionAnswered => 2 + if expensive(card) { 3 } else { 0 } + i32::from(card.price.is_some()),
    }
}

/// The formats honest to offer for this brief, best first.
pub fn ranked_formats(card: &ProductCard, brief: &AdBrief) -> Vec<Format> {
    let ctx = Ctx::new(card, brief, Lang::En);
    let kinds = kind_of(card);
    let mut formats: Vec<(i32, usize, Format)> =
        Format::ALL.iter().enumerate().filter(|(_, f)| f.allowed(brief)).map(|(i, f)| (score(&ctx, &kinds, *f), i, *f)).collect();
    formats.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    formats.into_iter().map(|(_, _, f)| f).collect()
}

fn build_angle(ctx: &Ctx, kinds: &HashSet<&str>, format: Format, exclude: &HashSet<String>) -> Angle {
    let ui = &ctx.ui.formats[&format];
    let data = &ctx.script.formats[&format];
    let mut hooks = plan_hooks(ctx, &data.families, exclude);
    if hooks.len() < HOOKS_PER_ANGLE {
        hooks = plan_hooks(ctx, &data.families, &HashSet::new());
    }
    let scripts = [15, 30].iter().map(|s| build_script(ctx, data, hooks.first(), *s)).collect();
    let reason = ui
        .reasons
        .iter()
        .filter(|r| r.when.as_deref().is_none_or(|w| condition(ctx, kinds, w)))
        .find_map(|r| ctx.slots.fill(&r.text, None))
        .unwrap_or_else(|| ui.name.clone());
    let general_tip = ctx.lang.pick("صوّر كل هوك لقطة قصيرة لحاله، والجوال طولي.", "Record each hook as its own short take, phone upright.");
    let mut shots = Vec::new();
    if let Some(h) = hooks.first() {
        shots.push(Shot { id: "shot-1".into(), beat: BeatKind::Hook, what: h.first_shot.clone(), tip: general_tip.into() });
    }
    for s in &ui.shots {
        let what = ctx.slots.fill(&s.what, Some(&ctx.ui.neutral)).unwrap_or_else(|| s.what.replace(['{', '}'], ""));
        shots.push(Shot { id: format!("shot-{}", shots.len() + 1), beat: s.beat, what, tip: s.tip.clone() });
    }
    Angle { id: format.id().into(), name: ui.name.clone(), reason, format, scripts, hooks, shots }
}

/// The plan: three ranked angles with scripts, hooks and shots. `lang` is
/// the app's language (names, reasons, filming tips); the scripts follow
/// the brief's dialect.
pub fn plan(card: &ProductCard, brief: &AdBrief, lang: Lang) -> AdPlan {
    let ctx = Ctx::new(card, brief, lang);
    let kinds = kind_of(card);
    let mut used_hooks: HashSet<String> = HashSet::new();
    let mut angles = Vec::new();
    for format in ranked_formats(card, brief).into_iter().take(ANGLES) {
        let angle = build_angle(&ctx, &kinds, format, &used_hooks);
        used_hooks.extend(angle.hooks.iter().map(|h| h.id.clone()));
        angles.push(angle);
    }
    AdPlan { angles, script_language: brief.dialect.lang(), by: "rules".into() }
}

/// A small, fast random number source (SplitMix64), so "another hook" is
/// repeatable for a given seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            items.swap(i, j);
        }
    }
}

/// Five more hooks for an angle, different for each seed, avoiding the
/// angle's own hooks when there are enough others. Like the plan, never a
/// third-person story or a before and after without real use.
pub fn more_hooks(card: &ProductCard, brief: &AdBrief, angle: &Angle, lang: Lang, seed: u64) -> Vec<Hook> {
    let ctx = Ctx::new(card, brief, lang);
    let mut rng = Rng(seed ^ 0x5151_A11D_0000_0000);
    let mut families: Vec<HookFamily> = HookFamily::ALL.iter().copied().filter(|f| ctx.family_allowed(*f)).collect();
    rng.shuffle(&mut families);
    let own: HashSet<String> = angle.hooks.iter().map(|h| h.id.clone()).collect();
    let build = |skip: &HashSet<String>, rng: &mut Rng| -> Vec<Vec<Hook>> {
        families
            .iter()
            .map(|f| {
                let (mut strict, mut neutral) = ctx.family_hooks(*f);
                strict.retain(|h| !skip.contains(&h.id));
                neutral.retain(|h| !skip.contains(&h.id));
                rng.shuffle(&mut strict);
                rng.shuffle(&mut neutral);
                strict.into_iter().chain(neutral).collect()
            })
            .collect()
    };
    let hooks = take_hooks(build(&own, &mut rng), HOOKS_PER_ANGLE, &[0, 1, 2, 3, 4]);
    if hooks.len() >= HOOKS_PER_ANGLE {
        return hooks;
    }
    take_hooks(build(&HashSet::new(), &mut rng), HOOKS_PER_ANGLE, &[0, 1, 2, 3, 4])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brief::Placement;
    use crate::card::{Fact, Price};

    fn full_card() -> ProductCard {
        ProductCard {
            name: Some(Fact::page("Hydro Bottle 750ml - Matte Black")),
            price: Some(Price::new(99.0, "SAR".into())),
            benefits: vec![
                Fact::page("Keeps drinks cold for 24 hours with double-wall steel"),
                Fact::page("Leak-proof lid"),
                Fact::page("Fits car cup holders"),
            ],
            url: Some("https://shop.example/bottle".into()),
            ..ProductCard::default()
        }
    }

    fn arabic_card() -> ProductCard {
        ProductCard {
            name: Some(Fact::page("عطر العود الملكي")),
            price: Some(Price::new(149.0, "SAR".into())),
            benefits: vec![Fact::page("ثبات يدوم 12 ساعة"), Fact::page("تغليف هدية مجاني")],
            language: Lang::Ar,
            ..ProductCard::default()
        }
    }

    #[test]
    fn libraries_are_complete() {
        for lang in [Lang::Ar, Lang::En] {
            let lib = library(lang);
            for f in HookFamily::ALL {
                assert!(lib.families.get(&f).map_or(0, Vec::len) >= 4, "{lang:?} {f:?} needs at least 4 templates");
            }
            for f in Format::ALL {
                let d = lib.formats.get(&f).unwrap_or_else(|| panic!("{lang:?} misses {f:?}"));
                assert!(!d.name.is_empty() && !d.reasons.is_empty() && !d.shots.is_empty());
                assert!(!d.beats.problem.is_empty() && !d.beats.fix.is_empty() && !d.beats.proof.is_empty());
                assert!(d.families.len() >= 3);
            }
            if lang == Lang::Ar {
                assert!(lib.families.values().flatten().all(|l| l.msa.is_some()), "every Arabic hook has an MSA version");
            }
        }
    }

    #[test]
    fn plan_has_three_angles_with_scripts_and_hooks() {
        let brief = AdBrief { used_it: Some(true), problem: Some("Warm water at the gym".into()), dialect: Dialect::English, ..AdBrief::default() };
        let p = plan(&full_card(), &brief, Lang::En);
        assert_eq!(p.angles.len(), 3);
        assert_eq!(p.angles[0].format, Format::ProblemFix);
        for a in &p.angles {
            assert_eq!(a.scripts.iter().map(|s| s.seconds).collect::<Vec<_>>(), vec![15, 30]);
            assert_eq!(a.hooks.len(), 5);
            let fams: HashSet<_> = a.hooks.iter().map(|h| h.family).collect();
            assert!(fams.len() >= 3, "{:?}", a.hooks);
            assert!(a.shots.len() >= 4 && a.shots.iter().all(|s| !s.what.is_empty()));
            assert!(!a.reason.is_empty());
            assert!(a.scripts[1].words > a.scripts[0].words, "30 s script says more");
            assert_eq!(a.scripts[0].beats[0].kind, BeatKind::Hook);
            assert_eq!(a.scripts[0].beats.last().unwrap().kind, BeatKind::Cta);
        }
        assert!(p.angles[0].reason.contains("warm water at the gym"), "{}", p.angles[0].reason);
        let all = serde_json::to_string(&p).unwrap();
        assert!(all.contains("Hydro Bottle 750ml") && !all.contains("Matte Black"));
    }

    #[test]
    fn experience_formats_are_never_offered_without_use() {
        for owner in [Owner::Mine, Owner::Brand] {
            for who in [Who::Me, Who::Friend, Who::HandsOnly] {
                for used in [None, Some(false)] {
                    let brief = AdBrief { used_it: used, owner, who_appears: who, ..AdBrief::default() };
                    let formats = ranked_formats(&full_card(), &brief);
                    assert!(formats.len() >= 3, "{brief:?}");
                    assert!(formats.iter().all(|f| !f.needs_use()), "{formats:?}");
                    if owner == Owner::Brand {
                        assert!(!formats.contains(&Format::FounderStory));
                    }
                    if who == Who::HandsOnly {
                        assert!(formats.iter().all(|f| !f.needs_face()));
                    }
                    let p = plan(&full_card(), &brief, Lang::Ar);
                    assert_eq!(p.angles.len(), 3);
                    for a in &p.angles {
                        assert!(a.hooks.iter().all(|h| h.family != HookFamily::BeforeAfter));
                    }
                }
            }
        }
        let used = AdBrief { used_it: Some(true), ..AdBrief::default() };
        assert!(ranked_formats(&full_card(), &used).contains(&Format::HonestReview));
    }

    #[test]
    fn before_and_after_needs_use() {
        let mut card = full_card();
        card.benefits.push(Fact::page("Removes stains from tiles"));
        let yes = AdBrief { used_it: Some(true), ..AdBrief::default() };
        assert!(ranked_formats(&card, &yes).contains(&Format::BeforeAfter));
        let no = AdBrief { used_it: Some(false), ..AdBrief::default() };
        assert!(!ranked_formats(&card, &no).contains(&Format::BeforeAfter));
    }

    fn briefs() -> Vec<AdBrief> {
        let mut out = Vec::new();
        for dialect in [Dialect::Gulf, Dialect::Msa, Dialect::English] {
            for used in [None, Some(true), Some(false)] {
                for owner in [Owner::Mine, Owner::Brand] {
                    for who in [Who::Me, Who::HandsOnly] {
                        out.push(AdBrief { dialect, used_it: used, owner, who_appears: who, ..AdBrief::default() });
                        out.push(AdBrief {
                            dialect,
                            used_it: used,
                            owner,
                            who_appears: who,
                            audience: Some("Busy mums".into()),
                            problem: Some("ضيق الوقت".into()),
                            difference: Some("made locally".into()),
                            offer: Some("free delivery".into()),
                            placements: vec![Placement::Reels],
                            answered: vec![],
                        });
                    }
                }
            }
        }
        out
    }

    fn assert_filled(text: &str, what: &str) {
        assert!(!text.contains('{') && !text.contains('}'), "unfilled slot in {what}: {text}");
        assert!(!text.trim().is_empty(), "empty {what}");
    }

    #[test]
    fn no_unfilled_slots_anywhere() {
        let cards = [full_card(), arabic_card(), ProductCard::default(), ProductCard { name: Some(Fact::user("Mug")), ..ProductCard::default() }];
        for card in &cards {
            for brief in briefs() {
                for lang in [Lang::Ar, Lang::En] {
                    let p = plan(card, &brief, lang);
                    assert_eq!(p.angles.len(), 3);
                    for a in &p.angles {
                        assert_filled(&a.reason, "reason");
                        for s in &a.scripts {
                            for b in &s.beats {
                                assert_filled(&b.spoken, "spoken");
                                assert_filled(&b.on_screen, "on screen");
                            }
                        }
                        for h in &a.hooks {
                            assert_filled(&h.spoken, "hook");
                            assert_filled(&h.on_screen, "hook on screen");
                            assert_filled(&h.first_shot, "first shot");
                        }
                        for s in &a.shots {
                            assert_filled(&s.what, "shot");
                        }
                        for seed in 0..25 {
                            for h in more_hooks(card, &brief, a, lang, seed) {
                                assert_filled(&h.spoken, "more hook");
                                assert_filled(&h.on_screen, "more hook on screen");
                                assert!(brief.used_it == Some(true) || h.family != HookFamily::BeforeAfter);
                                assert_ne!(h.family, HookFamily::ThirdPerson, "a third-person story Qassa can't know");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn gulf_and_msa_scripts_differ() {
        let gulf = AdBrief { used_it: Some(false), dialect: Dialect::Gulf, ..AdBrief::default() };
        let msa = AdBrief { dialect: Dialect::Msa, ..gulf.clone() };
        let g = plan(&arabic_card(), &gulf, Lang::Ar);
        let m = plan(&arabic_card(), &msa, Lang::Ar);
        assert_eq!(g.script_language, Lang::Ar);
        assert_ne!(g.angles[0].hooks[0].spoken, m.angles[0].hooks[0].spoken);
        assert!(g.angles.iter().flat_map(|a| &a.hooks).any(|h| h.spoken.contains("عطر العود الملكي")));
        // The English UI still gets English names and tips with an Arabic script.
        let en_ui = plan(&arabic_card(), &gulf, Lang::En);
        assert!(en_ui.angles[0].name.is_ascii());
        assert!(en_ui.angles[0].hooks[0].first_shot.is_ascii());
    }

    #[test]
    fn unconfirmed_photo_facts_stay_out_of_the_plan_and_captions() {
        let brief = AdBrief { used_it: Some(false), dialect: Dialect::English, ..AdBrief::default() };
        let mut card = ProductCard { name: Some(Fact::page("Hydro Bottle")), benefits: vec![Fact::photo("Glows in the dark")], ..ProductCard::default() };
        let said = |card: &ProductCard| {
            let p = plan(card, &brief, Lang::En);
            let mut all = String::new();
            for a in &p.angles {
                for b in a.scripts.iter().flat_map(|s| &s.beats) {
                    all.push_str(&format!("{} {} ", b.spoken, b.on_screen));
                }
                for h in a.hooks.iter().chain(&more_hooks(card, &brief, a, Lang::En, 1)) {
                    all.push_str(&format!("{} {} ", h.spoken, h.on_screen));
                }
            }
            for pl in Placement::ALL {
                all.push_str(&crate::variants::caption(card, &brief, pl, Lang::En));
            }
            all.to_lowercase()
        };
        assert!(!said(&card).contains("glows"), "a guess from a photo reached the ad");
        card.confirm_all();
        assert!(said(&card).contains("glows in the dark"), "a confirmed photo fact can be used");
    }

    #[test]
    fn more_hooks_change_with_the_seed() {
        let brief = AdBrief { used_it: Some(true), problem: Some("messy cables".into()), dialect: Dialect::English, ..AdBrief::default() };
        let card = full_card();
        let p = plan(&card, &brief, Lang::En);
        let a = &p.angles[0];
        let sets: Vec<Vec<String>> = (0..6).map(|s| more_hooks(&card, &brief, a, Lang::En, s).into_iter().map(|h| h.id).collect()).collect();
        for s in &sets {
            assert_eq!(s.len(), 5);
            assert!(s.iter().all(|id| !a.hooks.iter().any(|h| &h.id == id)), "repeats a plan hook");
        }
        let distinct: HashSet<_> = sets.iter().collect();
        assert!(distinct.len() >= 4, "{sets:?}");
        assert_eq!(more_hooks(&card, &brief, a, Lang::En, 3).into_iter().map(|h| h.id).collect::<Vec<_>>(), sets[3]);
        let fams: HashSet<_> = more_hooks(&card, &brief, a, Lang::En, 9).iter().map(|h| h.family).collect();
        assert!(fams.len() >= 3);
    }

    #[test]
    fn claim_hooks_use_page_numbers_only() {
        let brief = AdBrief { used_it: Some(false), dialect: Dialect::English, ..AdBrief::default() };
        let mut card = full_card();
        card.price = None;
        card.benefits = vec![Fact::page("Leak-proof lid")];
        let lib = library(Lang::En);
        let ctx = Ctx::new(&card, &brief, Lang::En);
        let (strict, neutral) = ctx.family_hooks(HookFamily::Claim);
        assert!(strict.is_empty() && neutral.is_empty(), "no numbers on the card, no claim hooks");
        assert!(!lib.families[&HookFamily::Claim].is_empty());
        let card = full_card();
        let ctx = Ctx::new(&card, &brief, Lang::En);
        let (strict, _) = ctx.family_hooks(HookFamily::Claim);
        assert!(strict.iter().any(|h| h.spoken.contains("Keeps drinks cold for 24 hours")), "{strict:?}");
    }

    #[test]
    fn text_helpers() {
        assert_eq!(shorten("Keeps drinks cold for 24 hours with double-wall steel."), "Keeps drinks cold for 24 hours with double-wall steel");
        assert_eq!(shorten("Made from recycled ocean plastic, so every bottle you buy helps clean our beaches"), "Made from recycled ocean plastic");
        assert_eq!(soften("Busy mums", Lang::En), "busy mums");
        assert_eq!(soften("TV fans", Lang::En), "TV fans");
        assert_eq!(capitalise_sentences("one: keeps cold. then more? yes"), "One: keeps cold. Then more? Yes");
    }

    #[test]
    fn hands_only_first_shots_show_no_face() {
        let brief = AdBrief { used_it: Some(false), who_appears: Who::HandsOnly, dialect: Dialect::English, ..AdBrief::default() };
        let face = library(Lang::En).shots["faceClose"].clone();
        let p = plan(&full_card(), &brief, Lang::En);
        assert!(p.angles.iter().flat_map(|a| &a.hooks).all(|h| h.first_shot != face));
    }
}
