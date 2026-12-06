//! Script-true captions: lines up the words Whisper heard with the script
//! the person read from the teleprompter, so the captions can use the
//! script's spelling and punctuation with the speech's timing, and so the
//! lines that were skipped or misread can be found and filmed again.
//!
//! The alignment is a word-level Needleman–Wunsch: every script word is
//! either paired with a heard word (the same word, a close one, or a
//! different one) or left out, and every heard word is either paired or
//! extra. Words are compared after folding away what Whisper and the script
//! disagree on without the word being different: case, punctuation, Arabic
//! short vowels (tashkeel) and tatweel, and the alef, ya, ta marbuta, hamza
//! seat and digit forms.

use qassa_timeline::{Time, Word};

/// One word of the script, with the line it is on.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptWord {
    /// As written, with its punctuation.
    pub text: String,
    /// Index into the script's lines (empty lines are not counted).
    pub line: usize,
    /// Folded for comparing.
    pub norm: String,
}

/// How one script word and one heard word were paired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    /// Script word `s` was heard as word `h`; `close` is how alike they are,
    /// 0 to 100 (100: the same word once folded).
    Said { s: usize, h: usize, close: u8 },
    /// Script word `s` was not said.
    Missed { s: usize },
    /// Heard word `h` is not in the script (an aside, a hesitation).
    Extra { h: usize },
}

/// How a script line went in the take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStatus {
    /// Read as written (or near enough).
    Good,
    /// Partly said, or said differently: worth filming again.
    Unclear,
    /// Not said at all.
    Skipped,
}

/// One script line and where it is in the take.
#[derive(Clone, Debug, PartialEq)]
pub struct LineReport {
    pub index: usize,
    pub text: String,
    pub status: LineStatus,
    /// Script words said as written or close to it, out of `words`.
    pub said: usize,
    pub words: usize,
    /// The stretch of the take (its own time) that holds this line: from
    /// half way after the line before to half way before the line after.
    /// For a skipped line both are the point it belongs at.
    pub from: Time,
    pub to: Time,
}

/// Words at least this alike (0 to 100) count as the script word said.
pub const CLOSE: u8 = 70;
/// Below this, a heard word paired with a script word keeps its own text in
/// the captions: it was a different word, and the captions say what was said.
pub const KEEP_HEARD_BELOW: u8 = 50;

/// Folds a word for comparing: lower case, letters and digits only, Arabic
/// tashkeel and tatweel removed, alef forms as bare alef, alef maqsura and
/// ya with hamza as ya, waw with hamza as waw, ta marbuta as ha, and
/// Arabic-Indic digits as 0 to 9.
pub fn normalize(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for c in word.chars() {
        let c = match c {
            // Tashkeel, the dagger alef, Quranic marks and tatweel carry no letter.
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06ED}' | '\u{0640}' => continue,
            'آ' | 'أ' | 'إ' | 'ٱ' => 'ا',
            'ى' | 'ئ' => 'ي',
            'ؤ' => 'و',
            'ة' => 'ه',
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            c => c,
        };
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        }
    }
    out
}

/// The script's words, line by line. Empty lines are skipped; a word that
/// is only punctuation (a lone "—" or "؟") sticks to the word before.
pub fn script_words(script: &str) -> (Vec<String>, Vec<ScriptWord>) {
    let mut lines = Vec::new();
    let mut words: Vec<ScriptWord> = Vec::new();
    for raw in script.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let index = lines.len();
        lines.push(line.to_owned());
        for w in line.split_whitespace() {
            let norm = normalize(w);
            match words.last_mut() {
                Some(last) if norm.is_empty() && last.line == index => {
                    last.text.push(' ');
                    last.text.push_str(w);
                }
                _ if norm.is_empty() => {}
                _ => words.push(ScriptWord { text: w.to_owned(), line: index, norm }),
            }
        }
    }
    (lines, words)
}

/// How alike two folded words are, 0 to 100, by edit distance.
pub fn closeness(a: &str, b: &str) -> u8 {
    if a == b {
        return 100;
    }
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    closeness_chars(&a, &b, &mut Vec::new(), &mut Vec::new())
}

