//! Finding where something was said: forgiving about case, Arabic letter
//! forms, short vowels and punctuation.

use crate::{Id, Time, TimedWord};
use serde::Serialize;

/// A word made comparable: lower case, no punctuation, no Arabic short
/// vowels or stretching, and one form for alef, taa marbuta and yaa.
pub fn normalize(word: &str) -> String {
    word.chars()
        .filter(|c| !matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}'))
        .filter_map(|c| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => Some('ا'),
            'ة' => Some('ه'),
            'ى' => Some('ي'),
            'ؤ' => Some('و'),
            'ئ' => Some('ي'),
            c if c.is_alphanumeric() || c == '\'' => Some(c),
            _ => None,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// One place the words were said.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    /// On the timeline.
    pub start: Time,
    pub end: Time,
    pub asset: Id,
    /// A few words around the match: before, the match, after.
    pub before: String,
    pub said: String,
    pub after: String,
}

/// How many words of context to show on each side.
const AROUND: usize = 5;

fn word_matches(word: &str, wanted: &str, last: bool) -> bool {
    if word == wanted {
        return true;
    }
    let (wl, ql) = (word.chars().count(), wanted.chars().count());
    if ql == 0 || wl <= ql {
        return false;
    }
    if wanted.chars().next().is_some_and(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        // Arabic joins "و", "ب", "ال" in front and "نا", "ها" behind.
        word.contains(wanted) && wl - ql <= 4
    } else {
        // The start of a word: the one being typed, or a long enough one.
        word.starts_with(wanted) && (last || ql >= 4)
    }
}

/// Where `query` was said in `words`, in time order, at most `limit`.
pub fn find(words: &[TimedWord], query: &str, limit: usize) -> Vec<Hit> {
    let wanted: Vec<String> = query.split_whitespace().map(normalize).filter(|w| !w.is_empty()).collect();
    if wanted.is_empty() || words.is_empty() {
        return Vec::new();
    }
    let norm: Vec<String> = words.iter().map(|w| normalize(&w.text)).collect();
    let n = wanted.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i + n <= words.len() && out.len() < limit {
        let same_clip = words[i..i + n].iter().all(|w| w.asset == words[i].asset);
        let hit = same_clip && (0..n).all(|k| word_matches(&norm[i + k], &wanted[k], k == n - 1));
        if hit {
            let text = |r: std::ops::Range<usize>| words[r].iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            out.push(Hit {
                start: words[i].start,
                end: words[i + n - 1].end,
                asset: words[i].asset.clone(),
                before: text(i.saturating_sub(AROUND)..i),
                said: text(i..i + n),
                after: text(i + n..(i + n + AROUND).min(words.len())),
            });
            i += n;
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<TimedWord> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| TimedWord {
                text: w.into(),
                start: Time::from_seconds(i as f64),
                end: Time::from_seconds(i as f64 + 0.8),
                asset: "a".into(),
                index: i,
            })
            .collect()
    }

    #[test]
    fn arabic_forms_and_vowels_do_not_matter() {
        assert_eq!(normalize("إِسْلامٌ،"), "اسلام");
        assert_eq!(normalize("مدرسة"), normalize("مدرسه"));
        assert_eq!(normalize("Bread!"), "bread");
        let w = words("أهلاً بكم اليوم نتكلم عن الخُبز في البيت وبالخبز الأسمر");
        let hits = find(&w, "خبز", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].said, "الخُبز");
        assert_eq!(hits[0].start, Time::from_seconds(5.0));
        assert_eq!(hits[0].before, "أهلاً بكم اليوم نتكلم عن");
        assert_eq!(hits[1].said, "وبالخبز");
        assert_eq!(find(&w, "اهلا بكم", 10)[0].said, "أهلاً بكم");
    }

    #[test]
    fn english_phrases_and_limits() {
        let w = words("Today we bake sourdough. Sourdough needs time, and baking sourdough is fun.");
        let hits = find(&w, "sourdough", 10);
        assert_eq!(hits.len(), 3);
        assert_eq!(find(&w, "sourdough", 2).len(), 2);
        assert_eq!(find(&w, "bak", 10).iter().map(|h| h.said.as_str()).collect::<Vec<_>>(), ["bake", "baking"]);
        assert_eq!(find(&w, "baking sourdough", 10)[0].after, "is fun.");
        assert!(find(&w, "   ", 10).is_empty());
        assert!(find(&w, "pizza", 10).is_empty());
        // "is" is not found inside "this".
        assert!(find(&words("this one"), "is", 10).is_empty());
    }
}
