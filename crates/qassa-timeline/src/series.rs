//! Series: a video that is one episode of a series keeps the series' look
//! on every clip added and its ending last, however much is added.

use crate::{Id, Look, Op, Time, Timeline};
use serde::{Deserialize, Serialize};

/// What makes a video one episode of a series.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Episode {
    /// The series' name ("Kitchen stories").
    pub series: String,
    pub number: u32,
    /// Put on each video or picture added to the main track.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// The ending: a clip on the main track, or a full-frame card (an
    /// overlay). Kept at the end as clips are added.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outro: Option<Id>,
}

impl Episode {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(l) = &self.look {
            l.validate()?;
        }
        if self.series.chars().count() > 80 {
            return Err("a series name can have at most 80 letters".into());
        }
        Ok(())
    }

    /// When the ending is the last clip of `track`: where it starts (new
    /// clips go there) and its id and length (it moves after them).
    pub fn ending_clip(&self, tl: &Timeline, track: &Id) -> Option<(Time, Id, Time)> {
        let id = self.outro.as_ref()?;
        let last = tl.track(track)?.clips.iter().max_by_key(|c| c.end())?;
        (&last.id == id).then(|| (last.start, last.id.clone(), last.duration))
    }

    /// The overlays with an ending card moved to finish at `end` (the
    /// video's new end), or None when the ending is not a card.
    pub fn ending_card(&self, tl: &Timeline, end: Time) -> Option<Op> {
        let id = self.outro.as_ref()?;
        let at = tl.overlays.iter().position(|o| &o.id == id)?;
        let mut overlays = tl.overlays.clone();
        let o = &mut overlays[at];
        let start = Time((end.0 - o.duration.0).max(0));
        if start == o.start {
            return None;
        }
        o.start = start;
        overlays.sort_by_key(|o| o.start);
        Some(Op::SetOverlays { overlays })
    }
}

const ARABIC_DIGITS: [char; 10] = ['٠', '١', '٢', '٣', '٤', '٥', '٦', '٧', '٨', '٩'];

/// The number in Arabic-Indic digits ("١٢").
pub fn arabic_digits(n: u32) -> String {
    n.to_string().chars().map(|c| c.to_digit(10).map_or(c, |d| ARABIC_DIGITS[d as usize])).collect()
}

/// "Episode 3", or "الحلقة ٣" for a video in Arabic.
pub fn episode_title(n: u32, arabic: bool) -> String {
    if arabic {
        format!("الحلقة {}", arabic_digits(n))
    } else {
        format!("Episode {n}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clip, Overlay, Track, TrackKind};

    #[test]
    fn episode_titles_follow_the_language() {
        assert_eq!(episode_title(3, false), "Episode 3");
        assert_eq!(episode_title(12, true), "الحلقة ١٢");
        assert_eq!(arabic_digits(1090), "١٠٩٠");
    }

    fn tl_with(clips: &[(&str, i64, i64)]) -> Timeline {
        let mut t = Track::new("v", TrackKind::Video);
        for (id, s, d) in clips {
            t.clips.push(Clip::new(*id, "a", Time(*s), Time::ZERO, Time(*d)));
        }
        Timeline { tracks: vec![t], ..Timeline::default() }
    }

    #[test]
    fn the_ending_clip_is_found_only_while_it_is_last() {
        let ep = Episode { outro: Some("out".into()), ..Episode::default() };
        let tl = tl_with(&[("in", 0, 10), ("out", 10, 5)]);
        assert_eq!(ep.ending_clip(&tl, &"v".into()), Some((Time(10), "out".into(), Time(5))));
        let moved = tl_with(&[("out", 0, 5), ("in", 5, 10)]);
        assert_eq!(ep.ending_clip(&moved, &"v".into()), None, "moved by hand: left alone");
        assert_eq!(Episode::default().ending_clip(&tl, &"v".into()), None);
    }

    #[test]
    fn an_ending_card_moves_to_the_new_end() {
        let card = Overlay {
            id: "card".into(),
            item: "outro-thanks-minimal".into(),
            file: "outros/thanks.json".into(),
            x: 0.5,
            y: 0.5,
            size: 1.0,
            start: Time(0),
            duration: Time(30),
            texts: Default::default(),
            full: true,
            fixed_colours: false,
            fields: vec![],
            animate: None,
        };
        let tl = Timeline { overlays: vec![card], ..Timeline::default() };
        let ep = Episode { outro: Some("card".into()), ..Episode::default() };
        match ep.ending_card(&tl, Time(100)) {
            Some(Op::SetOverlays { overlays }) => assert_eq!(overlays[0].start, Time(70)),
            other => panic!("{other:?}"),
        }
        assert_eq!(ep.ending_card(&tl, Time(10)), None, "shorter than the card: it stays at the start");
        assert!(Episode { look: Some(Look { grain: 2.0, ..Look::default() }), ..ep }.validate().is_err());
    }
}
