//! The clip check's decisions: from a few measured facts about a clip to the
//! problems worth telling the person about, each with its fix.
//!
//! Everything here is pure, so it is tested on made-up pictures and sound.
//! [`crate::measure::check_clip`] gathers the facts from the real file.

use qassa_engine::loudness::Meter;
use qassa_media::RgbaFrame;
use qassa_timeline::Id;
use serde::{Deserialize, Serialize};

/// A picture whose middle brightness is under this (0 to 1) and whose
/// brightest parts stay under [`DARK_BRIGHT`] is too dark to read on a phone.
pub const DARK_MEAN: f32 = 0.16;
pub const DARK_BRIGHT: f32 = 0.45;
/// Typical steadying move (share of the frame) above which a clip is shaky.
/// Held phones measure about 0.002 to 0.004; walking without care, 0.01+.
pub const SHAKY: f32 = 0.006;
/// Speech under this (LUFS) stays too quiet even after the export's
/// levelling (it boosts by 12 dB at most, to -14).
pub const QUIET_LUFS: f32 = -32.0;
/// Where a quiet clip is brought to by "Make it louder" before levelling.
pub const LOUDER_TO: f32 = -20.0;
/// The most "Make it louder" turns a clip up (the volume slider's top).
pub const MAX_VOLUME: f32 = 2.0;
/// Samples this close to full scale count as hitting the top.
pub const CLIP_LEVEL: f32 = 0.98;
/// More than this share of samples at the top means distorted sound.
pub const CLIPPED_SHARE: f32 = 0.002;
/// A face whose box comes this close to an edge (share of the frame) is cut off.
pub const EDGE: f32 = 0.01;

/// How bright one picture is: the average and the brightest parts (95th
/// percentile), both 0 to 1 as people see light (Rec. 601 luma).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureStats {
    pub mean: f32,
    pub bright: f32,
}

pub fn picture_stats(frame: &RgbaFrame) -> PictureStats {
    let mut hist = [0u32; 256];
    let mut sum = 0u64;
    let mut n = 0u32;
    for p in frame.data.as_chunks::<4>().0 {
        let y = ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8).min(255);
        hist[y as usize] += 1;
        sum += y as u64;
        n += 1;
    }
    if n == 0 {
        return PictureStats::default();
    }
    let want = (n as f32 * 0.95).ceil() as u32;
    let mut seen = 0;
    let mut bright = 255;
    for (v, c) in hist.iter().enumerate() {
        seen += c;
        if seen >= want {
            bright = v;
            break;
        }
    }
    PictureStats { mean: sum as f32 / n as f32 / 255.0, bright: bright as f32 / 255.0 }
}

/// How the sound measures: integrated loudness (None for silence), the
/// highest sample, and the share of samples at the very top (distortion).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundStats {
    pub lufs: Option<f32>,
    pub peak: f32,
    pub clipped: f32,
}

/// Measures interleaved stereo at `rate`.
pub fn sound_stats(stereo: &[f32], rate: u32) -> SoundStats {
    let mut meter = Meter::new(rate);
    meter.add(stereo);
    let peak = stereo.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let top = stereo.iter().filter(|s| s.abs() >= CLIP_LEVEL).count();
    SoundStats { lufs: meter.lufs(), peak, clipped: top as f32 / stereo.len().max(1) as f32 }
}

/// Turns a picture by quarter turns clockwise (90, 180 or 270).
pub fn turned(frame: &RgbaFrame, quarter: u16) -> RgbaFrame {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let (nw, nh) = if quarter % 180 == 90 { (h, w) } else { (w, h) };
    let mut data = vec![0u8; frame.data.len()];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match quarter {
                90 => (h - 1 - y, x),
                180 => (w - 1 - x, h - 1 - y),
                270 => (y, w - 1 - x),
                _ => (x, y),
            };
            let (s, d) = ((y * w + x) * 4, (ny * nw + nx) * 4);
            data[d..d + 4].copy_from_slice(&frame.data[s..s + 4]);
        }
    }
    RgbaFrame { width: nw as u32, height: nh as u32, data, time: frame.time }
}

/// True when a face box (left, top, width, height shares) touches an edge.
pub fn touches_edge(face: [f32; 4]) -> bool {
    let [x, y, w, h] = face;
    x <= EDGE || y <= EDGE || x + w >= 1.0 - EDGE || y + h >= 1.0 - EDGE
}

