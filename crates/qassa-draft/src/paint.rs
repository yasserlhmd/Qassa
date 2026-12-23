//! The painted backgrounds of a draft: soft lights on a dark colour, placed
//! differently on every card so each one is its own scene.

use qassa_media::RgbaFrame;
use qassa_timeline::Time;

type Rgb = [u8; 3];

/// Colours to pick from: the dark base and its two lights, all dark enough
/// for white words.
pub const LOOKS: [(Rgb, Rgb, Rgb); 6] = [
    ([18, 18, 48], [112, 58, 214], [34, 104, 214]),
    ([5, 38, 40], [16, 150, 118], [28, 98, 160]),
    ([20, 28, 16], [86, 116, 34], [18, 104, 96]),
    ([18, 19, 26], [72, 80, 118], [112, 84, 58]),
    ([6, 26, 54], [14, 150, 172], [58, 82, 214]),
    ([36, 12, 44], [150, 34, 128], [70, 54, 200]),
];

/// The icon colour that goes with each of [`LOOKS`].
pub const ACCENTS: [&str; 6] = ["#ffd166", "#9df3c4", "#f4f1a6", "#ffc46b", "#8ef0ff", "#ffb3d6"];

/// Where the two lights sit (across, down) and how far they reach, card by card.
const LIGHTS: [[(f32, f32, f32); 2]; 6] = [
    [(0.12, 0.10, 0.75), (0.95, 0.88, 0.80)],
    [(0.92, 0.18, 0.80), (0.05, 0.70, 0.70)],
    [(0.50, 0.02, 0.70), (0.55, 1.00, 0.75)],
    [(0.05, 0.45, 0.75), (0.98, 0.30, 0.65)],
    [(0.85, 0.95, 0.85), (0.15, 0.20, 0.60)],
    [(0.20, 0.92, 0.80), (0.80, 0.06, 0.70)],
];

/// Scatters the rounding so a slow fade shows no bands.
const SCATTER: [[f32; 4]; 4] = [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];

/// The background of card `card` in the colours `look`, `w` by `h`.
pub fn backdrop(w: u32, h: u32, look: usize, card: usize) -> RgbaFrame {
    let (base, one, two) = LOOKS[look % LOOKS.len()];
    let lights = LIGHTS[(card + look) % LIGHTS.len()];
    let long = w.max(h).max(1) as f32;
    let mut data = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let glow = |(lx, ly, reach): (f32, f32, f32)| {
                let (dx, dy) = ((x as f32 - lx * w as f32) / long, (y as f32 - ly * h as f32) / long);
                let near = (1.0 - (dx * dx + dy * dy) / (reach * reach)).max(0.0);
                near * near * near * 0.85
            };
            let (a, b) = (glow(lights[0]), glow(lights[1]));
            let scatter = (SCATTER[(y % 4) as usize][(x % 4) as usize] + 0.5) / 16.0;
            for i in 0..3 {
                let first = base[i] as f32 + (one[i] as f32 - base[i] as f32) * a;
                let both = first + (two[i] as f32 - first) * b;
                data.push((both + scatter).clamp(0.0, 255.0) as u8);
            }
            data.push(255);
        }
    }
    RgbaFrame { width: w, height: h, data, time: Time::ZERO }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_is_dark_enough_for_white_words_and_no_two_cards_are_alike() {
        // White on a colour reads (3 to 1, big words) below this luminance.
        let limit = 1.05 / 3.0 - 0.05;
        let linear = |c: u8| (c as f32 / 255.0).powf(2.2);
        for look in 0..LOOKS.len() {
            let cards: Vec<_> = (0..3).map(|c| backdrop(27, 48, look, c).data).collect();
            assert!(cards[0] != cards[1] && cards[1] != cards[2]);
            for px in cards.iter().flat_map(|d| d.as_chunks::<4>().0) {
                let l = 0.2126 * linear(px[0]) + 0.7152 * linear(px[1]) + 0.0722 * linear(px[2]);
                assert!(l < limit, "look {look} is too bright: {px:?}");
            }
        }
    }
}
