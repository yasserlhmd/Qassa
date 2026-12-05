//! Word notes: "how I say this word". Each note pairs a word as it is
//! written ("Qassa") with how it should be said ("قصّة"), or an Arabic word
//! with the short vowels that make it read right. Notes are applied to the
//! text before any voice reads it, and their spellings are given to the
//! speech model as a hint, so captions spell names the person's way.

use qassa_speech::align::normalize;
use qassa_timeline::Word;
use serde::{Deserialize, Serialize};

/// At most this many notes are kept.
pub const MAX_NOTES: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordNote {
    /// As written in scripts and captions.
    pub written: String,
    /// How a voice should say it.
    pub say: String,
}

/// Notes as kept: trimmed, the empty ones and repeats (by written word,
/// the later one wins) dropped, at most [`MAX_NOTES`].
pub fn tidy(notes: Vec<WordNote>) -> Vec<WordNote> {
    let mut out: Vec<WordNote> = Vec::new();
    for n in notes {
        let written: String = n.written.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
        let say: String = n.say.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
        if written.is_empty() || say.is_empty() || words_of(&written).is_empty() {
            continue;
        }
        out.retain(|o| fold_phrase(&o.written) != fold_phrase(&written));
        out.push(WordNote { written, say });
    }
    let skip = out.len().saturating_sub(MAX_NOTES);
    out.drain(..skip);
    out
}

/// A letter of a word: letters and digits, Arabic short vowels and
/// tatweel, and the apostrophe inside words like "don't".
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' | '\'' | '’')
}

/// Pieces of `text`: (piece, is it a word), in order, nothing lost.
fn pieces(text: &str) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for c in text.chars() {
        let w = word_char(c);
        match out.last_mut() {
            Some((s, kind)) if *kind == w => s.push(c),
            _ => out.push((c.to_string(), w)),
        }
    }
    out
}

fn words_of(text: &str) -> Vec<String> {
    pieces(text).into_iter().filter(|(_, w)| *w).map(|(s, _)| normalize(&s)).filter(|s| !s.is_empty()).collect()
}

fn fold_phrase(text: &str) -> String {
    words_of(text).join(" ")
}

/// Arabic letters that join the front of a word: and, with, for, so, like.
const PREFIXES: [char; 5] = ['و', 'ب', 'ل', 'ف', 'ك'];

fn is_arabic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
}

/// `text` with each noted word (or phrase) replaced by how it is said.
/// Matching ignores case, punctuation and Arabic short vowels; an Arabic
/// note also matches with "و", "ب", "ل", "ف" or "ك" in front ("وقصة").
/// Longer notes win over shorter ones.
pub fn apply(text: &str, notes: &[WordNote]) -> String {
    if notes.is_empty() {
        return text.to_owned();
    }
    let mut ordered: Vec<(Vec<String>, &WordNote)> = notes.iter().map(|n| (words_of(&n.written), n)).filter(|(w, _)| !w.is_empty()).collect();
    ordered.sort_by_key(|(w, _)| std::cmp::Reverse(w.len()));
    let ps = pieces(text);
    let word_at: Vec<usize> = ps.iter().enumerate().filter(|(_, (_, w))| *w).map(|(i, _)| i).collect();
    let folded: Vec<String> = word_at.iter().map(|&i| normalize(&ps[i].0)).collect();
    let mut out = String::with_capacity(text.len());
    let mut next = 0usize; // next piece to copy
    let mut k = 0usize; // index into word_at
    while k < word_at.len() {
        let mut hit = None;
        for (words, note) in &ordered {
            let n = words.len();
            if k + n > word_at.len() {
                continue;
            }
            let mut prefix = None;
            let mut suffix = None;
            let same = (0..n).all(|j| {
                let f = &folded[k + j];
                if *f == words[j] {
                    return true;
                }
                // An English "'s" on the last word stays after it.
                if j == n - 1 {
                    let raw = &ps[word_at[k + j]].0;
                    if let Some(s) = ["'s", "’s"].into_iter().find(|s| raw.strip_suffix(s).is_some_and(|r| normalize(r) == words[j])) {
                        suffix = Some(s);
                        return true;
                    }
                }
                // A joined Arabic letter on the first word only.
                if j == 0 && is_arabic(&note.written) {
                    if let Some(first) = f.chars().next().filter(|c| PREFIXES.contains(c)) {
                        if f[first.len_utf8()..] == words[0] {
                            prefix = Some(first);
                            return true;
                        }
                    }
                }
                false
            });
            if same {
                hit = Some((n, *note, prefix, suffix));
                break;
            }
        }
        match hit {
            Some((n, note, prefix, suffix)) => {
                let (first, last) = (word_at[k], word_at[k + n - 1]);
                for p in &ps[next..first] {
                    out.push_str(&p.0);
                }
                if let Some(c) = prefix {
                    out.push(c);
                }
                out.push_str(&note.say);
                out.push_str(suffix.unwrap_or(""));
                next = last + 1;
                k += n;
            }
            None => k += 1,
        }
    }
    for p in &ps[next..] {
        out.push_str(&p.0);
    }
    out
}

