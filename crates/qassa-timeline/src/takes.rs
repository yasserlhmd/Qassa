//! Bad takes: when someone says a line, stops, and says it again, the last
//! try is usually the good one. Two shapes are found from the words alone:
//!
//! - a **retake**: a phrase (between pauses or sentence ends) that the next
//!   phrase or the one after says again, mostly the same words, or that the
//!   next phrase starts the same way and then goes further (a false start);
//! - a **stumble**: two to six words said twice in a row ("I went to the, I
//!   went to the shop").
//!
//! The earlier try is cut, from its first word up to the start of the try
//! that is kept. Nothing here guesses at meaning, so it is labelled as rules.
use crate::captions::Word;
use crate::cuts::{is_filler, squeeze};
use crate::time::{Time, TICKS_PER_SECOND};

/// A pause this long starts a new phrase.
const PHRASE_GAP: Time = Time(TICKS_PER_SECOND / 2);
/// The kept try must start within this long of the dropped one.
const MAX_SPAN: Time = Time(TICKS_PER_SECOND * 25);

#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    /// Source range to cut.
    pub cut: (Time, Time),
    /// Word numbers [first, last] of the dropped try and of the kept one.
    pub dropped: (usize, usize),
    pub kept: (usize, usize),
}

/// Words of one phrase, by number, with their compare form (fillers left out).
struct Phrase {
    first: usize,
    last: usize,
    norm: Vec<String>,
    /// Ends with a full stop or question mark: a finished thought.
    done: bool,
}

fn ends_sentence(text: &str) -> bool {
    let t = text.trim_end();
    t.ends_with(['.', '?', '!', '؟', '…']) || t.ends_with("...")
}

fn phrases(words: &[Word]) -> Vec<Phrase> {
    let mut out: Vec<Phrase> = Vec::new();
    let mut start = 0;
    for i in 0..words.len() {
        let gap = words.get(i + 1).map(|n| n.start - words[i].end);
        let breaks = gap.is_none_or(|g| g >= PHRASE_GAP) || ends_sentence(&words[i].text) || words[i].text.trim_end().ends_with(['—', '-', ',', '،']);
        if breaks {
            let norm: Vec<String> = (start..=i).map(|k| squeeze(&words[k].text)).filter(|w| !w.is_empty() && !is_filler(w)).collect();
            out.push(Phrase { first: start, last: i, norm, done: ends_sentence(&words[i].text) });
            start = i + 1;
        }
    }
    out
}

/// Length of the longest common subsequence of two word lists.
fn lcs(a: &[String], b: &[String]) -> usize {
    let mut prev = vec![0usize; b.len() + 1];
    for x in a {
        let mut cur = vec![0usize; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            cur[j + 1] = if x == y { prev[j] + 1 } else { prev[j + 1].max(cur[j]) };
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Is `later` another try at `earlier`? A finished sentence only counts when
/// it is said again almost word for word; an unfinished phrase also counts
/// when the next one starts the same way (a false start) or mostly repeats it.
fn retried(earlier: &Phrase, later: &Phrase) -> bool {
    let (a, b) = (&earlier.norm, &later.norm);
    let n = a.len();
    if n < 2 || b.len() < 2 {
        return false;
    }
    let common = lcs(a, b);
    if earlier.done {
        return n >= 3 && common * 10 >= n * 9 && b.len() <= n + 2;
    }
    let head = &b[..b.len().min(n)];
    let false_start = a[0] == b[0] && lcs(a, head) * 10 >= n * 8;
    false_start || (n >= 4 && common * 10 >= n * 7 && b.len() * 2 >= n)
}

/// The bad takes in one transcript, earliest first, not overlapping.
pub fn find_takes(words: &[Word]) -> Vec<Take> {
    let ps = phrases(words);
    let mut out: Vec<Take> = Vec::new();
    let mut i = 0;
    while i < ps.len() {
        let mut found = None;
        for j in (i + 1)..(i + 3).min(ps.len()) {
            if words[ps[j].first].start - words[ps[i].first].start > MAX_SPAN {
                break;
            }
            if retried(&ps[i], &ps[j]) {
                found = Some(j);
                break;
            }
        }
        if let Some(j) = found {
            out.push(Take {
                cut: (words[ps[i].first].start, words[ps[j].first].start),
                dropped: (ps[i].first, ps[j - 1].last),
                kept: (ps[j].first, ps[j].last),
            });
            i = j;
            continue;
        }
        i += 1;
    }
    // Stumbles inside what is left.
    let norm: Vec<String> = words.iter().map(|w| squeeze(&w.text)).collect();
    let inside_take = |k: usize| out.iter().any(|t| k >= t.dropped.0 && k <= t.dropped.1);
    let mut stumbles = Vec::new();
    let mut k = 0;
    while k < words.len() {
        let mut hit = None;
        for n in (2..=6).rev() {
            if k + 2 * n > words.len() {
                continue;
            }
            let same = (0..n).all(|m| !norm[k + m].is_empty() && norm[k + m] == norm[k + n + m]);
            let close = words[k + n].start - words[k + n - 1].end < Time(TICKS_PER_SECOND * 2);
            if same && close && !inside_take(k) {
                hit = Some(n);
                break;
            }
        }
        match hit {
            Some(n) => {
                stumbles.push(Take { cut: (words[k].start, words[k + n].start), dropped: (k, k + n - 1), kept: (k + n, k + 2 * n - 1) });
                k += n;
            }
            None => k += 1,
        }
    }
    out.extend(stumbles);
    out.sort_by_key(|t| t.cut.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words a third of a second apart; "|" makes a one-second pause.
    fn say(text: &str) -> Vec<Word> {
        let mut t = 0.0;
        let mut out = Vec::new();
        for w in text.split_whitespace() {
            if w == "|" {
                t += 1.0;
                continue;
            }
            out.push(Word::new(w, Time::from_seconds(t), Time::from_seconds(t + 0.25)));
            t += 0.33;
        }
        out
    }

    fn dropped(words: &[Word]) -> Vec<String> {
        find_takes(words).iter().map(|t| (t.dropped.0..=t.dropped.1).map(|i| words[i].text.as_str()).collect::<Vec<_>>().join(" ")).collect()
    }

    #[test]
    fn keeps_the_last_try_of_a_repeated_line() {
        let w = say("Welcome back to my channel today we | um welcome back to my channel today we are cooking rice | It is easy.");
        assert_eq!(dropped(&w), vec!["Welcome back to my channel today we"]);
    }

    #[test]
    fn a_false_start_and_a_stumble() {
        let w = say("So the best way | So the best way to start is slowly. | I went to the I went to the shop.");
        assert_eq!(dropped(&w), vec!["So the best way", "I went to the"]);
    }

    #[test]
    fn arabic_retake() {
        let w = say("السلام عليكم اليوم راح نتكلم | السلام عليكم، اليوم راح نتكلم عن القهوة");
        assert_eq!(dropped(&w), vec!["السلام عليكم اليوم راح نتكلم"]);
    }

    #[test]
    fn different_lines_and_emphasis_are_left_alone() {
        let w = say("This is the first point. | This is the second point and it matters. | very very good");
        // "This is" alone starts both, but the rest differs.
        assert!(dropped(&w).is_empty(), "{:?}", dropped(&w));
    }
}
