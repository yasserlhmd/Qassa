//! Learning a style from videos made by FFmpeg, each with one known
//! property: a cut every 1.5 s, push-in zooms every 3 s, a warm colour
//! cast, and a 120 BPM click track.

use qassa_style::{analyse, study, StyleError};
use std::path::PathBuf;
use std::process::Command as Proc;

/// Makes `name` once with FFmpeg (`args` between the inputs and the file).
fn video(name: &str, args: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join("qassa-style-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    if !path.exists() {
        let tmp = path.with_file_name(format!("part-{}-{:?}-{name}", std::process::id(), std::thread::current().id()));
        let ok = Proc::new("ffmpeg").args(["-y", "-loglevel", "error"]).args(args).arg(&tmp).status().unwrap().success();
        assert!(ok, "ffmpeg made {name}");
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

const H264: [&str; 4] = ["-c:v", "libx264", "-pix_fmt", "yuv420p"];

#[test]
fn a_cut_every_one_and_a_half_seconds() {
    // A new flat colour every 1.5 s, with a little moving texture so it
    // looks like footage and not a test card.
    let colours = "geq=r='128+90*sin(floor(T/1.5)*2.1)+8*sin(X/7+T*3)':g='128+90*sin(floor(T/1.5)*1.3+1)+8*sin(Y/5)':b='128+90*sin(floor(T/1.5)*0.7+2)'";
    let path = video("cuts.mp4", &[&["-f", "lavfi", "-i", "nullsrc=s=320x180:r=30:d=12", "-vf", colours][..], &H264[..]].concat());
    let mut last = 0.0;
    let recipe = analyse(&path, |p| {
        assert!(p >= last - 1e-6, "progress only goes forward");
        last = p;
        true
    })
    .unwrap();
    println!("cuts: shot {} s, {} a minute", recipe.shot_seconds, recipe.cuts_per_minute);
    assert!((recipe.shot_seconds - 1.5).abs() <= 0.2, "shot {}", recipe.shot_seconds);
    assert!((recipe.cuts_per_minute - 7.0 * 5.0).abs() <= 6.0, "cuts a minute {}", recipe.cuts_per_minute);
    assert!(recipe.transition.is_none(), "straight cuts: {:?}", recipe.transition);
    assert_eq!(recipe.framing.shape, qassa_style::Shape::Wide);
    assert!(recipe.music.is_none() && !recipe.on_beat.on);
    assert!((last - 1.0).abs() < 1e-6);
}

#[test]
fn push_in_zooms_every_three_seconds() {
    // In 1 s to 110 %, hold 1 s, back out 1 s, again and again.
    let z = "if(lt(mod(on,90),30),1+0.1*mod(on,90)/30,if(lt(mod(on,90),60),1.1,1.1-0.1*(mod(on,90)-60)/30))";
    let vf = format!("zoompan=z='{z}':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d=1:s=320x180:fps=30");
    let path = video("zoom.mp4", &[&["-f", "lavfi", "-i", "testsrc2=s=640x360:r=30:d=12", "-vf", &vf][..], &H264[..]].concat());
    let recipe = analyse(&path, |_| true).unwrap();
    println!("zoom: {:?}, shot {}", recipe.zoom, recipe.shot_seconds);
    let zoom = recipe.zoom.expect("the push-ins are found");
    assert!((zoom.every_seconds - 3.0).abs() <= 0.5, "{zoom:?}");
    assert!((zoom.scale - 1.1).abs() <= 0.04, "{zoom:?}");
    assert!(recipe.shot_seconds > 6.0, "a zoom is not a cut: shot {}", recipe.shot_seconds);
}

#[test]
fn a_warm_colour_cast_reads_as_warm() {
    let base = ["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=4", "-vf"];
    let grey = video("grey.mp4", &[&base[..], &["hue=s=0"][..], &H264[..]].concat());
    let warm = video("warm.mp4", &[&base[..], &["hue=s=0,colorbalance=rs=0.25:bs=-0.25:rm=0.25:bm=-0.25:rh=0.15:bh=-0.15"][..], &H264[..]].concat());
    let grey = analyse(&grey, |_| true).unwrap().look;
    let warm = analyse(&warm, |_| true).unwrap().look;
    println!("grey {grey:?}\nwarm {warm:?}");
    assert!(warm.warmth > 0.0, "{warm:?}");
    assert!(warm.warmth > grey.warmth + 0.2, "{warm:?} vs {grey:?}");
    assert!(grey.warmth.abs() < 0.1, "{grey:?}");
}

#[test]
fn a_click_track_at_120_bpm() {
    let clicks = "aevalsrc='0.8*sin(2*PI*2000*t)*exp(-150*mod(t,0.5))':s=44100:d=12";
    let path = video(
        "clicks.mp4",
        &[&["-f", "lavfi", "-i", "color=c=0x406080:s=320x180:r=30:d=12", "-f", "lavfi", "-i", clicks][..], &H264[..], &["-c:a", "aac", "-shortest"][..]]
            .concat(),
    );
    let s = study(&path, |_| true).unwrap();
    println!("music: {:?}, signals {:?}", s.recipe.music, s.signals);
    let music = s.recipe.music.expect("a beat is music");
    assert!((music.bpm - 120.0).abs() <= 5.0, "{music:?}");
    assert!(!s.signals.speech && !s.signals.face);
}

#[test]
fn files_without_video_get_a_plain_answer() {
    let sound = video("tone.m4a", &["-f", "lavfi", "-i", "sine=f=440:d=3", "-c:a", "aac"]);
    let e = analyse(&sound, |_| true).unwrap_err();
    assert_eq!(e, StyleError::NoVideo);
    assert!(e.to_string().contains("Pick a video file"), "{e}");
    let junk = std::env::temp_dir().join("qassa-style-tests").join("not-a-video.mp4");
    std::fs::write(&junk, b"hello").unwrap();
    assert!(matches!(analyse(&junk, |_| true), Err(StyleError::Unreadable(_)) | Err(StyleError::NoVideo)));
    // Stopping halfway is a clean stop.
    let path = video("short.mp4", &[&["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=3"][..], &H264[..]].concat());
    assert_eq!(analyse(&path, |p| p < 0.3).unwrap_err(), StyleError::Cancelled);
}