/// What was measured on one clip.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipFacts {
    /// The picture's size as shown (after the file's own rotation).
    pub width: u32,
    pub height: u32,
    /// Brightness of each looked-at frame.
    pub pictures: Vec<PictureStats>,
    /// Typical steadying move, if it could be measured.
    pub shake: Option<f32>,
    /// The sound, if the clip has any.
    pub sound: Option<SoundStats>,
    /// Frames with an upright face.
    pub faces_upright: u32,
    /// Frames where a face showed only once the picture was turned, by turn.
    pub faces_turned: Vec<(u16, u32)>,
    /// Frames whose biggest face touches an edge of the picture.
    pub faces_cut: u32,
}

/// The one-click fix for a problem, using a tool Qassa already has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ClipFix {
    /// Look's Auto fix (lighter, gentle contrast).
    Brighten,
    /// Steady (takes the shake out).
    Steady,
    /// Crop & turn: a quarter turn clockwise by this much.
    Turn { rotate: u16 },
    /// Volume up to this.
    Louder { volume: f32 },
    /// Vertical: 9:16, following the face.
    MakeVertical,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipIssue {
    /// "dark", "shaky", "sideways", "shape", "quiet", "distorted" or "faceCut".
    pub code: String,
    /// The fix, when a tool can fix it.
    pub fix: Option<ClipFix>,
    /// True when the best fix is to film it again (said with the reason).
    pub film_again: bool,
}

