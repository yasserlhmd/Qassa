//! Translating captions: what was said, sentence by sentence, into another
//! language, timed like the sentence it came from.
//!
//! The model gets numbered sentences and must answer with exactly as many
//! lines (a grammar holds it to that), so each translation lands on the
//! time of its sentence. The translated words are spread over that time by
//! their length, so captions page and animate the same way as spoken ones.

use crate::llm::{language_name, ThinkError, Thinker};
use crate::moments::{sentences, Sentence};
use qassa_timeline::{Id, Time, TimedWord, Transcript, Word};
use serde::Deserialize;

/// Sentences per request: small enough that a short answer fits the
/// model's output budget, large enough to give it context.
const BATCH_SENTENCES: usize = 12;
const BATCH_WORDS: usize = 160;

/// Languages offered for translation, as (ISO 639-1 code, English name).
pub const LANGUAGES: &[&str] = &["en", "ar", "fr", "es", "de", "tr", "ur", "fa", "id", "hi"];

/// The sentences of one transcript, in the asset's own time.
pub fn transcript_sentences(asset: &Id, tr: &Transcript) -> Vec<Sentence> {
    let words: Vec<TimedWord> =
        tr.words.iter().enumerate().map(|(index, w)| TimedWord { text: w.text.clone(), start: w.start, end: w.end, asset: asset.clone(), index }).collect();
    sentences(&words)
}

/// The (system, user) messages asking for `lines` in `to`.
pub fn messages(lines: &[String], from: &str, to: &str) -> (String, String) {
    let system = format!(
        "You translate video captions from {} into {}. Keep the meaning, tone and any names; write how people speak, short and natural. \
         Translate each numbered line on its own and keep the same numbering. \
         Answer with JSON only: {{\"lines\": [\"translation of line 1\", ...]}} with exactly {} lines.",
        language_name(from),
        language_name(to),
        lines.len()
    );
    let mut user = String::new();
    for (i, l) in lines.iter().enumerate() {
        user.push_str(&format!("{} {}\n", i + 1, l));
    }
    (system, user)
}

/// The same request in the built-in model's chat format, without thinking.
pub fn prompt(lines: &[String], from: &str, to: &str) -> String {
    let (system, user) = messages(lines, from, to);
    format!("<|im_start|>system\n{system}<|im_end|>\n<|im_start|>user\n{user} /no_think<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n")
}

/// GBNF grammar: `{"lines": [..]}` with exactly `n` non-empty strings.
pub fn grammar(n: usize) -> String {
    let more = n.saturating_sub(1);
    format!(
        r#"root ::= "{{" ws "\"lines\":" ws "[" ws str ( "," ws str ){{{more}}} ws "]" ws "}}"
str ::= "\"" char{{1,400}} "\""
char ::= [^"\\\x00-\x1F] | "\\" ["\\/nt]
ws ::= [ \n]{{0,3}}
"#
    )
}

/// Reads the answer: exactly `n` lines, else nothing.
pub fn parse_lines(text: &str, n: usize) -> Option<Vec<String>> {
    #[derive(Deserialize)]
    struct Reply {
        lines: Vec<String>,
    }
    let json = match (text.find('{'), text.rfind('}')) {
        (Some(a), Some(b)) if b > a => &text[a..=b],
        _ => return None,
    };
    let reply: Reply = serde_json::from_str(json).ok()?;
    let lines: Vec<String> = reply.lines.into_iter().map(|l| l.trim().to_owned()).collect();
    (lines.len() == n).then_some(lines)
}

/// Words of `text` spread over `start..end`, each taking time by its length.
pub fn spread(text: &str, start: Time, end: Time) -> Vec<Word> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let weight = |w: &str| w.chars().count() as i64 + 2;
    let total: i64 = words.iter().map(|w| weight(w)).sum();
    if words.is_empty() || end <= start {
        return Vec::new();
    }
    let span = (end - start).0;
    let mut at = 0i64;
    words
        .iter()
        .map(|w| {
            let a = start.0 + span * at / total;
            at += weight(w);
            let b = start.0 + span * at / total;
            Word::new(*w, Time(a), Time(b))
        })
        .collect()
}

/// Batches of sentence indices sent together.
fn batches(all: &[Sentence]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let (mut start, mut words) = (0, 0);
    for (i, s) in all.iter().enumerate() {
        if i > start && (i - start >= BATCH_SENTENCES || words + s.words > BATCH_WORDS) {
            out.push(start..i);
            start = i;
            words = 0;
        }
        words += s.words;
    }
    if start < all.len() {
        out.push(start..all.len());
    }
    out
}

