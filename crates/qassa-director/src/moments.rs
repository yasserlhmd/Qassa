use qassa_timeline::{Time, TimedWord, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};

/// A run of words said together, in timeline time.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentence {
    pub text: String,
    pub start: Time,
    pub end: Time,
    /// How many words, and their total spoken time (to judge pauses).
    pub words: usize,
    pub spoken: Time,
}

impl Sentence {
    pub fn ends_cleanly(&self) -> bool {
        self.text.trim_end().ends_with(['.', '!', '?', '؟', '…', '۔'])
    }
    pub fn is_question(&self) -> bool {
        self.text.trim_end().ends_with(['?', '؟'])
    }
}

/// A suggested short: a part of the timeline with a title and a hook.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Moment {
    pub start: Time,
    pub end: Time,
    /// A few words to name it, in the speaker's language.
    pub title: String,
    /// The line to put on screen in the first seconds.
    pub hook: String,
    /// Why it was picked, in a sentence.
    pub why: String,
    /// 0..1, higher is better.
    pub score: f32,
    /// Who picked it: the language model or the simple rules.
    #[serde(default)]
    pub by: PickedBy,
    /// How sure Qassa is that it works as a short, from what can be checked.
    #[serde(default)]
    pub sure: Sure,
    /// What speaks for it and against it, checked against the transcript.
    #[serde(default)]
    pub signals: Vec<Signal>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PickedBy {
    Ai,
    #[default]
    Rules,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sure {
    High,
    #[default]
    Medium,
    Low,
}

/// One checkable reason, named by a key the interface translates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Signal {
    // For it.
    OpensWithQuestion,
    OpensWithNumber,
    StrongOpening,
    EndsCleanly,
    Lively,
    GoodLength,
    // Against it.
    EndsMidThought,
    LongPause,
    SlowStart,
    FlatOpening,
    TooShort,
    TooLong,
}

impl Signal {
    pub fn is_good(self) -> bool {
        matches!(self, Signal::OpensWithQuestion | Signal::OpensWithNumber | Signal::StrongOpening | Signal::EndsCleanly | Signal::Lively | Signal::GoodLength)
    }
}

/// A pause this long inside a short is worth a warning.
const LONG_PAUSE: Time = Time(TICKS_PER_SECOND * 3 / 2);

/// Checks a moment against the transcript and says, honestly, what speaks for
/// and against it, and how sure that makes Qassa. The same checks apply
/// whoever picked it, so an AI pick gets no free pass.
pub fn assess(m: &mut Moment, all: &[Sentence], len: ShortLength) {
    let slack = Time(TICKS_PER_SECOND / 10);
    let inside: Vec<&Sentence> = all.iter().filter(|x| x.start + slack >= m.start && x.end <= m.end + slack).collect();
    let mut sig = Vec::new();
    if let (Some(first), Some(last)) = (inside.first(), inside.last()) {
        let q = first.is_question();
        let n = has_number(&first.text);
        let h = has_hook_word(&first.text);
        if q {
            sig.push(Signal::OpensWithQuestion);
        }
        if n {
            sig.push(Signal::OpensWithNumber);
        }
        if h && !q {
            sig.push(Signal::StrongOpening);
        }
        if !q && !n && !h {
            sig.push(Signal::FlatOpening);
        }
        sig.push(if last.ends_cleanly() { Signal::EndsCleanly } else { Signal::EndsMidThought });
        let dur = (m.end - m.start).as_seconds().max(0.1);
        let words: usize = inside.iter().map(|x| x.words).sum();
        let spoken: f64 = inside.iter().map(|x| x.spoken.as_seconds()).sum();
        let rate = words as f64 / dur;
        if (2.0..=4.5).contains(&rate) && spoken / dur >= 0.7 {
            sig.push(Signal::Lively);
        }
        if inside.windows(2).any(|w| w[1].start - w[0].end >= LONG_PAUSE) {
            sig.push(Signal::LongPause);
        }
        if first.start - m.start >= LONG_PAUSE {
            sig.push(Signal::SlowStart);
        }
    } else {
        sig.push(Signal::FlatOpening);
    }
    let d = m.end - m.start;
    if d < len.min {
        sig.push(Signal::TooShort);
    } else if d > len.max {
        sig.push(Signal::TooLong);
    } else if (25.0..=45.0).contains(&d.as_seconds()) {
        sig.push(Signal::GoodLength);
    }
    let good = sig.iter().filter(|s| s.is_good()).count();
    let bad = sig.len() - good;
    m.sure = if bad == 0 && good >= 3 {
        Sure::High
    } else if bad >= 2 || (bad == 1 && good <= 1) {
        Sure::Low
    } else {
        Sure::Medium
    };
    m.signals = sig;
}

