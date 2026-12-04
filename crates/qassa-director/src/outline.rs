//! The story outline: a talking video split into a few parts, each named by
//! its opening words, so a long video can be read and reordered like a
//! document (the chapter views of LAVE and AVscript). Simple rules, instant
//! and offline: parts end at sentence ends, preferring the longest pauses.

use crate::moments::Sentence;
use qassa_timeline::Time;
use serde::Serialize;

/// One part of the video. Parts touch: each starts where the last ended, so
/// moving one never leaves a gap or cuts a word.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub start: Time,
    pub end: Time,
    /// The opening words of the part.
    pub title: String,
    pub words: usize,
}

/// Splits sentences into parts. `end` is where the video ends.
pub fn outline(s: &[Sentence], end: Time) -> Vec<Part> {
    if s.is_empty() {
        return Vec::new();
    }
    let total = (s.last().unwrap().end - s[0].start).as_seconds();
    // About six parts, each 15 to 60 seconds; short videos get one or two.
    let target = (total / 6.0).clamp(15.0, 60.0);
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut a = 0;
    while a < s.len() {
        let mut b = a;
        let mut best: Option<(usize, f64)> = None;
        while b + 1 < s.len() {
            let len = (s[b].end - s[a].start).as_seconds();
            if len >= target * 0.6 {
                // A candidate break after sentence b; the longer the pause the better.
                let gap = (s[b + 1].start - s[b].end).as_seconds();
                let clean = if s[b].ends_cleanly() { 0.3 } else { 0.0 };
                let worth = gap + clean;
                if best.map_or(true, |(_, w)| worth > w) {
                    best = Some((b, worth));
                }
                if len >= target * 1.4 || (gap >= 0.6 && s[b].ends_cleanly()) {
                    break;
                }
            }
            b += 1;
        }
        let stop = if b + 1 >= s.len() { s.len() - 1 } else { best.map(|(i, _)| i).unwrap_or(b) };
        groups.push((a, stop));
        a = stop + 1;
    }
    // A last part much shorter than the rest joins the one before.
    if groups.len() >= 2 {
        let (la, lb) = groups[groups.len() - 1];
        if (s[lb].end - s[la].start).as_seconds() < target * 0.3 {
            groups.pop();
            groups.last_mut().unwrap().1 = lb;
        }
    }
    let mut parts: Vec<Part> = Vec::new();
    for (i, &(a, b)) in groups.iter().enumerate() {
        // Boundaries sit in the middle of the pause between parts.
        let start = if i == 0 { Time::ZERO } else { parts[i - 1].end };
        let stop = match groups.get(i + 1) {
            Some(&(na, _)) => Time((s[b].end.0 + s[na].start.0) / 2),
            None => end.max(s[b].end),
        };
        parts.push(Part { start, end: stop, title: opening(&s[a].text), words: s[a..=b].iter().map(|x| x.words).sum() });
    }
    parts
}

/// The first few words, as a title.
fn opening(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= 7 {
        return text.trim().trim_end_matches(['.', ',', '،']).to_owned();
    }
    format!("{}…", words[..6].join(" ").trim_end_matches([',', '،', '.', ';', ':']))
}
