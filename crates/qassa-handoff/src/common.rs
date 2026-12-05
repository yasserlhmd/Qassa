//! What the three formats share: the frame grid, clip placement on it, file
//! URLs and XML escaping.

use qassa_timeline::{Asset, AssetKind, Clip, Rational, Timeline, Track, TrackKind, TICKS_PER_SECOND};

/// The sequence frame grid: every time in a hand-off file is a whole number
/// of frames at the timeline rate.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grid {
    pub fps: Rational,
}

impl Grid {
    pub fn new(tl: &Timeline) -> Grid {
        let fps = tl.settings.fps;
        // A broken rate would divide by zero; fall back to 30 fps.
        let fps = if fps.num > 0 && fps.den > 0 { fps } else { Rational::new(30, 1) };
        Grid { fps }
    }

    /// Nearest frame to a time in flicks.
    pub fn frames(&self, flicks: i64) -> i64 {
        let num = flicks as i128 * self.fps.num as i128;
        let den = TICKS_PER_SECOND as i128 * self.fps.den as i128;
        let f = if num >= 0 { (2 * num + den) / (2 * den) } else { -((-2 * num + den) / (2 * den)) };
        f as i64
    }

    /// A frame count as an FCPXML rational time, e.g. `1001/30000s`.
    pub fn fcp(&self, frames: i64) -> String {
        let n = frames as i128 * self.fps.den as i128;
        let d = self.fps.num as i128;
        if n == 0 {
            "0s".into()
        } else if n % d == 0 {
            format!("{}s", n / d)
        } else {
            format!("{n}/{d}s")
        }
    }

    /// The rate as a float, for OTIO.
    pub fn rate(&self) -> f64 {
        self.fps.num as f64 / self.fps.den as f64
    }

    /// FCPXML frame duration, e.g. `1001/30000s`.
    pub fn frame_duration(&self) -> String {
        format!("{}/{}s", self.fps.den, self.fps.num)
    }
}

/// A clip snapped to the frame grid.
pub(crate) struct Placed<'a> {
    pub clip: &'a Clip,
    pub asset: &'a Asset,
    /// Timeline position, in frames.
    pub start: i64,
    /// Timeline length, in frames.
    pub dur: i64,
    /// Where in the media it begins, in frames at the timeline rate.
    pub src_in: i64,
    /// Media used, in frames at the timeline rate (`dur * speed`).
    pub src_dur: i64,
}

impl Placed<'_> {
    pub fn end(&self) -> i64 {
        self.start + self.dur
    }
    pub fn retimed(&self) -> bool {
        self.clip.speed != 1.0 && self.asset.kind != AssetKind::Image
    }
}

/// The clips of a track on the grid, in time order. Clips whose asset is
/// missing or that are shorter than a frame are left out.
pub(crate) fn place<'a>(tl: &'a Timeline, track: &'a Track, grid: Grid) -> Vec<Placed<'a>> {
    let mut out: Vec<Placed<'a>> = Vec::new();
    for clip in &track.clips {
        let Some(asset) = tl.assets.get(&clip.asset) else { continue };
        let start = grid.frames(clip.start.0).max(0);
        let end = grid.frames(clip.end().0);
        // Rounding never lets a clip start before the previous one ends.
        let start = out.last().map_or(start, |p: &Placed| start.max(p.end()));
        if end <= start {
            continue;
        }
        let dur = end - start;
        let src_in = grid.frames(clip.source_in.0).max(0);
        let speed = if clip.speed > 0.0 && asset.kind != AssetKind::Image { clip.speed } else { 1.0 };
        let src_dur = ((dur as f64 * speed).round() as i64).max(1);
        out.push(Placed { clip, asset, start, dur, src_in, src_dur });
    }
    out
}

/// End of the whole timeline, in frames.
pub(crate) fn total_frames(tl: &Timeline, grid: Grid) -> i64 {
    tl.tracks.iter().flat_map(|t| place(tl, t, grid)).map(|p| p.end()).max().unwrap_or(0)
}

/// Index of the main track: the bottom video track. Qassa draws the first
/// track on top, so that is the last video track of the list; every other
/// video track is drawn over it.
pub(crate) fn main_video(tl: &Timeline) -> Option<usize> {
    tl.tracks.iter().rposition(|t| t.kind == TrackKind::Video)
}

