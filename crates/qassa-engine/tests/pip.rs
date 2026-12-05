//! Picture in picture and split screen.

use qassa_engine::Engine;
use qassa_timeline::{Command, Corner, Place, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn colour_clip(name: &str, colour: &str, size: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.mp4"));
    if !path.exists() {
        let tmp = path.with_file_name(format!("part-{}-{:?}-{name}.mp4", std::process::id(), std::thread::current().id()));
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &format!("color=c={colour}:size={size}:rate=30:duration=2")])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

fn engine() -> Engine {
    let settings = qassa_timeline::Settings { width: 640, height: 360, ..Default::default() };
    let mut e = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    e.import(&[colour_clip("pip-red", "red", "640x360")]).unwrap();
    e
}

fn px(f: &qassa_media::RgbaFrame, x: f32, y: f32) -> [u8; 3] {
    let (x, y) = ((x * f.width as f32) as usize, (y * f.height as f32) as usize);
    let i = (y * f.width as usize + x) * 4;
    [f.data[i], f.data[i + 1], f.data[i + 2]]
}

fn blue(c: [u8; 3]) -> bool {
    c[2] > 180 && c[0] < 80
}
fn red(c: [u8; 3]) -> bool {
    c[0] > 180 && c[2] < 80
}

#[test]
fn a_video_on_top_sits_small_in_the_corner() {
    let mut e = engine();
    let clip = e.add_on_top(colour_clip("pip-blue", "blue", "320x180"), Time::ZERO).unwrap();
    let tl = e.timeline();
    assert_eq!(tl.tracks[0].name, "On top");
    let l = tl.clip(&clip).unwrap().layout.unwrap();
    assert!(l.x > 0.5 && l.y > 0.5 && l.w < 0.5, "{l:?}");
    // Same shape as the video.
    assert!(((l.w * 640.0) / (l.h * 360.0) - 16.0 / 9.0).abs() < 0.05);
    let f = e.render_frame(Time::from_seconds(0.5), 640, 360).unwrap();
    assert!(blue(px(&f, l.x + l.w / 2.0, l.y + l.h / 2.0)), "box is blue");
    assert!(red(px(&f, 0.25, 0.25)), "main video still shows");
    // A white edge just outside the box.
    let edge = px(&f, l.x - 1.0 / 640.0, l.y + l.h / 2.0);
    assert!(edge.iter().all(|c| *c > 200), "{edge:?}");
    assert_eq!(e.editor().undo_label(), Some("Picture in picture"));
    assert!(e.undo());
    assert!(e.timeline().tracks.iter().all(|t| t.name != "On top"));
}

#[test]
fn corners_and_back_to_full_frame() {
    let mut e = engine();
    let clip = e.add_on_top(colour_clip("pip-blue", "blue", "320x180"), Time::ZERO).unwrap();
    e.execute(&Command::Place { clips: vec![clip.clone()], place: Place::Corner { corner: Corner::TopLeft, size: 0.3 } }).unwrap();
    let l = e.timeline().clip(&clip).unwrap().layout.unwrap();
    assert!(l.x < 0.1 && l.y < 0.1);
    e.execute(&Command::Place { clips: vec![clip.clone()], place: Place::Full }).unwrap();
    assert!(e.timeline().clip(&clip).unwrap().layout.is_none());
    let f = e.render_frame(Time::from_seconds(0.5), 640, 360).unwrap();
    assert!(blue(px(&f, 0.25, 0.25)), "the top video fills the frame");
    assert_eq!(e.editor().undo_label(), Some("Full frame"));
}

#[test]
fn split_screen_shares_the_frame() {
    let mut e = engine();
    let main = e.timeline().tracks.iter().find(|t| t.name == "Video 1").unwrap().clips[0].id.clone();
    let top = e.add_on_top(colour_clip("pip-blue", "blue", "320x180"), Time::ZERO).unwrap();
    e.execute(&Command::Place { clips: vec![top.clone(), main.clone()], place: Place::Split }).unwrap();
    let f = e.render_frame(Time::from_seconds(0.5), 640, 360).unwrap();
    assert!(blue(px(&f, 0.25, 0.5)), "left half shows the first clip");
    assert!(red(px(&f, 0.75, 0.5)), "right half shows the second");
    assert!(e.execute(&Command::Place { clips: vec![top.clone()], place: Place::Split }).is_err(), "split needs two clips");
    assert!(e.execute(&Command::Place { clips: vec![main.clone(), main.clone()], place: Place::Split }).is_err(), "one on top of the other");
}

#[test]
fn layouts_are_checked_and_saved() {
    use qassa_timeline::Layout;
    assert!(Layout { x: 0.8, y: 0.0, w: 0.5, h: 0.5, round: 0.0, border: false }.validate().is_err());
    assert!(Layout::half(false, true).validate().is_ok());
    assert!(Layout::corner(Corner::BottomRight, 0.35, 9.0 / 16.0, 1080, 1920).validate().is_ok());
    let mut e = engine();
    let clip = e.add_on_top(colour_clip("pip-blue", "blue", "320x180"), Time::ZERO).unwrap();
    let json = serde_json::to_string(e.timeline()).unwrap();
    let back: qassa_timeline::Timeline = serde_json::from_str(&json).unwrap();
    assert_eq!(back.clip(&clip).unwrap().layout, e.timeline().clip(&clip).unwrap().layout);
}

#[test]
fn boxes_fit_again_in_another_shape() {
    use qassa_timeline::{Corner, Layout};
    // Split side by side in 16:9 turns into top and bottom in 9:16.
    let mut tl = qassa_timeline::Timeline::default();
    tl.settings.width = 1920;
    tl.settings.height = 1080;
    let left = Layout::half(true, true);
    assert_eq!(left.refit((1920, 1080), (1080, 1920)), Layout::half(true, false));
    assert_eq!(Layout::half(false, true).refit((1920, 1080), (1080, 1920)), Layout::half(false, false));
    // A corner box keeps its corner and its picture's shape.
    let pip = Layout::corner(Corner::BottomRight, 0.35, 16.0 / 9.0, 1920, 1080);
    let tall = pip.refit((1920, 1080), (1080, 1920));
    assert!(tall.x + tall.w / 2.0 > 0.5 && tall.y + tall.h / 2.0 > 0.5, "still bottom right: {tall:?}");
    let aspect = |l: &Layout, w: f32, h: f32| (l.w * w) / (l.h * h);
    assert!((aspect(&tall, 1080.0, 1920.0) - 16.0 / 9.0).abs() < 0.05);
    tall.validate().unwrap();
    tl.reshape(1080, 1920);
    assert_eq!((tl.settings.width, tl.settings.height), (1080, 1920));
}
