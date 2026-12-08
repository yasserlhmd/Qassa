//! Getting a decoded picture right before anything else sees it: turned
//! the way the phone held it, in the colours the file meant (HD and HDR).

use ffmpeg_next as ff;
use std::sync::OnceLock;

/// How far to turn the picture clockwise so it shows upright: 0, 90, 180
/// or 270. Phones film sideways and store how they were held.
pub fn rotation(stream: &ff::format::stream::Stream) -> u32 {
    // SAFETY: reading the stream's own codec parameters, which live as long
    // as `stream`; the side data is only read, never kept.
    unsafe {
        let par = (*stream.as_ptr()).codecpar;
        if par.is_null() {
            return 0;
        }
        let data =
            ff::ffi::av_packet_side_data_get((*par).coded_side_data, (*par).nb_coded_side_data, ff::ffi::AVPacketSideDataType::AV_PKT_DATA_DISPLAYMATRIX);
        if data.is_null() || (*data).size < 36 {
            return 0;
        }
        let angle = ff::ffi::av_display_rotation_get((*data).data as *const i32);
        clockwise(angle)
    }
}

/// FFmpeg gives the angle counter-clockwise; the turn that undoes it is
/// clockwise, to the nearest quarter.
pub fn clockwise(ccw_degrees: f64) -> u32 {
    if !ccw_degrees.is_finite() {
        return 0;
    }
    let q = ((-ccw_degrees / 90.0).round() as i64).rem_euclid(4);
    (q * 90) as u32
}

/// Turns packed RGBA `w` x `h` clockwise by `degrees`; gives the new size.
pub fn rotate(data: &[u8], w: u32, h: u32, degrees: u32) -> (Vec<u8>, u32, u32) {
    let (w, h) = (w as usize, h as usize);
    let px = |x: usize, y: usize| &data[(y * w + x) * 4..(y * w + x) * 4 + 4];
    match degrees {
        90 | 270 => {
            let mut out = Vec::with_capacity(data.len());
            // New picture is h wide and w tall.
            for ny in 0..w {
                for nx in 0..h {
                    let (x, y) = if degrees == 90 { (ny, h - 1 - nx) } else { (w - 1 - ny, nx) };
                    out.extend_from_slice(px(x, y));
                }
            }
            (out, h as u32, w as u32)
        }
        180 => {
            let mut out = Vec::with_capacity(data.len());
            for p in data.as_chunks::<4>().0.iter().rev() {
                out.extend_from_slice(p);
            }
            (out, w as u32, h as u32)
        }
        _ => (data.to_vec(), w as u32, h as u32),
    }
}

/// The colour curve a frame was made with, when it is HDR.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hdr {
    /// Most HDR films and many phones (SMPTE ST 2084).
    Pq,
    /// iPhones and broadcast (ARIB STD-B67).
    Hlg,
}

pub fn hdr_of(trc: ff::color::TransferCharacteristic) -> Option<Hdr> {
    match trc {
        ff::color::TransferCharacteristic::SMPTE2084 => Some(Hdr::Pq),
        ff::color::TransferCharacteristic::ARIB_STD_B67 => Some(Hdr::Hlg),
        _ => None,
    }
}

/// The swscale matrix for a frame: what it says, else HD (BT.709) for
/// pictures 720 lines or taller and SD (BT.601) below.
pub fn sws_colorspace(space: ff::color::Space, height: u32, hdr: bool) -> i32 {
    use ff::color::Space;

    match space {
        Space::BT709 => ff::ffi::SWS_CS_ITU709,
        Space::BT2020NCL | Space::BT2020CL => ff::ffi::SWS_CS_BT2020,
        Space::BT470BG | Space::SMPTE170M => ff::ffi::SWS_CS_ITU601,
        Space::SMPTE240M => ff::ffi::SWS_CS_SMPTE240M,
        Space::FCC => ff::ffi::SWS_CS_FCC,
        _ if hdr => ff::ffi::SWS_CS_BT2020,
        _ if height >= 720 => ff::ffi::SWS_CS_ITU709,
        _ => ff::ffi::SWS_CS_ITU601,
    }
}

