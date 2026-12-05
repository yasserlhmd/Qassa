//! Shots: where one shot ends and the next begins, found from how much
//! each small frame differs from the one before (the way FFmpeg's scene
//! detection works), with a threshold that follows how busy the video is.
//! Then how each cut looks: a straight cut, a fade, a dip to black, a white
//! flash or a blurred whip.

use qassa_timeline::TransitionKind;

/// Colour histogram bins per channel.
pub const BINS: usize = 16;

/// What is kept of one small frame: no picture, only numbers.
#[derive(Clone, Debug)]
pub struct Sample {
    /// Seconds into the video.
    pub t: f64,
    /// How different it is from the sample before (0 to 1).
    pub score: f32,
    /// How different it is from the sample three before, three after (0 to 1),
    /// with histograms only: big for a fade from one scene to another.
    pub far: f32,
    /// Mean brightness (0 to 1).
    pub luma: f32,
    /// Up-down detail over side-to-side detail: high when the picture is
    /// smeared sideways (a whip pan).
    pub smear: f32,
    /// Red, green and blue histograms, each adding up to 1.
    pub hist: [f32; BINS * 3],
}

/// A small frame's brightness plane.
pub struct Luma {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Luma {
    pub fn from_rgba(w: u32, h: u32, data: &[u8]) -> Luma {
        let px = data.as_chunks::<4>().0.iter().map(|p| ((p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) >> 8) as u8).collect();
        Luma { w: w as usize, h: h as usize, px }
    }

    pub fn mean(&self) -> f32 {
        self.px.iter().map(|&v| v as u64).sum::<u64>() as f32 / self.px.len().max(1) as f32 / 255.0
    }

    /// Mean difference from another frame of the same size (0 to 1).
    pub fn difference(&self, other: &Luma) -> f32 {
        if self.px.len() != other.px.len() || self.px.is_empty() {
            return 1.0;
        }
        self.px.iter().zip(&other.px).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32 / self.px.len() as f32 / 255.0
    }

