//! A part of a timeline as a project of its own: used to turn one moment of
//! a long video into a short.

use crate::model::Timeline;
use crate::time::Time;

impl Timeline {
    /// The part of the timeline from `from` to `to`, moved to start at zero.
    /// Clips are trimmed to fit; clips outside are left out, and so are
    /// files and transcripts nothing uses any more. Settings, tracks (with
    /// their mute, lock and ducking) and the caption look are kept.
    pub fn excerpt(&self, from: Time, to: Time) -> Timeline {
        let from = from.max(Time::ZERO);
        let mut out = Timeline {
            tracks: Vec::new(),
            assets: Default::default(),
            transcripts: Default::default(),
            translations: Default::default(),
            titles: Vec::new(),
            stickers: Vec::new(),
            overlays: Vec::new(),
            ..self.clone()
        };
        for title in &self.titles {
            let start = title.start.max(from);
            let end = title.end().min(to);
            if end > start {
                out.titles.push(crate::graphics::Title { start: start - from, duration: end - start, ..title.clone() });
            }
        }
        for o in &self.overlays {
            let start = o.start.max(from);
            let end = o.end().min(to);
            if end > start {
                out.overlays.push(crate::graphics::Overlay { start: start - from, duration: end - start, ..o.clone() });
            }
        }
        if to <= from {
            out.tracks = self.tracks.iter().map(|t| crate::model::Track { clips: Vec::new(), ..t.clone() }).collect();
            return out;
        }
        for track in &self.tracks {
            let mut t = crate::model::Track { clips: Vec::new(), ..track.clone() };
            for clip in &track.clips {
                let start = clip.start.max(from);
                let end = clip.end().min(to);
                if end <= start {
                    continue;
                }
                let mut c = clip.clone();
                c.source_in = clip.source_at(start);
                c.start = start - from;
                c.duration = end - start;
                t.clips.push(c);
            }
            out.tracks.push(t);
        }
        for t in &out.tracks {
            for c in &t.clips {
                if let Some(a) = self.assets.get(&c.asset) {
                    out.assets.insert(a.id.clone(), a.clone());
                }
                if let Some(tr) = self.transcripts.get(&c.asset) {
                    out.transcripts.insert(c.asset.clone(), tr.clone());
                }
                if let Some(tr) = self.translations.get(&c.asset) {
                    out.translations.insert(c.asset.clone(), tr.clone());
                }
            }
        }
        out
    }
}
