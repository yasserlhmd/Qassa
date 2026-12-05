//! Auto zooms: a short push-in on the words that carry a line, the way
//! editors of talking videos keep the eye busy. Found from the words alone:
//! numbers, questions and strong words, spaced out so it never feels busy.
use crate::captions::Word;
use crate::model::{Id, Timeline};
use crate::motion::{Motion, MotionKey};
use crate::Time;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emphasis {
    Number,
    Question,
    Strong,
}

/// Seconds between two zooms, at least.
pub const ZOOM_GAP: f64 = 3.5;
/// How much a zoom pushes in.
pub const ZOOM_SCALE: f32 = 1.15;
/// The closest two zooms can be: one push in, hold and back must end first.
pub const ZOOM_MIN_GAP: f64 = 2.0;
const PUSH: f64 = 0.15;
const HOLD: f64 = 1.4;
const BACK: f64 = 0.35;

const NUMBER_WORDS: &[&str] = &[
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "twenty",
    "hundred",
    "thousand",
    "million",
    "billion",
    "percent",
    "half",
    "double",
    "واحد",
    "اثنين",
    "اثنان",
    "ثلاث",
    "اربع",
    "خمس",
    "ست",
    "سبع",
    "ثمان",
    "تسع",
    "عشر",
    "عشرين",
    "مئه",
    "ميه",
    "الف",
    "الاف",
    "مليون",
    "مليار",
    "نص",
    "نصف",
    "بالمئه",
    "ضعف",
];
const QUESTION_WORDS: &[&str] = &[
    "why",
    "how",
    "what",
    "who",
    "when",
    "where",
    "which",
    "ever",
    "ليش",
    "لماذا",
    "كيف",
    "شلون",
    "متى",
    "وين",
    "اين",
    "هل",
    "مين",
    "من",
    "ماذا",
    "شو",
    "ايش",
];
const STRONG_WORDS: &[&str] = &[
    "never",
    "always",
    "best",
    "worst",
    "secret",
    "most",
    "important",
    "free",
    "biggest",
    "mistake",
    "stop",
    "must",
    "only",
    "everything",
    "nobody",
    "amazing",
    "huge",
    "ابدا",
    "دائما",
    "افضل",
    "اسوا",
    "سر",
    "اهم",
    "مجانا",
    "مجاني",
    "اكبر",
    "خطا",
    "غلط",
    "توقف",
    "لازم",
    "فقط",
    "كل",
    "اقوى",
    "رهيب",
    "مستحيل",
];

/// Lower case, no punctuation, Arabic letters folded the same way captions are searched.
pub(crate) fn plain(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .filter(|c| !('\u{064B}'..='\u{065F}').contains(c))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            c => c,
        })
        .collect()
}

/// A number or a strong word: worth a colour in captions.
pub fn is_key_word(text: &str) -> bool {
    let p = plain(text);
    let bare = p.strip_prefix('و').unwrap_or(&p);
    text.chars().any(|c| c.is_numeric()) || [NUMBER_WORDS, STRONG_WORDS].iter().any(|l| l.contains(&p.as_str()) || l.contains(&bare))
}

/// Words that call for an emoji, and the built-in emoji (Twemoji file name).
const EMOJI_WORDS: &[(&str, &[&str])] = &[
    ("1f4b0", &["money", "riyal", "riyals", "dollar", "dollars", "price", "cost", "rich", "salary", "ريال", "فلوس", "سعر", "مال", "دولار", "راتب"]),
    ("1f525", &["fire", "hot", "crazy", "insane", "نار", "رهيب", "خطير", "حار"]),
    ("2764", &["love", "heart", "حب", "احب", "قلب", "احبكم"]),
    ("2615", &["coffee", "قهوه", "كوفي"]),
    ("1f602", &["funny", "laugh", "lol", "joke", "ضحك", "نكته", "يضحك"]),
    ("1f4a1", &["idea", "tip", "tips", "trick", "secret", "فكره", "نصيحه", "سر", "حيله"]),
    ("1f680", &["grow", "growth", "launch", "rocket", "نمو", "اطلاق", "انطلاق"]),
    ("1f4c8", &["sales", "percent", "profit", "data", "مبيعات", "نسبه", "ارباح", "بالمئه"]),
    ("26a0", &["careful", "warning", "mistake", "avoid", "danger", "انتبه", "تحذير", "خطا", "غلط", "احذر"]),
    ("2705", &["done", "correct", "solved", "تم", "صح", "انحلت"]),
    ("1f389", &["celebrate", "party", "congrats", "congratulations", "birthday", "مبروك", "احتفال", "عيد"]),
    ("1f440", &["look", "watch", "شوف", "شوفوا", "انظر", "لاحظ"]),
    ("2b50", &["best", "star", "favourite", "favorite", "افضل", "نجم", "المفضل"]),
    ("1f3b5", &["music", "song", "موسيقى", "اغنيه"]),
    ("1f4f8", &["photo", "camera", "picture", "صوره", "كاميرا", "تصوير"]),
    ("1f92f", &["wow", "shocking", "unbelievable", "mind", "صدمه", "مستحيل", "ياااه"]),
    ("1f4af", &["perfect", "100", "١٠٠", "مثالي", "ميه"]),
    ("1f44f", &["bravo", "great", "well", "برافو", "كفو", "ابداع"]),
    ("1f914", &["why", "think", "wonder", "ليش", "لماذا", "افكر"]),
];