/// [`closeness`] on words already split into letters, with the two rows
/// of work kept by the caller, so lining up long takes allocates nothing
/// per pair of words.
fn closeness_chars(a: &[char], b: &[char], prev: &mut Vec<usize>, row: &mut Vec<usize>) -> u8 {
    if a == b {
        return 100;
    }
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 100;
    }
    prev.clear();
    prev.extend(0..=b.len());
    row.clear();
    row.resize(b.len() + 1, 0);
    for i in 1..=a.len() {
        row[0] = i;
        for j in 1..=b.len() {
            let swap = prev[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            row[j] = swap.min(prev[j] + 1).min(row[j - 1] + 1);
        }
        std::mem::swap(prev, row);
    }
    let d = prev[b.len()];
    (100 - (d * 100 / longest).min(100)) as u8
}

const GAP: i32 = -2;

fn pair_score(close: u8) -> i32 {
    match close {
        100 => 4,
        c if c >= CLOSE => 2,
        c if c >= KEEP_HEARD_BELOW => -1,
        _ => -3,
    }
}

/// Lines up the script words with the heard words, in order.
pub fn align(script: &[ScriptWord], heard: &[Word]) -> Vec<Pair> {
    // Each word is folded and split into letters once, not once per pair.
    let heard_norm: Vec<Vec<char>> = heard.iter().map(|w| normalize(&w.text).chars().collect()).collect();
    let script_norm: Vec<Vec<char>> = script.iter().map(|w| w.norm.chars().collect()).collect();
    let (mut r1, mut r2) = (Vec::new(), Vec::new());
    let mut closeness = |i: usize, j: usize| closeness_chars(&script_norm[i], &heard_norm[j], &mut r1, &mut r2);
    let (n, m) = (script.len(), heard.len());
    let width = m + 1;
    // Scores row by row; the way back as 0 diagonal, 1 up (script missed), 2 left (extra).
    let mut back = vec![0u8; (n + 1) * width];
    let mut prev: Vec<i32> = (0..=m as i32).map(|j| j * GAP).collect();
    let mut row = vec![0i32; width];
    for i in 1..=n {
        row[0] = i as i32 * GAP;
        back[i * width] = 1;
        for j in 1..=m {
            let close = closeness(i - 1, j - 1);
            let diag = prev[j - 1] + pair_score(close);
            let up = prev[j] + GAP;
            let left = row[j - 1] + GAP;
            let (best, way) = if diag >= up && diag >= left {
                (diag, 0)
            } else if up >= left {
                (up, 1)
            } else {
                (left, 2)
            };
            row[j] = best;
            back[i * width + j] = way;
        }
        std::mem::swap(&mut prev, &mut row);
    }
    for j in 1..=m {
        back[j] = 2;
    }
    let mut out = Vec::with_capacity(n + m);
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        match back[i * width + j] {
            0 if i > 0 && j > 0 => {
                let close = closeness(i - 1, j - 1);
                // A pairing this poor is better read as a missed word and an extra one.
                if close < KEEP_HEARD_BELOW && pair_score(close) < 2 * GAP {
                    out.push(Pair::Extra { h: j - 1 });
                    out.push(Pair::Missed { s: i - 1 });
                } else {
                    out.push(Pair::Said { s: i - 1, h: j - 1, close });
                }
                i -= 1;
                j -= 1;
            }
            1 if i > 0 => {
                out.push(Pair::Missed { s: i - 1 });
                i -= 1;
            }
            _ => {
                out.push(Pair::Extra { h: j - 1 });
                j -= 1;
            }
        }
    }
    out.reverse();
    out
}

/// The captions in the script's words: each script word said takes the
/// heard word's time; heard words not in the script, or clearly different
/// from the script word they stand for, stay as heard. Missed script words
/// are left out (they have no time).
pub fn script_true_words(script: &[ScriptWord], heard: &[Word], pairs: &[Pair]) -> Vec<Word> {
    let mut out = Vec::with_capacity(heard.len());
    for p in pairs {
        match *p {
            Pair::Said { s, h, close } => {
                let w = &heard[h];
                let text = if close >= KEEP_HEARD_BELOW { script[s].text.clone() } else { w.text.trim().to_owned() };
                out.push(Word::new(text, w.start, w.end));
            }
            Pair::Extra { h } => {
                let w = &heard[h];
                out.push(Word::new(w.text.trim(), w.start, w.end));
            }
            Pair::Missed { .. } => {}
        }
    }
    out
}

