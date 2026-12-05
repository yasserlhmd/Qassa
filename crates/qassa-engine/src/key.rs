//! Green screen: taking a plain-coloured background out by its colour.
//!
//! Each pixel is judged by how far the screen's own channel (green for a
//! green screen, blue for blue) stands above the other two, as a share of
//! its brightness. That share stays the same in the screen's shadows and
//! bright patches, so they go too, while skin, hair and clothes, where the
//! channel does not stand out, stay. Edges fade over a band, and the
//! screen's colour that bounces onto the person (spill) is taken off.

use qassa_matte::Mask;
use qassa_media::RgbaFrame;
use qassa_timeline::GreenScreen;

/// How much of each pixel stays (255 the person, 0 the screen), the same
/// size as the frame. The frame's colours lose the screen's tint.
pub fn take_out(frame: &mut RgbaFrame, k: &GreenScreen) -> Mask {
    let [kr, kg, kb] = k.rgb();
    let main = if kg >= kb && kg >= kr {
        1
    } else if kb >= kr {
        2
    } else {
        0
    };
    let (o0, o1) = [(1, 2), (0, 2), (0, 1)][main];
    let s = k.strength.clamp(0.0, 1.0);
    // Below `opaque` the pixel is all person, above `clear` all screen.
    let opaque = 0.4 - 0.25 * s;
    let clear = opaque + 0.2;
    let mut alpha = Vec::with_capacity((frame.width * frame.height) as usize);
    for px in frame.data.as_chunks_mut::<4>().0.iter_mut() {
        let v = px[main] as f32;
        let rest = px[o0].max(px[o1]) as f32;
        let share = if v > 0.0 { (v - rest) / v } else { 0.0 };
        let t = ((share - opaque) / (clear - opaque)).clamp(0.0, 1.0);
        // Near-black pixels have no colour to judge by: they stay.
        let t = t * t * (3.0 - 2.0 * t) * (v / 40.0).min(1.0);
        alpha.push(((1.0 - t) * 255.0).round() as u8);
        // Spill: the screen's channel brought down to the others, fully
        // where the pixel leans as far as the edge band, less below it.
        if share > 0.0 {
            let take = (share / opaque).min(1.0);
            px[main] = (v - (v - rest) * take).round() as u8;
        }
    }
    Mask { width: frame.width, height: frame.height, alpha }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(pixels: &[[u8; 3]]) -> RgbaFrame {
        RgbaFrame { width: pixels.len() as u32, height: 1, data: pixels.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(), time: Default::default() }
    }

    #[test]
    fn the_screen_goes_and_the_person_stays() {
        let screen = [0, 177, 64];
        let shadow = [0, 90, 35];
        let lit = [60, 230, 110];
        let skin = [224, 172, 140];
        let dark_hair = [30, 25, 20];
        let blue_shirt = [40, 70, 200];
        let white = [250, 250, 250];
        let mut f = frame(&[screen, shadow, lit, skin, dark_hair, blue_shirt, white]);
        let m = take_out(&mut f, &GreenScreen::green());
        assert_eq!(&m.alpha[..3], &[0, 0, 0], "screen, its shadow and its bright patch go: {:?}", m.alpha);
        assert!(m.alpha[3..].iter().all(|&a| a == 255), "the person stays: {:?}", m.alpha);
        // Skin keeps its colour.
        assert_eq!(&f.data[12..15], &skin);
    }

    #[test]
    fn edges_are_soft_and_lose_the_green_tint() {
        // Half screen, half skin: an edge pixel.
        let edge = [112, 175, 102];
        let mut f = frame(&[edge]);
        let m = take_out(&mut f, &GreenScreen::green());
        assert!(m.alpha[0] > 0 && m.alpha[0] < 255, "partly kept: {}", m.alpha[0]);
        assert!(f.data[1] <= f.data[0].max(f.data[2]), "no green cast left: {:?}", &f.data[..3]);
    }

    #[test]
    fn a_blue_screen_works_the_same_way() {
        let k = GreenScreen { color: "#0047bb".into(), strength: 0.5 };
        let mut f = frame(&[[0, 71, 187], [224, 172, 140], [0, 177, 64]]);
        let m = take_out(&mut f, &k);
        assert_eq!(m.alpha, vec![0, 255, 255]);
    }

    #[test]
    fn more_strength_takes_a_wider_range() {
        let off_green = [70, 160, 90];
        let weak = take_out(&mut frame(&[off_green]), &GreenScreen { strength: 0.0, ..GreenScreen::green() }).alpha[0];
        let strong = take_out(&mut frame(&[off_green]), &GreenScreen { strength: 1.0, ..GreenScreen::green() }).alpha[0];
        assert!(strong < weak, "{strong} vs {weak}");
    }
}