/// Tells swscale which matrix and range the source uses (it assumes SD
/// otherwise, which shifts the colours of HD video), and full range out.
pub fn set_colour(ctx: &mut ff::software::scaling::Context, colorspace: i32, full_range_in: bool) {
    // SAFETY: the context is valid for `&mut`; the coefficient tables are
    // static in libswscale.
    unsafe {
        let table = ff::ffi::sws_getCoefficients(colorspace);
        let out = ff::ffi::sws_getCoefficients(ff::ffi::SWS_CS_ITU709);
        ff::ffi::sws_setColorspaceDetails(ctx.as_mut_ptr(), table, full_range_in as i32, out, 1, 0, 1 << 16, 1 << 16);
    }
}

/// SDR white, in nits: where HDR's "paper white" lands (ITU-R BT.2408).
const SDR_WHITE: f32 = 203.0;
/// The brightest an HDR source is taken to reach, in nits.
const HDR_PEAK: f32 = 1000.0;

fn pq_to_nits(v: f32) -> f32 {
    let (m1, m2) = (0.159_301_76, 78.843_75);
    let (c1, c2, c3) = (0.835_937_5, 18.851_563, 18.6875);
    let p = v.max(0.0).powf(1.0 / m2);
    10000.0 * ((p - c1).max(0.0) / (c2 - c3 * p)).powf(1.0 / m1)
}

fn hlg_to_scene(v: f32) -> f32 {
    let (a, b, c) = (0.178_832_77, 0.284_668_92, 0.559_910_7);
    if v <= 0.5 {
        v * v / 3.0
    } else {
        (((v - c) / a).exp() + b) / 12.0
    }
}

/// Signal (0..65535) to light relative to SDR white, per curve.
fn curve(hdr: Hdr) -> &'static [f32] {
    static PQ: OnceLock<Vec<f32>> = OnceLock::new();
    static HLG: OnceLock<Vec<f32>> = OnceLock::new();
    let make = |f: fn(f32) -> f32| (0..65536).map(|i| f(i as f32 / 65535.0)).collect::<Vec<f32>>();
    match hdr {
        Hdr::Pq => PQ.get_or_init(|| make(|v| pq_to_nits(v) / SDR_WHITE)),
        // Scene light; the display step (OOTF) needs all three colours.
        Hdr::Hlg => HLG.get_or_init(|| make(hlg_to_scene)),
    }
}

/// Light (0..1) to an 8-bit BT.709 signal.
fn encode_709(l: f32) -> u8 {
    static LUT: OnceLock<Vec<u8>> = OnceLock::new();
    let lut = LUT.get_or_init(|| (0..4096).map(|i| ((i as f32 / 4095.0).powf(1.0 / 2.4) * 255.0).round() as u8).collect());
    lut[(l.clamp(0.0, 1.0) * 4095.0) as usize]
}

/// BT.2020 to BT.709 primaries, in linear light.
const TO_709: [[f32; 3]; 3] = [[1.6605, -0.5876, -0.0728], [-0.1246, 1.1329, -0.0083], [-0.0182, -0.1006, 1.1187]];

/// Below this, HDR light is shown as it is; above it, highlights roll off.
const KNEE: f32 = 0.75;

/// Brings HDR light down to SDR: unchanged up to the knee, then a smooth
/// roll-off that reaches white at the source's peak (applied to the
/// brightest colour, so hues stay put).
fn tone(x: f32, peak: f32) -> f32 {
    if x <= KNEE || peak <= 1.0 {
        return x.min(1.0);
    }
    let e = (x - KNEE) / (1.0 - KNEE);
    let top = (peak - KNEE) / (1.0 - KNEE);
    KNEE + (1.0 - KNEE) * (e * (1.0 + e / (top * top)) / (1.0 + e)).min(1.0)
}

