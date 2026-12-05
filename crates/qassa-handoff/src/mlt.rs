//! MLT XML: the project format of Kdenlive and Shotcut.

use crate::common::{clip_name, decibels, esc, mlt_path, num, place, total_frames, Grid, Placed};
use qassa_timeline::{AssetKind, Id, Timeline, TrackKind};
use std::collections::BTreeMap;
use std::fmt::Write;

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a.max(1)
    } else {
        gcd(b, a % b)
    }
}

fn prop(out: &mut String, indent: &str, name: &str, value: &str) {
    let _ = writeln!(out, "{indent}<property name=\"{}\">{}</property>", esc(name), esc(value));
}

/// Producer key: the media file and, when retimed, the speed.
type Key = (Id, Option<String>);

fn key(p: &Placed) -> Key {
    (p.asset.id.clone(), p.retimed().then(|| num(p.clip.speed)))
}

/// The timeline as an MLT XML document that Kdenlive and Shotcut open.
pub fn to_mlt(tl: &Timeline, name: &str) -> String {
    let grid = Grid::new(tl);
    let s = &tl.settings;
    let total = total_frames(tl, grid).max(1);
    let placed: Vec<Vec<Placed>> = tl.tracks.iter().map(|t| place(tl, t, grid)).collect();

    let mut out = String::new();
    let _ = writeln!(out, "<?xml version=\"1.0\" encoding=\"utf-8\"?>");
    let _ = writeln!(out, "<mlt LC_NUMERIC=\"C\" version=\"7.0.0\" title=\"{}\">", esc(name));
    let g = gcd(s.width, s.height);
    let _ = writeln!(
        out,
        "  <profile description=\"{}\" width=\"{}\" height=\"{}\" progressive=\"1\" sample_aspect_num=\"1\" sample_aspect_den=\"1\" display_aspect_num=\"{}\" display_aspect_den=\"{}\" frame_rate_num=\"{}\" frame_rate_den=\"{}\" colorspace=\"709\"/>",
        esc(&format!("{}x{} {} fps", s.width, s.height, num(grid.rate()))),
        s.width,
        s.height,
        s.width / g,
        s.height / g,
        grid.fps.num,
        grid.fps.den
    );

    // One producer per media file (and per speed it plays at). Lengths are
    // in frames at the timeline rate; a picture lasts as long as needed.
    let mut needed: BTreeMap<Key, i64> = BTreeMap::new();
    for p in placed.iter().flatten() {
        let k = key(p);
        let end = if p.retimed() { ((p.src_in as f64 / p.clip.speed).round() as i64) + p.dur } else { p.src_in + p.dur };
        let e = needed.entry(k).or_insert(0);
        *e = (*e).max(end);
    }
    let mut ids: BTreeMap<Key, String> = BTreeMap::new();
    let mut bin = String::new();
    for (n, ((asset_id, speed), need)) in needed.iter().enumerate() {
        let a = &tl.assets[asset_id];
        let id = format!("producer{n}");
        let path = mlt_path(&a.path);
        let media = if a.kind == AssetKind::Image { 0 } else { grid.frames(a.duration.0) };
        let mut length = media.max(*need).max(1);
        if let Some(sp) = speed {
            let f: f64 = sp.parse().unwrap_or(1.0);
            length = ((media as f64 / f).floor() as i64).max(*need).max(1);
        }
        let _ = writeln!(out, "  <producer id=\"{id}\" in=\"0\" out=\"{}\">", length - 1);
        prop(&mut out, "    ", "length", &length.to_string());
        prop(&mut out, "    ", "eof", "pause");
        match speed {
            Some(sp) => {
                prop(&mut out, "    ", "resource", &format!("{sp}:{path}"));
                prop(&mut out, "    ", "mlt_service", "timewarp");
                prop(&mut out, "    ", "warp_speed", sp);
                prop(&mut out, "    ", "warp_resource", &path);
            }
            None => prop(&mut out, "    ", "resource", &path),
        }
        prop(&mut out, "    ", "kdenlive:clipname", clip_name(&a.path));
        prop(&mut out, "    ", "shotcut:caption", clip_name(&a.path));
        out.push_str("  </producer>\n");
        let _ = writeln!(bin, "    <entry producer=\"{id}\" in=\"0\" out=\"{}\"/>", length - 1);
        ids.insert((asset_id.clone(), speed.clone()), id);
    }
    out.push_str("  <playlist id=\"main_bin\">\n");
    prop(&mut out, "    ", "xml_retain", "1");
    out.push_str(&bin);
    out.push_str("  </playlist>\n");

    // A black background under everything, as both editors make.
    let _ = writeln!(out, "  <producer id=\"black\" in=\"0\" out=\"{}\">", total - 1);
    prop(&mut out, "    ", "length", &total.to_string());
    prop(&mut out, "    ", "eof", "pause");
    prop(&mut out, "    ", "resource", "black");
    prop(&mut out, "    ", "mlt_service", "color");
    out.push_str("  </producer>\n");
    let _ = writeln!(out, "  <playlist id=\"background\">\n    <entry producer=\"black\" in=\"0\" out=\"{}\"/>\n  </playlist>", total - 1);

    // One playlist per track: blanks for empty space, entries for clips.
    for (ti, t) in tl.tracks.iter().enumerate() {
        let _ = writeln!(out, "  <playlist id=\"playlist{ti}\">");
        let audio = t.kind == TrackKind::Audio;
        let tname = if t.name.is_empty() { t.id.0.clone() } else { t.name.clone() };
        prop(&mut out, "    ", "kdenlive:track_name", &tname);
        prop(&mut out, "    ", "shotcut:name", &tname);
        if audio {
            prop(&mut out, "    ", "kdenlive:audio_track", "1");
            prop(&mut out, "    ", "shotcut:audio", "1");
        } else {
            prop(&mut out, "    ", "shotcut:video", "1");
        }
        let mut cursor = 0;
        for p in &placed[ti] {
            if p.start > cursor {
                let _ = writeln!(out, "    <blank length=\"{}\"/>", p.start - cursor);
            }
            let k = key(p);
            let inp = if p.retimed() { (p.src_in as f64 / p.clip.speed).round() as i64 } else { p.src_in };
            let _ = write!(out, "    <entry producer=\"{}\" in=\"{inp}\" out=\"{}\"", ids[&k], inp + p.dur - 1);
            if (p.clip.volume - 1.0).abs() > 1e-4 {
                out.push_str(">\n      <filter>\n");
                prop(&mut out, "        ", "mlt_service", "volume");
                prop(&mut out, "        ", "level", &format!("{:.2}", decibels(p.clip.volume)));
                out.push_str("      </filter>\n    </entry>\n");
            } else {
                out.push_str("/>\n");
            }
            cursor = p.end();
        }
        out.push_str("  </playlist>\n");
    }

    // The tractor stacks them: background, audio tracks, then video tracks
    // from the bottom one up (Qassa draws the first track on top).
    let mut order: Vec<usize> = tl.tracks.iter().enumerate().filter(|(_, t)| t.kind == TrackKind::Audio).map(|(i, _)| i).collect();
    order.extend(tl.tracks.iter().enumerate().rev().filter(|(_, t)| t.kind == TrackKind::Video).map(|(i, _)| i));
    let _ = writeln!(out, "  <tractor id=\"tractor0\" title=\"{}\" in=\"0\" out=\"{}\">", esc(name), total - 1);
    out.push_str("    <track producer=\"background\"/>\n");
    for &ti in &order {
        let t = &tl.tracks[ti];
        let hide = match t.kind {
            TrackKind::Audio if t.muted => Some("both"),
            TrackKind::Audio => Some("video"),
            TrackKind::Video => match (t.hidden, t.muted) {
                (true, true) => Some("both"),
                (true, false) => Some("video"),
                (false, true) => Some("audio"),
                (false, false) => None,
            },
        };
        match hide {
            Some(h) => {
                let _ = writeln!(out, "    <track producer=\"playlist{ti}\" hide=\"{h}\"/>");
            }
            None => {
                let _ = writeln!(out, "    <track producer=\"playlist{ti}\"/>");
            }
        }
    }
    for (b, &ti) in order.iter().enumerate() {
        let b = b + 1;
        let _ = writeln!(out, "    <transition>");
        prop(&mut out, "      ", "a_track", "0");
        prop(&mut out, "      ", "b_track", &b.to_string());
        prop(&mut out, "      ", "mlt_service", "mix");
        prop(&mut out, "      ", "always_active", "1");
        prop(&mut out, "      ", "sum", "1");
        out.push_str("    </transition>\n");
        if tl.tracks[ti].kind == TrackKind::Video {
            out.push_str("    <transition>\n");
            prop(&mut out, "      ", "a_track", "0");
            prop(&mut out, "      ", "b_track", &b.to_string());
            prop(&mut out, "      ", "mlt_service", "qtblend");
            prop(&mut out, "      ", "always_active", "1");
            out.push_str("    </transition>\n");
        }
    }
    out.push_str("  </tractor>\n</mlt>\n");
    out
}
