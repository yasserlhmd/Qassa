//! Cutting by content: pauses, filler words, and words deleted from the
//! transcript all become ranges of source time that are taken out of every
//! clip that shows them, closing the gaps.

use crate::captions::{Transcript, Word};
use crate::model::Id;
use crate::time::{Time, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};

/// Why something is being cut; only changes the undo label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CutReason {
    Pauses,
    Fillers,
    Words,
    Takes,
}

/// Source ranges to take out of one asset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetCuts {
    pub asset: Id,
    pub ranges: Vec<(Time, Time)>,
}

const fn ms(n: i64) -> Time {
    Time(n * (TICKS_PER_SECOND / 1000))
}

/// Pieces of a clip shorter than this are dropped rather than kept as a flash.
pub const MIN_PIECE: Time = ms(60);

/// Sorts ranges and joins the ones that touch or overlap.
pub fn merge_ranges(mut ranges: Vec<(Time, Time)>) -> Vec<(Time, Time)> {
    ranges.retain(|(a, b)| b > a);
    ranges.sort();
    let mut out: Vec<(Time, Time)> = Vec::new();
    for (a, b) in ranges {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// What is left of `[from, to)` after taking out `cuts` (merged), without
/// pieces shorter than [`MIN_PIECE`].
pub fn keep_after_cuts(from: Time, to: Time, cuts: &[(Time, Time)]) -> Vec<(Time, Time)> {
    let mut keep = Vec::new();
    let mut pos = from;
    for &(a, b) in cuts {
        if b <= pos || a >= to {
            continue;
        }
        if a > pos {
            keep.push((pos, a.min(to)));
        }
        pos = pos.max(b);
    }
    if pos < to {
        keep.push((pos, to));
    }
    keep.retain(|(a, b)| *b - *a >= MIN_PIECE);
    keep
}

/// Silences between words longer than `min_gap`, keeping `pad` of breathing
/// room on each side. Includes silence before the first word, and after the
/// last when the media's `duration` is known.
pub fn find_pauses(words: &[Word], duration: Option<Time>, min_gap: Time, pad: Time) -> Vec<(Time, Time)> {
    let mut out = Vec::new();
    let Some(first) = words.first() else { return out };
    // Lead-in: keep only `pad` before the first word.
    if first.start - Time::ZERO > min_gap {
        out.push((Time::ZERO, first.start - pad));
    }
    for pair in words.windows(2) {
        let (a, b) = (pair[0].end, pair[1].start);
        if b - a > min_gap && b - pad > a + pad {
            out.push((a + pad, b - pad));
        }
    }
    if let (Some(d), Some(last)) = (duration, words.last()) {
        if d - last.end > min_gap {
            out.push((last.end + pad, d));
        }
    }
    out
}

/// Normalises a word for comparison: lower case, no punctuation, no Arabic
/// diacritics or tatweel, and repeated letters squeezed ("ummm" → "um").
pub(crate) fn squeeze(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        let skip = c.is_ascii_punctuation() || matches!(c, '،' | '؟' | '؛' | '…' | '«' | '»' | '\u{0640}') || ('\u{064B}'..='\u{065F}').contains(&c); // harakat
        if skip || c.is_whitespace() {
            continue;
        }
        let c = match c {
            'أ' | 'إ' | 'آ' => 'ا',
            c => c,
        };
        if out.ends_with(c) {
            continue;
        }
        out.push(c);
    }
    out
}

/// Hesitation sounds that carry no meaning, in English and Arabic.
/// Words like "يعني" or "like" are left alone: they often do mean something.
pub fn is_filler(text: &str) -> bool {
    const FILLERS: &[&str] = &[
        // English
        "um", "uhm", "uh", "er", "erm", "ah", "hm", "hmm", "mm", "mhm", // Arabic: آآ، اه، امم، ممم، إيه، اممم
        "ا", "اه", "ام", "م", "ايه", "اح",
    ];
    let s = squeeze(text);
    !s.is_empty() && FILLERS.contains(&s.as_str())
}

/// The source range a removed word takes with it: from its start up to the
/// next word, so no double pause is left behind. The last word takes a short
/// tail.
pub fn word_cut(words: &[Word], i: usize) -> (Time, Time) {
    let w = &words[i];
    let end = match words.get(i + 1) {
        Some(next) => next.start.max(w.end),
        None => w.end + ms(100),
    };
    (w.start, end)
}

/// Ranges for removing words `[first, last]` (inclusive) of a transcript.
pub fn words_cut(words: &[Word], first: usize, last: usize) -> (Time, Time) {
    (word_cut(words, first).0, word_cut(words, last).1)
}

/// Filler words of a transcript as cut ranges.
pub fn find_fillers(t: &Transcript) -> Vec<(Time, Time)> {
    (0..t.words.len()).filter(|&i| is_filler(&t.words[i].text)).map(|i| word_cut(&t.words, i)).collect()
}

/// Silences longer than this are tightened.
pub const PAUSE_MIN: Time = ms(600);
/// Breathing room left on each side of a tightened silence.
pub const PAUSE_PAD: Time = ms(150);

/// What a set of cuts would do to the timeline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CutEffect {
    /// How many of the ranges touch something on the timeline.
    pub count: usize,
    /// How much shorter the video gets.
    pub saved: Time,
}

