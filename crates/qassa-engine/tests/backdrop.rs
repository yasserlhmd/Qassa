//! Background removal end to end with the real model (QASSA_MATTE_MODEL, or
//! skipped when it is not there).
use qassa_engine::Engine;
use qassa_timeline::{Backdrop, Command, Time};
use std::path::PathBuf;
use std::process::Command as Proc;

fn player_video() -> Option<PathBuf> {
    let dir = std::env::temp_dir().join("qassa-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let jpg = dir.join("messi5.jpg");
    if !jpg.exists()
        && !Proc::new("curl")
            .args(["-sSfL", "-o"])
            .arg(&jpg)
            .arg("https://raw.githubusercontent.com/opencv/opencv/4.x/samples/data/messi5.jpg")
            .status()
            .is_ok_and(|s| s.success())
    {
        return None;
    }
    let mp4 = dir.join("player.mp4");
    if !mp4.exists() {
        assert!(Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-loop", "1", "-i"])
            .arg(&jpg)
            .args(["-t", "1", "-r", "10", "-vf", "scale=548:342,format=yuv420p", "-c:v", "libx264"])
            .arg(&mp4)
            .status()
            .unwrap()
            .success());
    }
    Some(mp4)
}

fn save_shot(f: &qassa_media::RgbaFrame, name: &str) {
    let Ok(dir) = std::env::var("QASSA_SHOTS") else { return };
    let raw = std::env::temp_dir().join(format!("{name}.rgba"));
    std::fs::write(&raw, &f.data).unwrap();
    Proc::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
        .arg(format!("{}x{}", f.width, f.height))
        .arg("-i")
        .arg(&raw)
        .arg(PathBuf::from(dir).join(format!("{name}.png")))
        .status()
        .unwrap();
}

fn px(f: &qassa_media::RgbaFrame, fx: f32, fy: f32) -> [u8; 3] {
    let (x, y) = ((fx * f.width as f32) as usize, (fy * f.height as f32) as usize);
    let i = (y * f.width as usize + x) * 4;
    [f.data[i], f.data[i + 1], f.data[i + 2]]
}

#[test]
fn the_background_behind_the_player_is_replaced() {
    let Ok(model) = std::env::var("QASSA_MATTE_MODEL") else {
        eprintln!("skipping: set QASSA_MATTE_MODEL");
        return;
    };
    let Some(video) = player_video() else { return };
    qassa_matte::set_cache_dir(std::env::temp_dir().join("qassa-engine-tests").join("masks"));
    // A frame the photo's shape, so it fills the picture.
    let settings = qassa_timeline::Settings { width: 1096, height: 684, ..Default::default() };
    let mut engine = Engine::new(qassa_timeline::Timeline { settings, ..Default::default() });
    let ids = engine.import(&[&video]).unwrap();
    let t = Time::from_seconds(0.5);
    let before = engine.render_frame(t, 548, 342).unwrap();
    engine.execute(&Command::SetBackdrop { clips: ids.clone(), backdrop: Some(Backdrop::Color { color: "#1fa2ff".into() }) }).unwrap();
    // Until the mask track is made the clip shows as it was.
    let asset = engine.timeline().assets.values().next().unwrap().clone();
    let _ = std::fs::remove_file(qassa_matte::mask_path(&asset));
    assert_eq!(engine.render_frame(t, 548, 342).unwrap().data, before.data);
    qassa_matte::prepare(&asset, model.as_ref(), &mut |_| true).unwrap();

    let blue = engine.render_frame(t, 548, 342).unwrap();
    save_shot(&blue, "backdrop-colour");
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() < 30);
    assert!(near(px(&blue, 0.08, 0.92), [0x1f, 0xa2, 0xff]), "grass became blue: {:?}", px(&blue, 0.08, 0.92));
    assert!(near(px(&blue, 0.44, 0.45), px(&before, 0.44, 0.45)), "the shirt stays");

    engine.execute(&Command::SetBackdrop { clips: ids.clone(), backdrop: Some(Backdrop::Blur) }).unwrap();
    let soft = engine.render_frame(t, 548, 342).unwrap();
    save_shot(&soft, "backdrop-blur");
    // The busy crowd behind is smoothed: neighbouring pixels differ far less.
    let busy = |f: &qassa_media::RgbaFrame| -> u64 {
        let w = f.width as usize;
        let mut d = 0u64;
        for y in 20..80 {
            for x in 360..520 {
                let i = (y * w + x) * 4;
                d += (f.data[i] as i64 - f.data[i + 4] as i64).unsigned_abs();
            }
        }
        d
    };
    assert!(busy(&soft) * 4 < busy(&before), "blurred {} vs sharp {}", busy(&soft), busy(&before));
    assert_eq!(engine.editor().undo_label(), Some("Remove background"));
    engine.execute(&Command::SetBackdrop { clips: ids, backdrop: None }).unwrap();
    assert_eq!(engine.render_frame(t, 548, 342).unwrap().data, before.data);
}
