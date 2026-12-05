//! FCPXML 1.9: Final Cut Pro, DaVinci Resolve and Premiere Pro import it.

use crate::common::{clip_name, decibels, esc, file_name, file_url, main_video, place, total_frames, Grid, Placed};
use qassa_timeline::{AssetKind, Id, Timeline, Track, TrackKind};
use std::collections::BTreeMap;
use std::fmt::Write;

/// One element of the primary storyline, with the clips connected to it.
struct SpineItem {
    offset: i64,
    dur: i64,
    /// The item's own time at its first frame (connected clips are placed in it).
    local_start: i64,
    tag: &'static str,
    attrs: String,
    inner: String,
    children: Vec<(i64, String)>,
}

impl SpineItem {
    fn write(&self, out: &mut String) {
        let _ = write!(out, "                        <{}{}", self.tag, self.attrs);
        if self.inner.is_empty() && self.children.is_empty() {
            out.push_str("/>\n");
            return;
        }
        out.push_str(">\n");
        for line in self.inner.lines() {
            let _ = writeln!(out, "                            {line}");
        }
        let mut children: Vec<&(i64, String)> = self.children.iter().collect();
        children.sort_by_key(|c| c.0);
        for (_, child) in children {
            for line in child.lines() {
                let _ = writeln!(out, "                            {line}");
            }
        }
        let _ = writeln!(out, "                        </{}>", self.tag);
    }
}

fn audio_rate(rate: u32) -> &'static str {
    match rate {
        32_000 => "32k",
        44_100 => "44.1k",
        88_200 => "88.2k",
        96_000 => "96k",
        176_400 => "176.4k",
        192_000 => "192k",
        _ => "48k",
    }
}

/// Lane of each track that is not the main one: the video tracks drawn over
/// the main track get positive lanes (higher is on top, as in Qassa where the
/// first track is on top), audio tracks negative ones in list order.
fn lanes(tl: &Timeline, main: Option<usize>) -> BTreeMap<usize, i32> {
    let mut lanes = BTreeMap::new();
    if let Some(m) = main {
        let mut up = 0;
        for i in (0..m).rev() {
            if tl.tracks[i].kind == TrackKind::Video {
                up += 1;
                lanes.insert(i, up);
            }
        }
    }
    let mut down = 0;
    for (i, t) in tl.tracks.iter().enumerate() {
        if t.kind == TrackKind::Audio {
            down += 1;
            lanes.insert(i, -down);
        }
    }
    lanes
}

/// Attributes and contents of one clip element.
fn clip_element(p: &Placed, track: &Track, refs: &BTreeMap<Id, String>, grid: Grid, offset: i64, lane: Option<i32>) -> (&'static str, String, String, i64) {
    let asset = p.asset;
    let image = asset.kind == AssetKind::Image;
    let has_audio = asset.kind == AssetKind::Audio || (asset.kind == AssetKind::Video && asset.has_audio);
    let has_video = asset.kind != AssetKind::Audio;
    let mut enabled = true;
    let mut src_enable = None;
    match track.kind {
        TrackKind::Video => match (track.hidden, track.muted && has_audio) {
            (true, true) => enabled = false,
            (true, false) if has_audio && has_video => src_enable = Some("audio"),
            (true, false) => enabled = false,
            (false, true) if has_video => src_enable = Some("video"),
            (false, true) => enabled = false,
            (false, false) => {}
        },
        TrackKind::Audio => {
            if track.muted {
                enabled = false;
            }
            if has_video {
                src_enable = Some("audio");
            }
        }
    }
    let local_start = if p.retimed() || image { 0 } else { p.src_in };
    let mut attrs = String::new();
    let _ = write!(attrs, " ref=\"{}\"", refs[&asset.id]);
    if let Some(lane) = lane {
        let _ = write!(attrs, " lane=\"{lane}\"");
    }
    let _ = write!(
        attrs,
        " offset=\"{}\" name=\"{}\" start=\"{}\" duration=\"{}\"",
        grid.fcp(offset),
        esc(clip_name(&asset.path)),
        grid.fcp(local_start),
        grid.fcp(p.dur)
    );
    if !enabled {
        attrs.push_str(" enabled=\"0\"");
    }
    let mut inner = String::new();
    if image {
        return ("video", attrs, inner, local_start);
    }
    if let Some(s) = src_enable {
        let _ = write!(attrs, " srcEnable=\"{s}\"");
    }
    attrs.push_str(&format!(" tcFormat=\"{}\"", tc_format(grid)));
    if p.retimed() {
        let _ = writeln!(inner, "<timeMap>");
        let _ = writeln!(inner, "    <timept time=\"0s\" value=\"{}\" interp=\"linear\"/>", grid.fcp(p.src_in));
        let _ = writeln!(inner, "    <timept time=\"{}\" value=\"{}\" interp=\"linear\"/>", grid.fcp(p.dur), grid.fcp(p.src_in + p.src_dur));
        let _ = writeln!(inner, "</timeMap>");
    }
    if has_audio && (p.clip.volume - 1.0).abs() > 1e-4 {
        let _ = writeln!(inner, "<adjust-volume amount=\"{:.2}dB\"/>", decibels(p.clip.volume));
    }
    ("asset-clip", attrs, inner, local_start)
}