impl crate::model::Timeline {
    /// Long silences in every transcribed file, as cuts.
    pub fn pause_cuts(&self) -> Vec<AssetCuts> {
        self.pause_cuts_over(PAUSE_MIN)
    }

    /// Silences longer than `min_gap` in every transcribed file, as cuts
    /// (a copied style can cut tighter or looser than [`PAUSE_MIN`]).
    pub fn pause_cuts_over(&self, min_gap: Time) -> Vec<AssetCuts> {
        // Never so tight that the breathing room on both sides overlaps.
        let min_gap = min_gap.max(PAUSE_PAD + PAUSE_PAD + MIN_PIECE);
        self.transcripts
            .iter()
            .map(|(asset, t)| AssetCuts { asset: asset.clone(), ranges: find_pauses(&t.words, self.assets.get(asset).map(|a| a.duration), min_gap, PAUSE_PAD) })
            .filter(|c| !c.ranges.is_empty())
            .collect()
    }

    /// Filler words in every transcribed file, as cuts.
    pub fn filler_cuts(&self) -> Vec<AssetCuts> {
        self.transcripts.iter().map(|(asset, t)| AssetCuts { asset: asset.clone(), ranges: find_fillers(t) }).filter(|c| !c.ranges.is_empty()).collect()
    }

    /// Earlier tries of repeated lines in every transcribed file, as cuts.
    pub fn take_cuts(&self) -> Vec<AssetCuts> {
        self.transcripts
            .iter()
            .map(|(asset, t)| AssetCuts { asset: asset.clone(), ranges: crate::takes::find_takes(&t.words).into_iter().map(|k| k.cut).collect() })
            .filter(|c| !c.ranges.is_empty())
            .collect()
    }

    /// Cuts that remove the given words, named by file and word number.
    pub fn word_cuts(&self, words: &[(Id, usize)]) -> Vec<AssetCuts> {
        let mut out: Vec<AssetCuts> = Vec::new();
        for (asset, i) in words {
            let Some(t) = self.transcripts.get(asset) else { continue };
            if *i >= t.words.len() {
                continue;
            }
            let range = word_cut(&t.words, *i);
            match out.iter_mut().find(|c| c.asset == *asset) {
                Some(c) => c.ranges.push(range),
                None => out.push(AssetCuts { asset: asset.clone(), ranges: vec![range] }),
            }
        }
        for c in &mut out {
            c.ranges = merge_ranges(std::mem::take(&mut c.ranges));
        }
        out
    }

    /// Where cuts would land on the timeline (as it is now), merged and in
    /// order, so they can be shown before anything is cut.
    pub fn cuts_on_timeline(&self, cuts: &[AssetCuts]) -> Vec<(Time, Time)> {
        let mut out = Vec::new();
        for clip in self.tracks.iter().filter(|t| !t.locked).flat_map(|t| t.clips.iter()) {
            for c in cuts.iter().filter(|c| c.asset == clip.asset) {
                for &(a, b) in &c.ranges {
                    let (a, b) = (a.max(clip.source_in), b.min(clip.source_out()));
                    if b > a {
                        out.push((clip.timeline_at(a), clip.timeline_at(b)));
                    }
                }
            }
        }
        merge_ranges(out)
    }

    /// How many ranges would be cut and how much time it saves, without
    /// changing anything.
    pub fn cut_effect(&self, cuts: &[AssetCuts]) -> CutEffect {
        let clips: Vec<&crate::model::Clip> = self.tracks.iter().filter(|t| !t.locked).flat_map(|t| t.clips.iter()).collect();
        let count = cuts
            .iter()
            .flat_map(|c| c.ranges.iter().map(move |r| (&c.asset, r)))
            .filter(|(asset, (a, b))| clips.iter().any(|c| c.asset == **asset && *a < c.source_out() && *b > c.source_in))
            .count();
        let mut scratch = self.clone();
        let Ok(ops) = crate::command::cut_source_ops(self, cuts) else { return CutEffect { count, saved: Time::ZERO } };
        for op in ops {
            if op.apply(&mut scratch).is_err() {
                return CutEffect { count, saved: Time::ZERO };
            }
        }
        CutEffect { count, saved: self.duration() - scratch.duration() }
    }
}