    /// Up-down detail over side-to-side detail.
    pub fn smear(&self) -> f32 {
        let (mut dx, mut dy) = (0u64, 0u64);
        for y in 0..self.h.saturating_sub(1) {
            for x in 0..self.w.saturating_sub(1) {
                let p = self.px[y * self.w + x];
                dx += p.abs_diff(self.px[y * self.w + x + 1]) as u64;
                dy += p.abs_diff(self.px[(y + 1) * self.w + x]) as u64;
            }
        }
        (dy as f32 + 50.0) / (dx as f32 + 50.0)
    }
}

pub fn histogram(data: &[u8]) -> [f32; BINS * 3] {
    let mut h = [0f32; BINS * 3];
    let mut n = 0f32;
    for p in data.as_chunks::<4>().0 {
        for c in 0..3 {
            h[c * BINS + p[c] as usize * BINS / 256] += 1.0;
        }
        n += 1.0;
    }
    for v in h.iter_mut() {
        *v /= n.max(1.0);
    }
    h
}

/// How different two histograms are (0 to 1).
pub fn hist_distance(a: &[f32; BINS * 3], b: &[f32; BINS * 3]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / 6.0
}

/// One number for how different two frames are: brightness and colour both count.
pub fn score(luma_difference: f32, hist_distance: f32) -> f32 {
    0.5 * (luma_difference * 4.0).min(1.0) + 0.5 * hist_distance
}

pub(crate) fn median(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let m = values.len() / 2;
    if values.len() % 2 == 1 {
        values[m]
    } else {
        (values[m - 1] + values[m]) / 2.0
    }
}

/// Samples looked at on each side to judge how busy the video is there.
const WINDOW: usize = 12;

/// Straight cuts: the samples that differ from the one before far more
/// than their neighbours do. Each index `i` is a cut between `i - 1` and `i`.
pub fn find_cuts(samples: &[Sample], dt: f64) -> Vec<usize> {
    let n = samples.len();
    let min_gap = ((0.25 / dt).ceil() as usize).max(1);
    let mut cuts: Vec<usize> = Vec::new();
    for i in 1..n {
        let s = samples[i].score;
        let is_peak = s >= samples[i - 1].score && (i + 1 >= n || s >= samples[i + 1].score);
        if !is_peak || s < 0.08 {
            continue;
        }
        let mut around: Vec<f32> =
            (i.saturating_sub(WINDOW)..(i + WINDOW + 1).min(n)).filter(|&j| j + 1 < i || j > i + 1).filter(|&j| j > 0).map(|j| samples[j].score).collect();
        let med = median(&mut around.clone());
        let mut spread: Vec<f32> = around.iter_mut().map(|v| (*v - med).abs()).collect();
        let mad = median(&mut spread);
        let threshold = (med + (6.0 * mad).max(0.06)).max(0.08);
        if s <= threshold {
            continue;
        }
        match cuts.last() {
            Some(&last) if i - last < min_gap => {
                if s > samples[last].score {
                    *cuts.last_mut().unwrap() = i;
                }
            }
            _ => cuts.push(i),
        }
    }
    cuts
}

/// Gradual changes from one scene to another (fades and dips) that no
/// single pair of frames shows: (middle sample, how many samples it took).
pub fn find_gradual(samples: &[Sample], cuts: &[usize]) -> Vec<(usize, usize)> {
    let n = samples.len();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for i in 3..n.saturating_sub(3) {
        let far = samples[i].far;
        if far < 0.3 {
            continue;
        }
        let local_max = (i - 3..=i + 3).all(|j| samples[j].far <= far);
        let near_cut = cuts.iter().any(|&c| c + 4 >= i && c <= i + 4);
        let biggest_step = (i - 2..=i + 3).map(|j| samples[j].score).fold(0.0, f32::max);
        // A gradual change spreads over many small steps.
        if !local_max || near_cut || biggest_step > 0.6 * far.max(0.2) {
            continue;
        }
        let threshold = biggest_step * 0.3;
        let span = (i.saturating_sub(8)..(i + 9).min(n)).filter(|&j| samples[j].score > threshold.max(0.01)).count().max(2);
        if out.last().is_none_or(|&(last, _)| i > last + 4) {
            out.push((i, span));
        }
    }
    out
}

/// How a cut at sample `i` looks, and how long its transition lasts.
pub fn classify(samples: &[Sample], i: usize, gradual_span: Option<usize>, dt: f64) -> Option<(TransitionKind, f32)> {
    let n = samples.len();
    let mean = |a: usize, b: usize| -> f32 {
        let r: Vec<f32> = (a..b.min(n)).map(|j| samples[j].luma).collect();
        if r.is_empty() {
            samples[i.min(n - 1)].luma
        } else {
            r.iter().sum::<f32>() / r.len() as f32
        }
    };
    let reach = ((0.6 / dt).round() as usize).max(4);
    let before = mean(i.saturating_sub(reach + 4), i.saturating_sub(reach));
    let after = mean(i + reach, i + reach + 4);
    let near: Vec<usize> = (i.saturating_sub(reach)..(i + reach).min(n)).collect();
    let darkest = near.iter().map(|&j| samples[j].luma).fold(1.0, f32::min);
    let brightest = near.iter().map(|&j| samples[j].luma).fold(0.0, f32::max);
    let low = before.min(after);
    let high = before.max(after);
    // How long the picture stayed away from both shots' brightness.
    let span = |away: &dyn Fn(f32) -> bool| near.iter().filter(|&&j| away(samples[j].luma)).count().max(1) as f32 * dt as f32;
    if darkest < 0.08 && darkest < low * 0.5 {
        let secs = span(&|l| l < low * 0.5);
        return Some((TransitionKind::Dip, (secs * 2.0).clamp(0.2, 1.5)));
    }
    if brightest > 0.75 && brightest > high + 0.2 {
        return Some((TransitionKind::Flash, span(&|l| l > high + 0.1).clamp(0.15, 0.6)));
    }
    let mut calm: Vec<f32> =
        (i.saturating_sub(reach + 6)..i.saturating_sub(reach)).chain(i + reach..(i + reach + 6).min(n)).map(|j| samples[j].smear).collect();
    let usual = median(&mut calm).max(0.3);
    let smear = (i.saturating_sub(2)..(i + 2).min(n)).map(|j| samples[j].smear).fold(0.0, f32::max);
    if smear > usual * 2.0 && smear > 1.6 {
        return Some((TransitionKind::WhipPan, 0.4));
    }
    gradual_span.map(|span| (TransitionKind::Fade, (span as f32 * dt as f32).clamp(0.2, 1.5)))
}

/// Median shot length and cuts a minute, from where shots start.
pub fn pace(boundaries: &[f64], duration: f64) -> (f32, f32) {
    let mut edges = vec![0.0];
    edges.extend(boundaries.iter().copied().filter(|&b| b > 0.05 && b < duration - 0.05));
    edges.push(duration);
    let mut lengths: Vec<f32> = edges.windows(2).map(|w| (w[1] - w[0]) as f32).filter(|&l| l > 0.0).collect();
    // The first and last shots are often cut short by the clip's ends: they
    // only count when there is nothing else.
    if lengths.len() > 3 {
        lengths.remove(0);
        lengths.pop();
    }
    let shot = median(&mut lengths).max(0.1);
    let per_minute = if duration > 0.0 { boundaries.len() as f32 * 60.0 / duration as f32 } else { 0.0 };
    (shot, per_minute)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(t: f64, score: f32, luma: f32) -> Sample {
        Sample { t, score, far: 0.0, luma, smear: 1.0, hist: [0.0; BINS * 3] }
    }

    #[test]
    fn cuts_stand_out_from_a_busy_video() {
        let dt = 1.0 / 12.0;
        let mut s: Vec<Sample> = (0..120).map(|i| sample(i as f64 * dt, 0.03 + 0.01 * ((i * 7 % 5) as f32), 0.5)).collect();
        for i in [18, 36, 54, 90] {
            s[i].score = 0.5;
        }
        // Two peaks too close together count once.
        s[91].score = 0.45;
        assert_eq!(find_cuts(&s, dt), vec![18, 36, 54, 90]);
        let (shot, per_minute) = pace(&[1.5, 3.0, 4.5, 7.5], 10.0);
        assert!((shot - 1.5).abs() < 1e-4 || (shot - 3.0).abs() < 1e-4, "{shot}");
        assert!((per_minute - 24.0).abs() < 1e-3);
    }

    #[test]
    fn dips_flashes_and_whips_are_told_apart() {
        let dt = 1.0 / 12.0;
        let base: Vec<Sample> = (0..60).map(|i| sample(i as f64 * dt, 0.02, 0.5)).collect();
        let mut dip = base.clone();
        for j in 27..33 {
            dip[j].luma = 0.02;
        }
        assert_eq!(classify(&dip, 30, None, dt).map(|c| c.0), Some(TransitionKind::Dip));
        let mut flash = base.clone();
        for j in 29..31 {
            flash[j].luma = 0.98;
        }
        assert_eq!(classify(&flash, 30, None, dt).map(|c| c.0), Some(TransitionKind::Flash));
        let mut whip = base.clone();
        for j in 29..31 {
            whip[j].smear = 4.0;
        }
        assert_eq!(classify(&whip, 30, None, dt).map(|c| c.0), Some(TransitionKind::WhipPan));
        assert_eq!(classify(&base, 30, None, dt), None, "a straight cut");
        assert_eq!(classify(&base, 30, Some(6), dt).map(|c| c.0), Some(TransitionKind::Fade));
    }
}