impl Moment {
    pub fn duration(&self) -> Time {
        self.end - self.start
    }
}

/// How long shorts should be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShortLength {
    pub min: Time,
    pub max: Time,
}

impl Default for ShortLength {
    /// 20 seconds to a minute: what Reels, Shorts and TikTok favour.
    fn default() -> ShortLength {
        ShortLength { min: Time::from_seconds(20.0), max: Time::from_seconds(60.0) }
    }
}

/// A gap this long ends a sentence even without punctuation.
const BREAK: Time = Time(TICKS_PER_SECOND * 7 / 10);
/// Sentences longer than this are split, so moments can end inside long rambles.
const LONGEST: Time = Time(TICKS_PER_SECOND * 20);

/// Groups the timeline's words into sentences.
pub fn sentences(words: &[TimedWord]) -> Vec<Sentence> {
    let mut out: Vec<Sentence> = Vec::new();
    let mut cur: Option<Sentence> = None;
    for w in words {
        if let Some(s) = &cur {
            if w.start - s.end >= BREAK || w.start - s.start >= LONGEST {
                out.push(cur.take().unwrap());
            }
        }
        let s = cur.get_or_insert_with(|| Sentence { text: String::new(), start: w.start, end: w.end, words: 0, spoken: Time::ZERO });
        if !s.text.is_empty() {
            s.text.push(' ');
        }
        s.text.push_str(w.text.trim());
        s.end = s.end.max(w.end);
        s.words += 1;
        s.spoken = s.spoken + (w.end - w.start).max(Time::ZERO);
        if s.ends_cleanly() {
            out.push(cur.take().unwrap());
        }
    }
    out.extend(cur);
    out
}

/// Words that tend to open a good clip, in English and Arabic.
const HOOK_WORDS: &[&str] = &[
    "secret",
    "mistake",
    "mistakes",
    "never",
    "always",
    "why",
    "how",
    "best",
    "worst",
    "truth",
    "stop",
    "nobody",
    "everyone",
    "biggest",
    "first",
    "only",
    "actually",
    "problem",
    "simple",
    "free",
    "money",
    "imagine",
    "listen",
    "سر",
    "أسرار",
    "خطأ",
    "أخطاء",
    "غلط",
    "أبدا",
    "أبداً",
    "دائما",
    "دائماً",
    "ليش",
    "لماذا",
    "ليه",
    "كيف",
    "شلون",
    "أفضل",
    "أحسن",
    "أسوأ",
    "الحقيقة",
    "توقف",
    "لا أحد",
    "الكل",
    "أكبر",
    "أول",
    "فقط",
    "بس",
    "مشكلة",
    "بسيط",
    "مجاني",
    "فلوس",
    "تخيل",
    "اسمع",
];

fn clean(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

fn has_hook_word(text: &str) -> bool {
    text.split_whitespace().map(clean).any(|w| HOOK_WORDS.contains(&w.as_str()))
}

/// A number said as a number ("100", "٣", "5%"), not digits inside a word.
fn has_number(text: &str) -> bool {
    let digit = |c: char| c.is_ascii_digit() || ('٠'..='٩').contains(&c);
    text.split_whitespace().any(|w| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        !w.is_empty() && w.chars().all(|c| digit(c) || c == ',' || c == '.' || c == '٫') && w.chars().any(digit)
    })
}