/// HDR RGB (16 bits a colour, 4 a pixel, BT.2020, PQ or HLG) to SDR RGBA
/// 8-bit in BT.709, `w` x `h` with `stride` bytes per row.
pub fn tone_map(src: &[u8], stride: usize, w: u32, h: u32, hdr: Hdr) -> Vec<u8> {
    let lut = curve(hdr);
    let peak = HDR_PEAK / SDR_WHITE;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize {
        let row = &src[y * stride..y * stride + w as usize * 8];
        for p in row.as_chunks::<8>().0.iter() {
            let ch = |i: usize| lut[u16::from_le_bytes([p[i], p[i + 1]]) as usize];
            let (mut r, mut g, mut b) = (ch(0), ch(2), ch(4));
            if hdr == Hdr::Hlg {
                // HLG's display step: brighter scenes get more contrast.
                let ys = 0.2627 * r + 0.6780 * g + 0.0593 * b;
                let k = HDR_PEAK / SDR_WHITE * ys.max(1e-6).powf(0.2);
                r *= k;
                g *= k;
                b *= k;
            }
            let lr = TO_709[0][0] * r + TO_709[0][1] * g + TO_709[0][2] * b;
            let lg = TO_709[1][0] * r + TO_709[1][1] * g + TO_709[1][2] * b;
            let lb = TO_709[2][0] * r + TO_709[2][1] * g + TO_709[2][2] * b;
            let (lr, lg, lb) = (lr.max(0.0), lg.max(0.0), lb.max(0.0));
            let m = lr.max(lg).max(lb);
            let s = if m > 0.0 { tone(m, peak) / m } else { 0.0 };
            out.extend_from_slice(&[encode_709(lr * s), encode_709(lg * s), encode_709(lb * s), 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_angles_turn_the_right_way() {
        // A phone held upright stores -90 (turn 90 clockwise to show it).
        assert_eq!(clockwise(-90.0), 90);
        assert_eq!(clockwise(90.0), 270);
        assert_eq!(clockwise(180.0), 180);
        assert_eq!(clockwise(-180.0), 180);
        assert_eq!(clockwise(0.0), 0);
        assert_eq!(clockwise(f64::NAN), 0);
        // 2 x 1: red then blue.
        let px = [255, 0, 0, 255, 0, 0, 255, 255];
        let (cw, w, h) = rotate(&px, 2, 1, 90);
        assert_eq!((w, h), (1, 2));
        assert_eq!(&cw[..4], &[255, 0, 0, 255], "red on top after a clockwise turn");
        let (ccw, _, _) = rotate(&px, 2, 1, 270);
        assert_eq!(&ccw[..4], &[0, 0, 255, 255], "blue on top after a counter-clockwise turn");
        let (half, w, h) = rotate(&px, 2, 1, 180);
        assert_eq!((w, h, &half[..4]), (2, 1, &[0u8, 0, 255, 255][..]));
    }

    #[test]
    fn hdr_white_becomes_sdr_white_and_highlights_roll_off() {
        // PQ at 203 nits is about 0.58 of the signal: SDR white, near 255.
        let v = |nits: f32| {
            let (m1, m2, c1, c2, c3) = (0.159_301_76f32, 78.843_75f32, 0.835_937_5f32, 18.851_563f32, 18.6875f32);
            let y = (nits / 10000.0).powf(m1);
            ((c1 + c2 * y) / (1.0 + c3 * y)).powf(m2)
        };
        assert!((pq_to_nits(v(203.0)) - 203.0).abs() < 1.0);
        let px = |s: f32| {
            let c = ((s * 65535.0) as u16).to_le_bytes();
            [c[0], c[1], c[0], c[1], c[0], c[1], 255, 255]
        };
        let grey = |s: f32, hdr| tone_map(&px(s), 8, 1, 1, hdr)[0];
        let white = grey(v(203.0), Hdr::Pq);
        assert!(white > 200, "PQ paper white shows bright: {white}");
        assert!(grey(v(1000.0), Hdr::Pq) >= white);
        assert!(grey(v(10.0), Hdr::Pq) < 120, "shadows stay dark");
        // HLG: 0.75 of the signal is about paper white too.
        let hlg = grey(0.75, Hdr::Hlg);
        assert!((170..=255).contains(&hlg), "HLG white: {hlg}");
        assert!(grey(0.2, Hdr::Hlg) < hlg);
    }
}