/// The notes' written words as a hint for the speech model, so it spells
/// them that way: "Qassa, Al Ain, ...". Empty without notes. At most about
/// 200 characters, since Whisper's prompt is short.
pub fn hint(notes: &[WordNote]) -> String {
    let mut out = String::new();
    for n in notes {
        let sep = if out.is_empty() {
            ""
        } else if is_arabic(&n.written) {
            "، "
        } else {
            ", "
        };
        if out.chars().count() + sep.chars().count() + n.written.chars().count() > 200 {
            break;
        }
        out.push_str(sep);
        out.push_str(&n.written);
    }
    out
}

/// Captions heard as the said form of a one-word note get the written
/// form: Whisper writes "قصة" where the person wants "Qassa". Punctuation
/// around the word is kept. Returns how many words changed.
pub fn respell(words: &mut [Word], notes: &[WordNote]) -> usize {
    let mut changed = 0;
    for w in words.iter_mut() {
        let ps = pieces(&w.text);
        let idx: Vec<usize> = ps.iter().enumerate().filter(|(_, (_, k))| *k).map(|(i, _)| i).collect();
        if idx.len() != 1 {
            continue;
        }
        let heard = normalize(&ps[idx[0]].0);
        let Some(note) = notes.iter().find(|n| words_of(&n.say) == [heard.clone()] && words_of(&n.written).len() == 1) else { continue };
        if ps[idx[0]].0 == note.written {
            continue;
        }
        let mut text = String::new();
        for (i, (p, _)) in ps.iter().enumerate() {
            text.push_str(if i == idx[0] { &note.written } else { p });
        }
        w.text = text;
        changed += 1;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::Time;

    fn note(w: &str, s: &str) -> WordNote {
        WordNote { written: w.into(), say: s.into() }
    }

    #[test]
    fn notes_are_tidied_and_the_later_one_wins() {
        let got = tidy(vec![note("  Qassa ", " قصّة "), note("", "x"), note("y", " "), note("qassa", "Gussa"), note("...", "dots"), note("Al   Ain", "العين")]);
        assert_eq!(got, vec![note("qassa", "Gussa"), note("Al Ain", "العين")]);
        let many: Vec<WordNote> = (0..250).map(|i| note(&format!("w{i}"), "x")).collect();
        let kept = tidy(many);
        assert_eq!(kept.len(), MAX_NOTES);
        assert_eq!(kept[0].written, "w50", "the newest are kept");
    }

    #[test]
    fn words_are_replaced_whole_ignoring_case_and_vowels() {
        let notes = vec![note("Qassa", "قصّة"), note("الكويت", "الكُوَيت")];
        assert_eq!(apply("Welcome to Qassa! Qassas no.", &notes), "Welcome to قصّة! Qassas no.");
        // An English "'s" stays after the new word.
        assert_eq!(apply("qassa's captions, Qassa’s too", &[note("Qassa", "Kassa")]), "Kassa's captions, Kassa’s too");
        assert_eq!(apply("أهلاً من الكُويت.", &notes), "أهلاً من الكُوَيت.");
        // A joined "and"/"in" stays in front.
        assert_eq!(apply("والكويت وبالكويت", &notes), "والكُوَيت وبالكويت");
        assert_eq!(apply("no notes here", &[]), "no notes here");
    }

    #[test]
    fn longer_phrases_win_and_punctuation_stays() {
        let notes = vec![note("Ain", "Ayn"), note("Al Ain", "العين")];
        assert_eq!(apply("From Al Ain, and Ain.", &notes), "From العين, and Ayn.");
        assert_eq!(apply("Al  Ain", &notes), "العين");
    }

    #[test]
    fn the_hint_lists_spellings_and_stays_short() {
        assert_eq!(hint(&[note("Qassa", "قصّة"), note("Al Ain", "x")]), "Qassa, Al Ain");
        assert_eq!(hint(&[note("قصّة", "قصّة"), note("دبي", "x")]), "قصّة، دبي");
        assert_eq!(hint(&[]), "");
        let long: Vec<WordNote> = (0..100).map(|i| note(&format!("Name{i}"), "x")).collect();
        assert!(hint(&long).chars().count() <= 200);
    }

    #[test]
    fn captions_take_the_written_spelling() {
        let mut words = vec![Word::new("أهلاً", Time::ZERO, Time(1)), Word::new("بقصة،", Time(1), Time(2)), Word::new("قصة،", Time(2), Time(3))];
        let n = respell(&mut words, &[note("Qassa", "قصّة")]);
        assert_eq!(n, 1);
        assert_eq!(words[2].text, "Qassa،");
        assert_eq!(words[1].text, "بقصة،", "only the whole word");
        // Already spelled right: nothing to do.
        assert_eq!(respell(&mut words, &[note("Qassa", "قصّة")]), 0);
    }
}