/// One clip's result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipReport {
    pub asset: Id,
    /// The file's name, for the card.
    pub name: String,
    pub issues: Vec<ClipIssue>,
    /// No face was ever found, so sideways and cut-off faces could not be
    /// judged (said in the card's small print).
    pub no_faces: bool,
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// The problems in a clip, most important first. `project` is the video's
/// frame size, for a clip of the other shape.
pub fn clip_issues(f: &ClipFacts, project: (u32, u32)) -> Vec<ClipIssue> {
    let issue = |code: &str, fix: Option<ClipFix>, film_again: bool| ClipIssue { code: code.into(), fix, film_again };
    let mut out = Vec::new();

    // Sideways: faces only show once the picture is turned.
    let turned = f.faces_turned.iter().copied().max_by_key(|t| t.1);
    if let Some((rotate, n)) = turned {
        if f.faces_upright == 0 && n >= 2 {
            out.push(issue("sideways", Some(ClipFix::Turn { rotate }), false));
        }
    }

    // The other shape from the video: tall clip in a wide video, or wide in tall.
    let tall = |w: u32, h: u32| h as f32 > w as f32 * 1.2;
    let wide = |w: u32, h: u32| w as f32 > h as f32 * 1.2;
    let sideways = out.iter().any(|i| i.code == "sideways");
    if f.width > 0 && !sideways && ((tall(f.width, f.height) && wide(project.0, project.1)) || (wide(f.width, f.height) && tall(project.0, project.1))) {
        out.push(issue("shape", Some(ClipFix::MakeVertical), false));
    }

    if !f.pictures.is_empty() {
        let mean = median(f.pictures.iter().map(|p| p.mean).collect());
        let bright = median(f.pictures.iter().map(|p| p.bright).collect());
        if mean < DARK_MEAN && bright < DARK_BRIGHT {
            out.push(issue("dark", Some(ClipFix::Brighten), mean < DARK_MEAN / 3.0));
        }
    }

    if f.shake.is_some_and(|s| s > SHAKY) {
        out.push(issue("shaky", Some(ClipFix::Steady), false));
    }

    if let Some(s) = f.sound {
        if s.clipped > CLIPPED_SHARE {
            // Nothing brings back sound that hit the top: film it again.
            out.push(issue("distorted", None, true));
        } else if let Some(l) = s.lufs.filter(|l| *l < QUIET_LUFS) {
            let volume = 10f32.powf((LOUDER_TO - l) / 20.0).clamp(1.0, MAX_VOLUME);
            out.push(issue("quiet", Some(ClipFix::Louder { volume: (volume * 100.0).round() / 100.0 }), volume >= MAX_VOLUME));
        }
    }

    let seen = f.faces_upright.max(1);
    if f.faces_upright >= 2 && f.faces_cut * 2 > seen {
        out.push(issue("faceCut", None, true));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::Time;

    fn flat(w: u32, h: u32, rgb: [u8; 3]) -> RgbaFrame {
        let data = (0..w * h).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect();
        RgbaFrame { width: w, height: h, data, time: Time::ZERO }
    }

    fn sine(amp: f32, seconds: f32, rate: u32) -> Vec<f32> {
        (0..(seconds * rate as f32) as usize)
            .flat_map(|i| {
                let v = (amp * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate as f32).sin()).clamp(-1.0, 1.0);
                [v, v]
            })
            .collect()
    }

    fn facts(pictures: Vec<PictureStats>) -> ClipFacts {
        ClipFacts { width: 1080, height: 1920, pictures, ..ClipFacts::default() }
    }

    #[test]
    fn brightness_of_pictures() {
        let s = picture_stats(&flat(16, 16, [255, 255, 255]));
        assert!((s.mean - 1.0).abs() < 0.01 && (s.bright - 1.0).abs() < 0.01);
        let s = picture_stats(&flat(16, 16, [20, 20, 20]));
        assert!(s.mean < 0.1 && s.bright < 0.1);
        // A dark room with a lamp: dark on average, but bright parts.
        let mut f = flat(10, 10, [10, 10, 10]);
        for p in f.data.as_chunks_mut::<4>().0.iter_mut().take(10) {
            p[..3].copy_from_slice(&[250, 250, 250]);
        }
        let s = picture_stats(&f);
        assert!(s.mean < 0.16 && s.bright > 0.9, "{s:?}");
    }

    #[test]
    fn dark_clips_are_flagged_and_lit_ones_are_not() {
        let dark = facts(vec![picture_stats(&flat(8, 8, [25, 25, 30])); 5]);
        let issues = clip_issues(&dark, (1080, 1920));
        assert_eq!(issues[0].code, "dark");
        assert_eq!(issues[0].fix, Some(ClipFix::Brighten));
        assert!(!issues[0].film_again);
        // Nearly black: brighten, and say to film with more light.
        let black = facts(vec![picture_stats(&flat(8, 8, [4, 4, 4])); 5]);
        assert!(clip_issues(&black, (1080, 1920))[0].film_again);
        let lit = facts(vec![picture_stats(&flat(8, 8, [140, 120, 110])); 5]);
        assert!(clip_issues(&lit, (1080, 1920)).is_empty());
        // One dark frame out of five (a cut to black) is not a dark clip.
        let mut mixed = vec![picture_stats(&flat(8, 8, [140, 120, 110])); 4];
        mixed.push(picture_stats(&flat(8, 8, [0, 0, 0])));
        assert!(clip_issues(&facts(mixed), (1080, 1920)).is_empty());
    }

    #[test]
    fn shake_measured_on_a_jittery_path() {
        use qassa_engine::steady::shakiness;
        // Hand-held jitter of ±1.5% every frame, on a slow pan.
        let n = 90;
        let jitter = |i: usize| [0.015, -0.01, 0.012, -0.015, 0.005][i % 5];
        let px: Vec<f32> = (0..n).map(|i| i as f32 * 0.001 + jitter(i)).collect();
        let py: Vec<f32> = (0..n).map(|i| jitter(i + 2)).collect();
        let shaky = shakiness(&px, &py);
        assert!(shaky > SHAKY, "{shaky}");
        // A smooth pan is not shake.
        let pan: Vec<f32> = (0..n).map(|i| i as f32 * 0.002).collect();
        let still = vec![0.0; n];
        assert!(shakiness(&pan, &still) < SHAKY / 4.0);
        let mut f = facts(vec![]);
        f.shake = Some(shaky);
        assert_eq!(clip_issues(&f, (1080, 1920))[0].fix, Some(ClipFix::Steady));
    }

    #[test]
    fn shake_measured_on_real_moved_frames() {
        use qassa_engine::steady::{moved_between, shakiness};
        // A textured picture, its content moved by (ox, oy) pixels.
        let scene = |ox: f32, oy: f32| {
            let (w, h) = (192u32, 108u32);
            let data = (0..w * h)
                .flat_map(|i| {
                    let (x, y) = ((i % w) as f32 - ox, (i / w) as f32 - oy);
                    let v = (128.0 + 60.0 * (x * 0.21).sin() * (y * 0.17).cos() + 40.0 * ((x + 2.0 * y) * 0.07).sin()) as u8;
                    [v, v, v, 255]
                })
                .collect();
            RgbaFrame { width: w, height: h, data, time: Time::ZERO }
        };
        let offsets = [0.0, 3.0, -2.0, 4.0, -3.0, 2.5, -1.0, 3.5, -2.5, 1.0, -3.0, 2.0];
        let frames: Vec<RgbaFrame> = offsets.iter().map(|&o| scene(o, -o * 0.5)).collect();
        let (mut x, mut y) = (0.0, 0.0);
        let (mut px, mut py) = (vec![0.0], vec![0.0]);
        for w in frames.windows(2) {
            let (dx, dy) = moved_between(&w[0], &w[1]);
            x += dx;
            y += dy;
            px.push(x);
            py.push(y);
        }
        assert!((px[1] - 3.0 / 192.0).abs() < 0.003, "{px:?}");
        assert!(shakiness(&px, &py) > SHAKY);
        let calm: Vec<RgbaFrame> = (0..12).map(|i| scene(i as f32 * 0.3, 0.0)).collect();
        let (mut x, mut px) = (0.0, vec![0.0]);
        for w in calm.windows(2) {
            x += moved_between(&w[0], &w[1]).0;
            px.push(x);
        }
        assert!(shakiness(&px, &vec![0.0; px.len()]) < SHAKY / 2.0);
    }

    #[test]
    fn quiet_and_distorted_sound() {
        let rate = 16_000;
        // About -46 LUFS: too quiet; the fix turns it up as far as the slider goes.
        let quiet = sound_stats(&sine(0.007, 3.0, rate), rate);
        assert!(quiet.lufs.unwrap() < QUIET_LUFS, "{quiet:?}");
        let mut f = facts(vec![]);
        f.sound = Some(quiet);
        let i = &clip_issues(&f, (1080, 1920))[0];
        assert_eq!((i.code.as_str(), i.fix.clone()), ("quiet", Some(ClipFix::Louder { volume: MAX_VOLUME })));
        // A bit quiet (-34): turned up, within the slider.
        let soft = sound_stats(&sine(0.02, 3.0, rate), rate);
        f.sound = Some(soft);
        match &clip_issues(&f, (1080, 1920))[0].fix {
            Some(ClipFix::Louder { volume }) => assert!(*volume > 1.0 && *volume <= MAX_VOLUME, "{volume}"),
            other => panic!("{other:?}"),
        }
        // Normal speech level: nothing to say.
        f.sound = Some(sound_stats(&sine(0.3, 3.0, rate), rate));
        assert!(clip_issues(&f, (1080, 1920)).is_empty());
        // Too hot: the tops are cut flat. Film again, with the reason.
        let hot = sound_stats(&sine(1.6, 3.0, rate), rate);
        assert!(hot.clipped > CLIPPED_SHARE && hot.peak >= 0.99);
        f.sound = Some(hot);
        let i = &clip_issues(&f, (1080, 1920))[0];
        assert_eq!((i.code.as_str(), i.fix.is_none(), i.film_again), ("distorted", true, true));
        // Silence has no loudness and is not "quiet speech".
        f.sound = Some(sound_stats(&vec![0.0; 32_000], rate));
        assert!(clip_issues(&f, (1080, 1920)).is_empty());
    }

    #[test]
    fn sideways_and_other_shape() {
        let mut f = facts(vec![]);
        f.width = 1920;
        f.height = 1080;
        f.faces_turned = vec![(90, 3), (270, 0)];
        let issues = clip_issues(&f, (1080, 1920));
        assert_eq!(issues.len(), 1, "sideways covers the shape: {issues:?}");
        assert_eq!(issues[0].fix, Some(ClipFix::Turn { rotate: 90 }));
        // An upright face somewhere: not sideways, just the other shape.
        f.faces_upright = 2;
        let issues = clip_issues(&f, (1080, 1920));
        assert_eq!(issues.iter().map(|i| i.code.as_str()).collect::<Vec<_>>(), ["shape"]);
        assert_eq!(issues[0].fix, Some(ClipFix::MakeVertical));
        // Same shape as the video: fine.
        assert!(clip_issues(&f, (1920, 1080)).is_empty());
        // A tall clip in a wide video.
        let tall = ClipFacts { width: 1080, height: 1920, ..ClipFacts::default() };
        assert_eq!(clip_issues(&tall, (1920, 1080))[0].code, "shape");
        // Square videos take either.
        assert!(clip_issues(&tall, (1080, 1080)).is_empty());
    }

    #[test]
    fn faces_found_by_turning_and_cut_at_the_edge() {
        // Turning moves a top-left dot where a clockwise turn should.
        let mut f = flat(4, 2, [0, 0, 0]);
        f.data[..3].copy_from_slice(&[255, 0, 0]);
        let t = turned(&f, 90);
        assert_eq!((t.width, t.height), (2, 4));
        assert_eq!(t.data[4], 255, "top-left goes to top-right (pixel 1)");
        let back = turned(&turned(&t, 90), 180);
        assert_eq!(back.data, f.data);

        assert!(touches_edge([0.0, 0.3, 0.2, 0.2]));
        assert!(touches_edge([0.4, 0.85, 0.2, 0.15]));
        assert!(!touches_edge([0.4, 0.3, 0.2, 0.2]));
        let mut c = facts(vec![]);
        c.faces_upright = 4;
        c.faces_cut = 3;
        let i = &clip_issues(&c, (1080, 1920))[0];
        assert_eq!((i.code.as_str(), i.film_again), ("faceCut", true));
        c.faces_cut = 1;
        assert!(clip_issues(&c, (1080, 1920)).is_empty());
    }
}
