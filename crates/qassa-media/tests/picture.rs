//! Phone videos show upright, HDR videos show in normal colours, and HD
//! video uses HD colours.

use qassa_media::{probe, VideoDecoder};
use qassa_timeline::Time;
use std::path::PathBuf;
use std::process::Command;

fn make(name: &str, args: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-media-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let ok = Command::new("ffmpeg").args(["-y", "-loglevel", "error"]).args(args).arg(&path).status().expect("ffmpeg runs").success();
    assert!(ok, "ffmpeg made {name}");
    path
}

fn pixel(f: &qassa_media::RgbaFrame, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * f.width + x) * 4) as usize;
    [f.data[i], f.data[i + 1], f.data[i + 2]]
}

#[test]
fn a_phone_video_filmed_upright_shows_upright() {
    // Stored 320 x 180, red on the left; the phone says "turn 90° clockwise".
    let flat = make(
        "flat.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:size=320x180:d=1",
            "-vf",
            "drawbox=x=0:y=0:w=160:h=180:color=red@1:t=fill",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ],
    );
    let flat = flat.to_str().unwrap().to_owned();
    let turned = make("turned.mp4", &["-display_rotation:v:0", "-90", "-i", &flat, "-c", "copy"]);
    let info = probe(&turned).unwrap();
    assert_eq!((info.width, info.height), (180, 320));
    let mut d = VideoDecoder::open(&turned).unwrap();
    assert_eq!(d.source_size(), (180, 320));
    let f = d.frame_at(Time::from_seconds(0.5), 90, 160).unwrap();
    assert_eq!((f.width, f.height), (90, 160));
    let top = pixel(&f, 45, 10);
    let bottom = pixel(&f, 45, 150);
    assert!(top[0] > 200 && top[2] < 60, "red on top: {top:?}");
    assert!(bottom[2] > 200 && bottom[0] < 60, "blue at the bottom: {bottom:?}");
}

#[test]
fn hdr_from_an_iphone_is_brought_to_normal_colours() {
    // HLG at about three quarters of the signal is HDR's paper white: it
    // should show as a light, neutral grey, not dim and washed out.
    let hlg = make(
        "hlg.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0xC0C0C0:size=320x180:d=1",
            "-c:v",
            "libx264",
            "-profile:v",
            "high10",
            "-pix_fmt",
            "yuv420p10le",
            "-color_trc",
            "arib-std-b67",
            "-color_primaries",
            "bt2020",
            "-colorspace",
            "bt2020nc",
        ],
    );
    let mut d = VideoDecoder::open(&hlg).unwrap();
    let f = d.frame_at(Time::from_seconds(0.5), 160, 90).unwrap();
    let [r, g, b] = pixel(&f, 80, 45);
    assert!(r > 190 && g > 190 && b > 190, "light grey: {r} {g} {b}");
    assert!(r.abs_diff(g) < 12 && g.abs_diff(b) < 12, "neutral: {r} {g} {b}");
}

#[test]
fn hd_video_uses_hd_colours() {
    // Pure red tagged BT.709: decoded with SD maths it turns orange-ish.
    let red = make(
        "red709.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:size=1280x720:d=1",
            "-vf",
            "scale=out_color_matrix=bt709",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
        ],
    );
    let mut d = VideoDecoder::open(&red).unwrap();
    let f = d.frame_at(Time::from_seconds(0.5), 320, 180).unwrap();
    let [r, g, b] = pixel(&f, 160, 90);
    assert!(r > 235 && g < 25 && b < 25, "pure red: {r} {g} {b}");
}