/// How good sentences `a..=b` would be as a short, 0..1.
fn score(s: &[Sentence], a: usize, b: usize, len: ShortLength) -> f32 {
    let first = &s[a];
    let span = &s[a..=b];
    let dur = (s[b].end - first.start).as_seconds() as f32;
    let words: usize = span.iter().map(|x| x.words).sum();
    let spoken: f64 = span.iter().map(|x| x.spoken.as_seconds()).sum();
    let mut sc = 0.0;
    // A strong opening line.
    if first.is_question() {
        sc += 0.25;
    }
    if has_hook_word(&first.text) {
        sc += 0.2;
    }
    if has_number(&first.text) {
        sc += 0.1;
    }
    // Something to hold on to further in.
    let inner = span.iter().skip(1).filter(|x| x.is_question() || has_number(&x.text) || has_hook_word(&x.text)).count();
    sc += 0.15 * (inner as f32 / span.len().max(1) as f32 * 2.0).min(1.0);
    // Ends on a finished thought.
    if s[b].ends_cleanly() {
        sc += 0.1;
    }
    // Lively: talking, not pausing; 2-4 words a second.
    let rate = words as f32 / dur.max(0.1);
    sc += 0.1 * (1.0 - ((rate - 3.0).abs() / 2.0).min(1.0));
    sc += 0.05 * (spoken as f32 / dur.max(0.1)).min(1.0);
    // Near the sweet spot of about 35 seconds, which also leaves room for more picks.
    let ideal = ((len.min.as_seconds() + len.max.as_seconds()) / 2.0).min(35.0) as f32;
    sc += 0.15 * (1.0 - ((dur - ideal).abs() / ideal).min(1.0));
    sc.min(1.0)
}

fn shorten(text: &str, words: usize) -> String {
    let all: Vec<&str> = text.split_whitespace().collect();
    if all.len() <= words {
        return text.trim().to_owned();
    }
    let cut = all[..words].join(" ");
    format!("{}…", cut.trim_end_matches([',', '،', '.', ';', ':']))
}

/// The best `count` non-overlapping moments by simple rules, best first.
pub fn quick_moments(s: &[Sentence], len: ShortLength, count: usize) -> Vec<Moment> {
    let mut candidates = Vec::new();
    for a in 0..s.len() {
        for b in a..s.len() {
            let dur = s[b].end - s[a].start;
            if dur > len.max {
                break;
            }
            if dur >= len.min {
                candidates.push((score(s, a, b, len), a, b));
            }
        }
    }
    // Best first; among equals the earlier, then the shorter.
    candidates.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut out = Vec::new();
    for (sc, a, b) in candidates {
        if out.len() >= count {
            break;
        }
        if taken.iter().any(|&(x, y)| a <= y && x <= b) {
            continue;
        }
        taken.push((a, b));
        let span = &s[a..=b];
        // The title comes from the most striking line.
        let strong = span.iter().find(|x| x.is_question() || has_hook_word(&x.text) || has_number(&x.text)).unwrap_or(&span[0]);
        let why = match (s[a].is_question(), has_number(&s[a].text), has_hook_word(&s[a].text)) {
            (true, _, _) => "Opens with a question.",
            (_, true, _) => "Opens with a number.",
            (_, _, true) => "Opens with a strong line.",
            _ => "A complete, lively thought.",
        };
        out.push(Moment {
            start: s[a].start,
            end: s[b].end,
            title: shorten(&strong.text, 7),
            hook: shorten(&s[a].text, 12),
            why: why.into(),
            score: sc,
            by: PickedBy::Rules,
            sure: Sure::Medium,
            signals: Vec::new(),
        });
    }
    for m in &mut out {
        assess(m, s, len);
    }
    out
}