/// The emoji that fits a caption's words, if one does: the first match wins.
pub fn emoji_for<'a>(words: impl IntoIterator<Item = &'a str>) -> Option<&'static str> {
    for w in words {
        let p = plain(w);
        let bare = p.strip_prefix('و').unwrap_or(&p);
        let bare = bare.strip_prefix("ال").filter(|r| r.chars().count() > 1).unwrap_or(bare);
        if let Some((e, _)) = EMOJI_WORDS.iter().find(|(_, list)| list.contains(&p.as_str()) || list.contains(&bare)) {
            return Some(e);
        }
    }
    None
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end().ends_with(['.', '!', '?', '؟'])
}

fn is_question(text: &str) -> bool {
    text.trim_end().ends_with(['?', '؟'])
}

/// The moments worth a zoom, in source time, best first within each gap.
pub fn emphasis(words: &[Word]) -> Vec<(Time, Emphasis)> {
    emphasis_spaced(words, ZOOM_GAP)
}

/// Like [`emphasis`], with at least `gap_seconds` between two moments.
pub fn emphasis_spaced(words: &[Word], gap_seconds: f64) -> Vec<(Time, Emphasis)> {
    // A question zooms where it starts, so the push lands as it is asked.
    let mut marks: Vec<(usize, Emphasis)> = Vec::new();
    let mut start = 0;
    for (i, w) in words.iter().enumerate() {
        let p = plain(&w.text);
        // "و" glued on front means "and": "وخمس" is still a number.
        let bare = p.strip_prefix('و').unwrap_or(&p);
        let is = |list: &[&str]| list.contains(&p.as_str()) || list.contains(&bare);
        if w.text.chars().any(|c| c.is_numeric()) || is(NUMBER_WORDS) {
            marks.push((i, Emphasis::Number));
        } else if is(STRONG_WORDS) || w.text.trim_end().ends_with('!') {
            marks.push((i, Emphasis::Strong));
        }
        if is_question(&w.text) {
            // The question starts at its question word ("why", "ليش"), else a
            // few words back: a long run-on line doesn't zoom at its far start.
            let from = start.max(i.saturating_sub(8));
            let asked = (from..=i).rev().find(|&j| {
                let q = plain(&words[j].text);
                let bare = q.strip_prefix('و').unwrap_or(&q);
                QUESTION_WORDS.contains(&q.as_str()) || QUESTION_WORDS.contains(&bare)
            });
            marks.push((asked.unwrap_or(from), Emphasis::Question));
        }
        if ends_sentence(&w.text) {
            start = i + 1;
        }
    }
    marks.sort_by_key(|(i, k)| (*i, rank(*k)));
    // Keep them apart: when two are close, the stronger kind wins.
    let gap = Time::from_seconds(gap_seconds);
    let mut out: Vec<(Time, Emphasis)> = Vec::new();
    for (i, kind) in marks {
        let at = words[i].start;
        match out.last_mut() {
            Some(&mut (last_at, last_kind)) if at - last_at < gap => {
                let clear_of_earlier = out.len() < 2 || out[out.len() - 2].0 + gap <= at;
                if rank(kind) < rank(last_kind) && clear_of_earlier {
                    *out.last_mut().unwrap() = (at, kind);
                }
            }
            _ => out.push((at, kind)),
        }
    }
    out
}

fn rank(k: Emphasis) -> u8 {
    match k {
        Emphasis::Number => 0,
        Emphasis::Question => 1,
        Emphasis::Strong => 2,
    }
}

