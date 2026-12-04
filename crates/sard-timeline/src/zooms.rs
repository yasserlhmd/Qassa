//! Auto zooms: a short push-in on the words that carry a line, the way
//! editors of talking videos keep the eye busy. Found from the words alone:
//! numbers, questions and strong words, spaced out so it never feels busy.
use crate::captions::Word;
use crate::motion::{Motion, MotionKey};
use crate::model::{Id, Timeline};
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
const PUSH: f64 = 0.15;
const HOLD: f64 = 1.4;
const BACK: f64 = 0.35;

const NUMBER_WORDS: &[&str] = &[
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "twenty", "hundred", "thousand", "million",
    "billion", "percent", "half", "double", "واحد", "اثنين", "اثنان", "ثلاث", "اربع", "خمس", "ست", "سبع", "ثمان", "تسع", "عشر",
    "عشرين", "مئه", "ميه", "الف", "الاف", "مليون", "مليار", "نص", "نصف", "بالمئه", "ضعف",
];
const QUESTION_WORDS: &[&str] = &[
    "why", "how", "what", "who", "when", "where", "which", "ever", "ليش", "لماذا", "كيف", "شلون", "متى", "وين", "اين", "هل", "مين", "من", "ماذا", "شو", "ايش",
];
const STRONG_WORDS: &[&str] = &[
    "never", "always", "best", "worst", "secret", "most", "important", "free", "biggest", "mistake", "stop", "must", "only", "everything",
    "nobody", "amazing", "huge", "ابدا", "دائما", "افضل", "اسوا", "سر", "اهم", "مجانا", "مجاني", "اكبر", "خطا", "غلط", "توقف", "لازم", "فقط",
    "كل", "اقوى", "رهيب", "مستحيل",
];

/// Lower case, no punctuation, Arabic letters folded the same way captions are searched.
fn plain(text: &str) -> String {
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

fn ends_sentence(text: &str) -> bool {
    text.trim_end().ends_with(['.', '!', '?', '؟'])
}

fn is_question(text: &str) -> bool {
    text.trim_end().ends_with(['?', '؟'])
}

/// The moments worth a zoom, in source time, best first within each gap.
pub fn emphasis(words: &[Word]) -> Vec<(Time, Emphasis)> {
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
        if is_question(&w.text) || (i == start && is(QUESTION_WORDS) && words[i..].iter().take(12).any(|x| is_question(&x.text))) {
            if !marks.iter().any(|(j, k)| *j == start && *k == Emphasis::Question) {
                marks.push((start, Emphasis::Question));
            }
        }
        if ends_sentence(&w.text) {
            start = i + 1;
        }
    }
    marks.sort_by_key(|(i, k)| (*i, rank(*k)));
    // Keep them apart: when two are close, the stronger kind wins.
    let gap = Time::from_seconds(ZOOM_GAP);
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
    /// A zoom motion for every picture clip whose words have moments worth a
    /// zoom. Clips that already move are left as they are.
    pub fn auto_zooms(&self) -> Vec<(Id, Motion)> {
        let mut out = Vec::new();
        for track in self.tracks.iter().filter(|t| t.kind == crate::model::TrackKind::Video) {
            for c in &track.clips {
                if c.motion.is_some() {
                    continue;
                }
                let Some(t) = self.transcripts.get(&c.asset) else { continue };
                let from = c.source_in + Time::from_seconds(0.3);
                let to = c.source_out() - Time::from_seconds(PUSH + HOLD + BACK);
                let mut keys: Vec<MotionKey> = Vec::new();
                for (at, _) in emphasis(&t.words).into_iter().filter(|(at, _)| *at >= from && *at <= to) {
                    if keys.len() + 4 > 200 {
                        break;
                    }
                    let k = |t: f64, scale: f32| MotionKey { scale, ..MotionKey::at(at + Time::from_seconds(t)) };
                    keys.extend([k(-PUSH, 1.0), k(0.0, ZOOM_SCALE), k(HOLD, ZOOM_SCALE), k(HOLD + BACK, 1.0)]);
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
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| Word::new(w, Time::from_seconds(i as f64), Time::from_seconds(i as f64 + 0.6)))
            .collect()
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
    fn plain_talk_gets_no_zoom() {
        assert!(emphasis(&words("so we went to the shop and then we came home again")).is_empty());
    }
}