fn tc_format(grid: Grid) -> &'static str {
    if grid.fps.den == 1001 && grid.fps.num % 30000 == 0 {
        "DF"
    } else {
        "NDF"
    }
}

/// The timeline as an FCPXML 1.9 document. The main (bottom) video track
/// becomes the primary storyline, with gaps for empty space; every other
/// track becomes clips connected to it, each track in its own lane.
pub fn to_fcpxml(tl: &Timeline, name: &str) -> String {
    let grid = Grid::new(tl);
    let s = &tl.settings;
    let total = total_frames(tl, grid);
    let main = main_video(tl);
    let placed: Vec<Vec<Placed>> = tl.tracks.iter().map(|t| place(tl, t, grid)).collect();

    // Resources: the sequence format, then one format per picture size, then
    // one asset per media file the timeline uses.
    let mut res = String::new();
    let _ = writeln!(
        res,
        "        <format id=\"r1\" frameDuration=\"{}\" width=\"{}\" height=\"{}\" colorSpace=\"1-1-1 (Rec. 709)\"/>",
        grid.frame_duration(),
        s.width,
        s.height
    );
    let mut next = 2;
    let mut formats: BTreeMap<(bool, u32, u32), String> = BTreeMap::new();
    let mut refs: BTreeMap<Id, String> = BTreeMap::new();
    let used: BTreeMap<&Id, ()> = placed.iter().flatten().map(|p| (&p.asset.id, ())).collect();
    let mut assets = String::new();
    for id in used.keys() {
        let a = &tl.assets[*id];
        let mut format = None;
        if a.kind != AssetKind::Audio {
            let image = a.kind == AssetKind::Image;
            let key = (image, a.width, a.height);
            if a.width == 0 || a.height == 0 {
                format = Some("r1".to_owned());
            } else if let Some(f) = formats.get(&key) {
                format = Some(f.clone());
            } else {
                let fid = format!("r{next}");
                next += 1;
                // The media's own frame rate is not known here, so asset
                // formats carry only the picture size.
                let fname = if image { " name=\"FFVideoFormatRateUndefined\"" } else { "" };
                let _ = writeln!(res, "        <format id=\"{fid}\"{fname} width=\"{}\" height=\"{}\" colorSpace=\"1-1-1 (Rec. 709)\"/>", a.width, a.height);
                formats.insert(key, fid.clone());
                format = Some(fid);
            }
        }
        let rid = format!("r{next}");
        next += 1;
        refs.insert(a.id.clone(), rid.clone());
        let has_audio = a.kind == AssetKind::Audio || (a.kind == AssetKind::Video && a.has_audio);
        let duration = if a.kind == AssetKind::Image { 0 } else { grid.frames(a.duration.0) };
        let _ = write!(assets, "        <asset id=\"{rid}\" name=\"{}\" start=\"0s\" duration=\"{}\"", esc(clip_name(&a.path)), grid.fcp(duration));
        if a.kind != AssetKind::Audio {
            assets.push_str(" hasVideo=\"1\"");
        }
        if let Some(f) = format {
            let _ = write!(assets, " format=\"{f}\"");
        }
        if has_audio {
            let _ = write!(assets, " hasAudio=\"1\" audioSources=\"1\" audioChannels=\"2\" audioRate=\"{}\"", s.sample_rate);
        }
        assets.push_str(">\n");
        let _ = writeln!(
            assets,
            "            <media-rep kind=\"original-media\" src=\"{}\" suggestedFilename=\"{}\"/>",
            esc(&file_url(&a.path)),
            esc(file_name(&a.path))
        );
        assets.push_str("        </asset>\n");
    }
    res.push_str(&assets);

    // The primary storyline covers the whole timeline so every connected
    // clip has something to hang from.
    let mut spine: Vec<SpineItem> = Vec::new();
    let gap = |offset: i64, dur: i64| SpineItem {
        offset,
        dur,
        local_start: 0,
        tag: "gap",
        attrs: format!(" name=\"Gap\" offset=\"{}\" start=\"0s\" duration=\"{}\"", grid.fcp(offset), grid.fcp(dur)),
        inner: String::new(),
        children: Vec::new(),
    };
    let mut cursor = 0;
    if let Some(m) = main {
        for p in &placed[m] {
            if p.start > cursor {
                spine.push(gap(cursor, p.start - cursor));
            }
            let (tag, attrs, inner, local_start) = clip_element(p, &tl.tracks[m], &refs, grid, p.start, None);
            spine.push(SpineItem { offset: p.start, dur: p.dur, local_start, tag, attrs, inner, children: Vec::new() });
            cursor = p.end();
        }
    }
    if total > cursor {
        spine.push(gap(cursor, total - cursor));
    }

    for (ti, lane) in lanes(tl, main) {
        for p in &placed[ti] {
            let Some(item) = spine.iter_mut().find(|it| it.offset <= p.start && p.start < it.offset + it.dur) else { continue };
            let offset = item.local_start + (p.start - item.offset);
            let (tag, attrs, inner, _) = clip_element(p, &tl.tracks[ti], &refs, grid, offset, Some(lane));
            let mut el = format!("<{tag}{attrs}");
            if inner.is_empty() {
                el.push_str("/>");
            } else {
                el.push_str(">\n");
                for line in inner.lines() {
                    let _ = writeln!(el, "    {line}");
                }
                let _ = write!(el, "</{tag}>");
            }
            item.children.push((offset, el));
        }
    }

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE fcpxml>\n<fcpxml version=\"1.9\">\n    <resources>\n");
    out.push_str(&res);
    out.push_str("    </resources>\n    <library>\n");
    let _ = writeln!(out, "        <event name=\"{}\">", esc(name));
    let _ = writeln!(out, "            <project name=\"{}\">", esc(name));
    let _ = writeln!(
        out,
        "                <sequence format=\"r1\" duration=\"{}\" tcStart=\"0s\" tcFormat=\"{}\" audioLayout=\"stereo\" audioRate=\"{}\">",
        grid.fcp(total),
        tc_format(grid),
        audio_rate(s.sample_rate)
    );
    if spine.is_empty() {
        out.push_str("                    <spine/>\n");
    } else {
        out.push_str("                    <spine>\n");
        for item in &spine {
            item.write(&mut out);
        }
        out.push_str("                    </spine>\n");
    }
    out.push_str("                </sequence>\n            </project>\n        </event>\n    </library>\n</fcpxml>\n");
    out
}