/// How each line went, and where it sits in the take (`length` long).
pub fn line_reports(lines: &[String], script: &[ScriptWord], heard: &[Word], pairs: &[Pair], length: Time) -> Vec<LineReport> {
    let mut said = vec![0usize; lines.len()];
    let mut total = vec![0usize; lines.len()];
    // The first and last heard word of each line.
    let mut span: Vec<Option<(Time, Time)>> = vec![None; lines.len()];
    for w in script {
        total[w.line] += 1;
    }
    for p in pairs {
        if let Pair::Said { s, h, close } = *p {
            let line = script[s].line;
            if close >= CLOSE {
                said[line] += 1;
            }
            let (a, b) = (heard[h].start, heard[h].end);
            span[line] = Some(match span[line] {
                Some((from, to)) => (from.min(a), to.max(b)),
                None => (a, b),
            });
        }
    }
    let end_of_take = length.max(heard.last().map_or(Time::ZERO, |w| w.end));
    let mut out = Vec::with_capacity(lines.len());
    for (i, text) in lines.iter().enumerate() {
        let before = span[..i].iter().rev().find_map(|s| s.map(|(_, to)| to));
        let after = span[i + 1..].iter().find_map(|s| s.map(|(from, _)| from));
        let mid = |a: Time, b: Time| Time(a.0 + (b.0 - a.0).max(0) / 2);
        let (from, to) = match span[i] {
            Some((a, b)) => (before.map_or(Time::ZERO, |p| mid(p, a)), after.map_or(end_of_take, |n| mid(b, n))),
            None => {
                let at = match (before, after) {
                    (Some(p), Some(n)) => mid(p, n),
                    // The last line: straight after the line before it.
                    (Some(p), None) => p,
                    // The first line: just before the line after it.
                    (None, Some(n)) => Time((n.0 - Time::from_seconds(0.15).0).max(0)),
                    (None, None) => Time::ZERO,
                };
                (at, at)
            }
        };
        let words = total[i];
        let status = if span[i].is_none() {
            LineStatus::Skipped
        } else if said[i] * 100 >= words * 75 {
            LineStatus::Good
        } else {
            LineStatus::Unclear
        };
        out.push(LineReport { index: i, text: text.clone(), status, said: said[i], words, from, to });
    }
    out
}