/// The file name of a path without its folder, for clip names.
pub(crate) fn file_name(path: &str) -> &str {
    let p = path.trim_end_matches(['/', '\\']);
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

/// Clip name: the file name without its extension.
pub(crate) fn clip_name(path: &str) -> &str {
    let f = file_name(path);
    match f.rfind('.') {
        Some(i) if i > 0 => &f[..i],
        _ => f,
    }
}

/// Linear gain as decibels; silence is -96 dB.
pub(crate) fn decibels(volume: f32) -> f64 {
    if volume <= 0.0 {
        -96.0
    } else {
        (20.0 * (volume as f64).log10()).max(-96.0)
    }
}

/// A plain number without needless decimals (`2`, `0.5`).
pub(crate) fn num(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

/// Whether a string already is a URL (`file://...`, `https://...`).
fn has_scheme(s: &str) -> bool {
    match s.find("://") {
        Some(i) if i >= 2 => s[..i].chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')),
        _ => false,
    }
}

/// A local path as a `file://` URL, percent-encoded as UTF-8. Windows paths
/// (`C:\Videos\a.mp4`, `\\server\share\a.mp4`) are handled; a string that
/// already is a URL is kept.
pub(crate) fn file_url(path: &str) -> String {
    if has_scheme(path) {
        return path.to_owned();
    }
    let p = path.replace('\\', "/");
    let bytes = p.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let (prefix, rest) = if let Some(unc) = p.strip_prefix("//") {
        // \\server\share\file -> file://server/share/file
        let (host, rest) = unc.split_once('/').unwrap_or((unc, ""));
        (format!("file://{}/", encode(host)), rest.to_owned())
    } else if drive {
        (format!("file:///{}:/", &p[..1]), p[2..].trim_start_matches('/').to_owned())
    } else {
        ("file:///".to_owned(), p.trim_start_matches('/').to_owned())
    };
    format!("{prefix}{}", rest.split('/').map(encode).collect::<Vec<_>>().join("/"))
}

/// Percent-encodes everything but the unreserved URL characters.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A path as MLT wants it: forward slashes, also on Windows.
pub(crate) fn mlt_path(path: &str) -> String {
    if has_scheme(path) {
        path.to_owned()
    } else {
        path.replace('\\', "/")
    }
}

/// Escapes text for an XML attribute or element. Characters XML 1.0 cannot
/// hold at all (control characters) are dropped; everything else, Arabic
/// included, is kept as is.
pub(crate) fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push_str(&format!("&#{};", c as u32)),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(file_url("/home/u/a b.mp4"), "file:///home/u/a%20b.mp4");
        assert_eq!(file_url(r"C:\Users\Sara\My Videos\x#1.mov"), "file:///C:/Users/Sara/My%20Videos/x%231.mov");
        assert_eq!(file_url(r"\\nas\share\a.mp4"), "file://nas/share/a.mp4");
        assert_eq!(file_url("file:///already/there.mp4"), "file:///already/there.mp4");
        assert_eq!(file_url("/u/فيديو.mp4"), "file:///u/%D9%81%D9%8A%D8%AF%D9%8A%D9%88.mp4");
    }

    #[test]
    fn rational_times() {
        let g = Grid { fps: Rational::new(30000, 1001) };
        assert_eq!(g.fcp(1), "1001/30000s");
        assert_eq!(g.fcp(0), "0s");
        assert_eq!(g.fcp(30000), "1001s");
        let g = Grid { fps: Rational::new(30, 1) };
        assert_eq!(g.fcp(60), "2s");
        assert_eq!(g.fcp(45), "45/30s");
        assert_eq!(g.frames(TICKS_PER_SECOND / 2), 15);
    }

    #[test]
    fn names_and_numbers() {
        assert_eq!(clip_name("/a/b/فيديو 1.mp4"), "فيديو 1");
        assert_eq!(clip_name(r"C:\x\.hidden"), ".hidden");
        assert_eq!(num(2.0), "2");
        assert_eq!(num(0.25), "0.25");
        assert!((decibels(0.5) + 6.0206).abs() < 1e-3);
        assert_eq!(esc("a&<\"'>\u{1}ب"), "a&amp;&lt;&quot;&apos;&gt;ب");
    }
}