/// Translates one transcript into `to`. `ask` turns a batch of lines into
/// as many translated lines; `progress` gets 0..1 and returns false to stop.
pub fn translate_transcript(
    asset: &Id,
    tr: &Transcript,
    to: &str,
    ask: &mut dyn FnMut(&[String]) -> Result<Vec<String>, ThinkError>,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Transcript, ThinkError> {
    let all = transcript_sentences(asset, tr);
    let mut words = Vec::new();
    let groups = batches(&all);
    for (k, range) in groups.iter().enumerate() {
        if !progress(k as f32 / groups.len().max(1) as f32) {
            return Err(ThinkError::Cancelled);
        }
        let part = &all[range.clone()];
        let lines: Vec<String> = part.iter().map(|s| s.text.clone()).collect();
        let out = ask(&lines)?;
        for (s, t) in part.iter().zip(out) {
            // The translation stays up as long as the sentence, but not
            // across the start of the next one.
            words.extend(spread(&t, s.start, s.end.max(s.start + Time(1))));
        }
    }
    progress(1.0);
    Ok(Transcript { language: to.to_owned(), words })
}

impl Thinker {
    /// Translates lines from `from` into `to`, one answer line per line.
    /// The model is asked again once if it miscounts; after that the lines
    /// it could not do keep their original words.
    pub fn translate(&self, lines: &[String], from: &str, to: &str, progress: &mut dyn FnMut(f32) -> bool) -> Result<Vec<String>, ThinkError> {
        for _ in 0..2 {
            let text = match self.service() {
                Some(r) => {
                    let (system, user) = messages(lines, from, to);
                    r.ask(&system, &user, 2000)?
                }
                None => self.run_tokens(&prompt(lines, from, to), &grammar(lines.len()), 2400, progress)?,
            };
            if let Some(out) = parse_lines(&text, lines.len()) {
                return Ok(out);
            }
        }
        Ok(lines.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: f64) -> Time {
        Time::from_seconds(t)
    }

    #[test]
    fn translations_take_the_time_of_their_sentence() {
        let tr = Transcript {
            language: "en".into(),
            words: vec![
                Word::new("Hello", s(0.0), s(0.4)),
                Word::new("everyone.", s(0.5), s(1.0)),
                Word::new("Today", s(2.0), s(2.4)),
                Word::new("we", s(2.4), s(2.6)),
                Word::new("cook.", s(2.6), s(3.0)),
            ],
        };
        let mut asked = Vec::new();
        let out = translate_transcript(
            &"a".into(),
            &tr,
            "ar",
            &mut |lines| {
                asked.extend(lines.iter().cloned());
                Ok(vec!["مرحبا بالجميع.".into(), "اليوم نطبخ.".into()])
            },
            &mut |_| true,
        )
        .unwrap();
        assert_eq!(asked, vec!["Hello everyone.", "Today we cook."]);
        assert_eq!(out.language, "ar");
        let text: Vec<&str> = out.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(text, vec!["مرحبا", "بالجميع.", "اليوم", "نطبخ."]);
        assert_eq!(out.words[0].start, s(0.0));
        assert_eq!(out.words[1].end, s(1.0));
        assert_eq!(out.words[2].start, s(2.0));
        assert_eq!(out.words[3].end, s(3.0));
        out.validate().unwrap();
    }

    #[test]
    fn answers_must_have_one_line_per_line() {
        assert_eq!(parse_lines(r#"{"lines": ["a", "b"]}"#, 2), Some(vec!["a".into(), "b".into()]));
        assert_eq!(parse_lines(r#"{"lines": ["a"]}"#, 2), None);
        assert_eq!(parse_lines("no", 1), None);
        assert!(grammar(3).contains("{2}"));
        let (system, user) = messages(&["Hi.".into(), "Bye.".into()], "en", "ar");
        assert!(system.contains("English") && system.contains("Arabic") && system.contains("exactly 2"));
        assert_eq!(user, "1 Hi.\n2 Bye.\n");
    }

    #[test]
    fn long_talks_go_in_batches_and_can_be_stopped() {
        let words: Vec<Word> = (0..60).map(|i| Word::new(format!("w{i}."), s(i as f64), s(i as f64 + 0.5))).collect();
        let tr = Transcript { language: "en".into(), words };
        let mut calls = 0;
        let out = translate_transcript(
            &"a".into(),
            &tr,
            "fr",
            &mut |l| {
                calls += 1;
                Ok(l.to_vec())
            },
            &mut |_| true,
        )
        .unwrap();
        assert_eq!(calls, 5);
        assert_eq!(out.words.len(), 60);
        let stopped = translate_transcript(&"a".into(), &tr, "fr", &mut |l| Ok(l.to_vec()), &mut |p| p < 0.5);
        assert!(matches!(stopped, Err(ThinkError::Cancelled)));
    }
}