/// Where each line is in a new take of just those lines, `length` long:
/// from the alignment when every line was heard, else shared out by how
/// many words each line has (after any quiet start).
pub fn split_take(lines: &[String], heard: &[Word], length: Time) -> Vec<(Time, Time)> {
    if lines.is_empty() {
        return Vec::new();
    }
    let script = lines.join("\n");
    let (lines, words) = script_words(&script);
    let pairs = align(&words, heard);
    let reports = line_reports(&lines, &words, heard, &pairs, length);
    let lead = Time::from_seconds(0.15);
    let tail = Time::from_seconds(0.25);
    if reports.iter().all(|r| r.status != LineStatus::Skipped) {
        let n = reports.len();
        return reports
            .iter()
            .enumerate()
            .map(|(i, r)| {
                // The take's first and last lines keep a little air, not all of it.
                let first_word = heard.iter().find(|w| w.end > r.from).map_or(r.from, |w| w.start);
                let from = if i == 0 { Time((first_word.0 - lead.0).max(0)) } else { r.from };
                let last_word = heard.iter().rev().find(|w| w.start < r.to).map_or(r.to, |w| w.end);
                let to = if i + 1 == n { Time((last_word.0 + tail.0).min(length.0.max(last_word.0))) } else { r.to };
                (from, to.max(from))
            })
            .collect();
    }
    let start = heard.first().map_or(Time::ZERO, |w| Time((w.start.0 - lead.0).max(0))).min(length);
    let counts: Vec<i64> = lines.iter().map(|l| l.split_whitespace().count().max(1) as i64).collect();
    let all: i64 = counts.iter().sum();
    let room = (length.0 - start.0).max(0);
    let mut at = start.0;
    let mut out = Vec::with_capacity(lines.len());
    let mut done = 0i64;
    for c in counts {
        done += c;
        let end = start.0 + room * done / all;
        out.push((Time(at), Time(end)));
        at = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str) -> Vec<Word> {
        text.split_whitespace().enumerate().map(|(i, w)| Word::new(w, Time::from_seconds(i as f64 * 0.5), Time::from_seconds(i as f64 * 0.5 + 0.4))).collect()
    }

    fn run(script: &str, said: &str) -> (Vec<Word>, Vec<LineReport>) {
        let (lines, words) = script_words(script);
        let h = heard(said);
        let pairs = align(&words, &h);
        let length = h.last().map_or(Time::ZERO, |w| w.end);
        (script_true_words(&words, &h, &pairs), line_reports(&lines, &words, &h, &pairs, length))
    }

    fn texts(words: &[Word]) -> Vec<&str> {
        words.iter().map(|w| w.text.as_str()).collect()
    }

    #[test]
    fn arabic_is_folded_without_tashkeel_and_with_one_alef_ya_and_ta_marbuta() {
        assert_eq!(normalize("مَدْرَسَةٌ"), normalize("مدرسه"));
        assert_eq!(normalize("أحمد"), "احمد");
        assert_eq!(normalize("إلى"), "الي");
        assert_eq!(normalize("آمنة"), "امنه");
        assert_eq!(normalize("مسؤول"), "مسوول");
        assert_eq!(normalize("شـــكرًا،"), "شكرا");
        assert_eq!(normalize("٢٠٢٦"), "2026");
        assert_eq!(normalize("Hello,"), "hello");
        assert_eq!(normalize("—"), "");
    }

    #[test]
    fn closeness_is_by_edit_distance() {
        assert_eq!(closeness("hello", "hello"), 100);
        assert_eq!(closeness("hello", "hallo"), 80);
        assert!(closeness("cat", "dog") < KEEP_HEARD_BELOW);
        assert_eq!(closeness("", ""), 100);
        // The letters-and-rows form gives the same answer, rows reused or not.
        let (mut p, mut r) = (Vec::new(), Vec::new());
        for (a, b) in [("hello", "hallo"), ("cat", "dog"), ("", "abc"), ("مرحبا", "مرحبه"), ("same", "same"), ("kitten", "sitting")] {
            let (ca, cb): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
            assert_eq!(closeness_chars(&ca, &cb, &mut p, &mut r), closeness(a, b), "{a} / {b}");
        }
    }

    #[test]
    fn script_lines_keep_punctuation_and_skip_empty_lines() {
        let (lines, words) = script_words("Hello there, friend!\n\n  Second line — here.\n");
        assert_eq!(lines, vec!["Hello there, friend!", "Second line — here."]);
        let t: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(t, vec!["Hello", "there,", "friend!", "Second", "line —", "here."]);
        assert_eq!(words[3].line, 1);
    }

    #[test]
    fn captions_take_the_scripts_spelling_with_the_speech_timing() {
        let (words, lines) = run("Hello there, friend!\nThis is Qassa.", "hello there friend this is qasa");
        assert_eq!(texts(&words), vec!["Hello", "there,", "friend!", "This", "is", "Qassa."]);
        assert_eq!(words[2].start, Time::from_seconds(1.0));
        assert!(lines.iter().all(|l| l.status == LineStatus::Good), "{lines:?}");
    }

    #[test]
    fn arabic_captions_use_the_scripts_spelling_and_punctuation() {
        let script = "السَّلامُ عليكم، أهلاً بكم!\nاليومَ نتعلّم شيئًا جديدًا.";
        let (words, lines) = run(script, "السلام عليكم اهلا بكم اليوم نتعلم شيئا جديدا");
        assert_eq!(texts(&words), vec!["السَّلامُ", "عليكم،", "أهلاً", "بكم!", "اليومَ", "نتعلّم", "شيئًا", "جديدًا."]);
        assert!(lines.iter().all(|l| l.status == LineStatus::Good));
    }

    #[test]
    fn a_skipped_line_is_found_and_placed_between_its_neighbours() {
        let script = "First line is here.\nSecond line got skipped entirely.\nThird line is the end.";
        let (words, lines) = run(script, "first line is here third line is the end");
        assert_eq!(lines[1].status, LineStatus::Skipped);
        assert_eq!(lines[0].status, LineStatus::Good);
        assert_eq!(lines[2].status, LineStatus::Good);
        assert_eq!(lines[1].from, lines[1].to);
        // Half way between "here" (ends 1.9 s) and "third" (starts 2.0 s).
        assert_eq!(lines[1].from, Time::from_seconds(1.95));
        assert_eq!(lines[0].to, lines[1].from);
        assert_eq!(lines[2].from, lines[1].from);
        assert_eq!(texts(&words), vec!["First", "line", "is", "here.", "Third", "line", "is", "the", "end."]);
    }

    #[test]
    fn a_badly_read_arabic_line_is_unclear_and_asides_are_kept() {
        let script = "مرحبا بكم في قناتي.\nسأشرح لكم ثلاث طرق سهلة للتصوير.\nلا تنسوا الاشتراك.";
        let said = "مرحبا بكم في قناتي امم سوف أقول لكم شي ثاني لا تنسوا الاشتراك";
        let (words, lines) = run(script, said);
        assert_eq!(lines[0].status, LineStatus::Good);
        assert_eq!(lines[1].status, LineStatus::Unclear, "{:?}", lines[1]);
        assert_eq!(lines[2].status, LineStatus::Good);
        assert!(texts(&words).contains(&"امم"), "{:?}", texts(&words));
        assert_eq!(*texts(&words).last().unwrap(), "الاشتراك.");
        // The unclear line's stretch is inside the take, after line one.
        assert!(lines[1].from >= lines[0].to && lines[1].to > lines[1].from);
    }

    #[test]
    fn a_different_word_keeps_what_was_said() {
        let (words, _) = run("I love green apples.", "I love red apples");
        assert_eq!(texts(&words), vec!["I", "love", "red", "apples."]);
    }

    #[test]
    fn nothing_heard_means_every_line_skipped() {
        let (words, lines) = run("One.\nTwo.", "");
        assert!(words.is_empty());
        assert!(lines.iter().all(|l| l.status == LineStatus::Skipped && l.from == Time::ZERO));
    }

    #[test]
    fn applying_twice_changes_nothing_more() {
        let script = "Hello there, friend!\nI love green apples.";
        let (lines, sw) = script_words(script);
        let h = heard("hello there friend I like red pears");
        let once = script_true_words(&sw, &h, &align(&sw, &h));
        let twice = script_true_words(&sw, &once, &align(&sw, &once));
        assert_eq!(once, twice);
        let again = line_reports(&lines, &sw, &once, &align(&sw, &once), Time::from_seconds(4.0));
        assert_eq!(again[1].status, LineStatus::Unclear, "a misread line is still found after the words were applied");
    }

    #[test]
    fn a_retake_of_two_lines_is_split_where_the_second_starts() {
        let lines = vec!["Second line got skipped.".to_owned(), "مرحبا بكم.".to_owned()];
        let h = heard("second line got skipped مرحبا بكم");
        let parts = split_take(&lines, &h, Time::from_seconds(3.5));
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].0, Time::ZERO);
        // "skipped" ends at 1.9 s, "مرحبا" starts at 2.0 s.
        assert_eq!(parts[0].1, Time::from_seconds(1.95));
        assert_eq!(parts[1].0, parts[0].1);
        assert_eq!(parts[1].1, Time::from_seconds(2.9 + 0.25));
    }

    #[test]
    fn a_retake_not_understood_is_shared_out_by_words() {
        let lines = vec!["one two three".to_owned(), "four".to_owned()];
        let h = vec![Word::new("zzz", Time::from_seconds(1.0), Time::from_seconds(1.2))];
        let parts = split_take(&lines, &h, Time::from_seconds(5.0));
        let start = Time::from_seconds(0.85);
        assert_eq!(parts[0].0, start);
        assert_eq!(parts[1].1, Time::from_seconds(5.0));
        assert_eq!(parts[0].1, Time(start.0 + (Time::from_seconds(5.0).0 - start.0) * 3 / 4));
    }
}
