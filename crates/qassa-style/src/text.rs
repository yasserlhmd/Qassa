//! Words on screen, roughly: captions and titles are drawn as light (or
//! yellow) letters with a dark outline or shadow, so rows of the frame full
//! of light pixels sitting right next to dark ones are rows of text. Good
//! enough to tell where captions sit, how big they are, whether a word is
//! picked out in colour, and whether the video opens on a hook title.
//! Nothing is read: no letters are recognised, so no words are kept.

/// Text found in one frame, by third of the frame (top, middle, bottom):
/// the part of the frame's height covered by text rows, and how many of
/// the text pixels were yellow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameText {
    pub bands: [f32; 3],
    pub yellow: f32,
}

fn bright(p: &[u8]) -> bool {
    p[0] > 205 && p[1] > 205 && p[2] > 205
}

fn yellow(p: &[u8]) -> bool {
    p[0] > 200 && p[1] > 170 && p[2] < 100
}

fn dark(p: &[u8]) -> bool {
    (p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) >> 8 < 60
}

pub fn find_text(w: u32, h: u32, data: &[u8]) -> FrameText {
    let (w, h) = (w as usize, h as usize);
    if w < 8 || h < 8 || data.len() < w * h * 4 {
        return FrameText::default();
    }
    let px = |x: usize, y: usize| &data[(y * w + x) * 4..(y * w + x) * 4 + 4];
    let mut rows = vec![false; h];
    let (mut letters, mut yellows) = (0usize, 0usize);
    for y in 2..h - 2 {
        let mut count = 0;
        for x in 2..w - 2 {
            let p = px(x, y);
            let (b, yl) = (bright(p), yellow(p));
            if !(b || yl) {
                continue;
            }
            let edged = [(x - 2, y), (x + 2, y), (x, y - 2), (x, y + 2)].iter().any(|&(a, c)| dark(px(a, c)));
            if edged {
                count += 1;
                if yl {
                    yellows += 1;
                }
            }
        }
        // Letters: several edged pixels in the row, but not a whole bright stripe.
        if count * 25 > w && count * 2 < w {
            rows[y] = true;
            letters += count;
        }
    }
    let mut bands = [0f32; 3];
    for (y, &r) in rows.iter().enumerate() {
        if r {
            bands[(y * 3 / h).min(2)] += 1.0 / h as f32;
        }
    }
    FrameText { bands, yellow: if letters > 0 { yellows as f32 / letters as f32 } else { 0.0 } }
}

/// What the words on screen add up to over the video.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextSummary {
    /// Which third the captions sit in (0 top, 1 middle, 2 bottom), if there are captions.
    pub captions: Option<usize>,
    /// Part of the frame's height the caption rows take.
    pub height: f32,
    /// A word is picked out in yellow.
    pub yellow: bool,
    /// Captions come and go often (a new caption every word or two).
    pub lively: bool,
    /// Text near the top or middle in the first seconds.
    pub hook: bool,
}

/// Summarises text found in frames `(seconds, text)`.
pub fn summarise(frames: &[(f64, FrameText)]) -> TextSummary {
    let mut s = TextSummary::default();
    if frames.is_empty() {
        return s;
    }
    let has = |t: &FrameText, b: usize| t.bands[b] > 0.025;
    // After the opening, so a hook title doesn't count as captions.
    let body: Vec<&FrameText> = frames.iter().filter(|(t, _)| *t >= 3.0).map(|(_, f)| f).collect();
    let body: Vec<&FrameText> = if body.len() >= 4 { body } else { frames.iter().map(|(_, f)| f).collect() };
    let share = |b: usize| body.iter().filter(|f| has(f, b)).count() as f32 / body.len() as f32;
    let best = (0..3).max_by(|&a, &b| share(a).total_cmp(&share(b))).unwrap_or(2);
    if share(best) >= 0.4 {
        s.captions = Some(best);
        let with: Vec<&&FrameText> = body.iter().filter(|f| has(f, best)).collect();
        s.height = with.iter().map(|f| f.bands[best]).sum::<f32>() / with.len() as f32;
        s.yellow = with.iter().filter(|f| f.yellow > 0.1).count() * 3 >= with.len();
        let changes = body.windows(2).filter(|w| (w[0].bands[best] - w[1].bands[best]).abs() > 0.01).count();
        s.lively = changes * 3 >= body.len();
    }
    let opening: Vec<&FrameText> = frames.iter().filter(|(t, _)| *t < 3.0).map(|(_, f)| f).collect();
    s.hook = !opening.is_empty() && opening.iter().filter(|f| has(f, 0) || (has(f, 1) && s.captions != Some(1))).count() * 2 >= opening.len();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey frame with outlined white "letters" in the given third.
    fn with_letters(band: usize) -> Vec<u8> {
        let (w, h) = (160usize, 90usize);
        let mut data = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let in_band = y >= band * 30 + 10 && y < band * 30 + 18 && (20..140).contains(&x);
                let v = if in_band {
                    if x % 6 < 2 {
                        255
                    } else {
                        10
                    }
                } else {
                    120
                };
                data[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        data
    }

    #[test]
    fn outlined_words_are_found_in_their_third() {
        let t = find_text(160, 90, &with_letters(2));
        assert!(t.bands[2] > 0.05 && t.bands[0] == 0.0, "{t:?}");
        let plain = find_text(160, 90, &vec![120; 160 * 90 * 4]);
        assert_eq!(plain.bands, [0.0; 3]);
        let frames: Vec<(f64, FrameText)> = (0..20).map(|i| (i as f64 * 0.5, if i < 6 { find_text(160, 90, &with_letters(0)) } else { t })).collect();
        let s = summarise(&frames);
        assert_eq!(s.captions, Some(2));
        assert!(s.hook);
    }
}