impl Timeline {
    /// Where sound effects fit: a whoosh on each cut to another recording
    /// in the picture and a pop as each title or sticker appears, kept apart.
    pub fn sound_effect_spots(&self) -> Vec<(&'static str, Time)> {
        let mut spots: Vec<(&'static str, Time)> = Vec::new();
        if let Some(track) = self.tracks.iter().find(|t| t.kind == crate::model::TrackKind::Video && !t.hidden) {
            let mut clips: Vec<_> = track.clips.iter().collect();
            clips.sort_by_key(|c| c.start);
            for w in clips.windows(2) {
                // Jump cuts inside one recording (pauses taken out) stay
                // quiet: a whoosh on each would be tiring.
                if w[0].asset != w[1].asset && (w[1].start - w[0].end()).0.abs() <= Time::from_seconds(0.05).0 {
                    spots.push(("whoosh", w[1].start));
                }
            }
        }
        spots.extend(self.titles.iter().map(|t| ("pop", t.start)));
        spots.extend(self.stickers.iter().map(|s| ("pop", s.start)));
        spots.sort_by_key(|s| s.1);
        let gap = Time::from_seconds(0.8);
        let mut out: Vec<(&'static str, Time)> = Vec::new();
        for s in spots {
            if out.last().is_none_or(|l| s.1 - l.1 >= gap) {
                out.push(s);
            }
        }
        out
    }

    /// A zoom motion for every picture clip whose words have moments worth a
    /// zoom. Clips that already move are left as they are.
    pub fn auto_zooms(&self) -> Vec<(Id, Motion)> {
        self.auto_zooms_with(ZOOM_GAP, ZOOM_SCALE, false)
    }

    /// Auto zooms at least `gap` seconds apart that push in to `scale`.
    /// With `untimed`, clips without words get a push-in every `gap` seconds
    /// too (a copied style that zooms on a steady rhythm). Clips that already
    /// move are left as they are. The gap is kept between 2 and 30 seconds
    /// and the scale between 1.02 and 1.6, so zooms never overlap or fly off.
    pub fn auto_zooms_with(&self, gap: f64, scale: f32, untimed: bool) -> Vec<(Id, Motion)> {
        let gap = if gap.is_finite() { gap.clamp(ZOOM_MIN_GAP, 30.0) } else { ZOOM_GAP };
        let scale = if scale.is_finite() { scale.clamp(1.02, 1.6) } else { ZOOM_SCALE };
        let mut out = Vec::new();
        for track in self.tracks.iter().filter(|t| t.kind == crate::model::TrackKind::Video) {
            for c in &track.clips {
                if c.motion.is_some() {
                    continue;
                }
                let from = c.source_in + Time::from_seconds(0.3);
                let to = c.source_out() - Time::from_seconds(PUSH + HOLD + BACK);
                let moments: Vec<Time> = match self.transcripts.get(&c.asset) {
                    Some(t) => emphasis_spaced(&t.words, gap).into_iter().map(|(at, _)| at).collect(),
                    None if untimed && self.assets.get(&c.asset).is_some_and(|a| a.kind == crate::model::AssetKind::Video) => {
                        let mut at = from + Time::from_seconds(PUSH);
                        let mut all = Vec::new();
                        while at <= to {
                            all.push(at);
                            at = at + Time::from_seconds(gap);
                        }
                        all
                    }
                    None => continue,
                };
                let mut keys: Vec<MotionKey> = Vec::new();
                for at in moments.into_iter().filter(|at| *at >= from && *at <= to) {
                    if keys.len() + 4 > 200 {
                        break;
                    }
                    let k = |t: f64, scale: f32| MotionKey { scale, ..MotionKey::at(at + Time::from_seconds(t)) };
                    keys.extend([k(-PUSH, 1.0), k(0.0, scale), k(HOLD, scale), k(HOLD + BACK, 1.0)]);
                }
                if !keys.is_empty() {
                    out.push((c.id.clone(), Motion { keys }));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<Word> {
        text.split_whitespace().enumerate().map(|(i, w)| Word::new(w, Time::from_seconds(i as f64), Time::from_seconds(i as f64 + 0.6))).collect()
    }

    #[test]
    fn numbers_questions_and_strong_words() {
        let w = words("Hi all. Today I spent 300 riyals on coffee. Was it worth it? Honestly it was the best cup in town and I will tell you why.");
        let found = emphasis(&w);
        let kinds: Vec<Emphasis> = found.iter().map(|(_, k)| *k).collect();
        assert_eq!(kinds, [Emphasis::Number, Emphasis::Question, Emphasis::Strong]);
        assert_eq!(found[0].0, w[5].start, "on the number");
        assert_eq!(found[1].0, w[9].start, "where the question starts");
        for pair in found.windows(2) {
            assert!(pair[1].0 - pair[0].0 >= Time::from_seconds(ZOOM_GAP));
        }
    }

    #[test]
    fn arabic_words_count_too() {
        let w = words("السلام عليكم. اليوم جربت خمس مقاهي في الرياض كلها حلوة. ليش اخترت هذا بالذات؟ لأنه افضل مكان للقهوة");
        let kinds: Vec<Emphasis> = emphasis(&w).iter().map(|(_, k)| *k).collect();
        assert_eq!(kinds, [Emphasis::Number, Emphasis::Question, Emphasis::Strong]);
    }

    #[test]
    fn key_words_and_emoji() {
        assert!(is_key_word("300") && is_key_word("Never!") && is_key_word("وخمس") && !is_key_word("coffee"));
        assert_eq!(emoji_for(["I", "love", "this"]), Some("2764"));
        assert_eq!(emoji_for(["القهوة", "هنا", "حلوة"]), Some("2615"));
        assert_eq!(emoji_for(["so", "we", "went"]), None);
    }

    #[test]
    fn plain_talk_gets_no_zoom() {
        assert!(emphasis(&words("so we went to the shop and then we came home again")).is_empty());
    }
}
