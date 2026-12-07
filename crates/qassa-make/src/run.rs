//! Running the pack's programs: stable-diffusion.cpp's `sd-cli` for
//! pictures and clips, acestep.cpp's `ace-lm` then `ace-synth` for music.
//! The command lines are built here and run through a [`Maker`], which the
//! tests replace with a stand-in that writes what the program would.

use crate::{MakeError, MakeResult};
use qassa_media::{Mp4Writer, VideoDecoder, VideoQuality};
use qassa_timeline::Time;
use std::path::{Path, PathBuf};

/// Pictures per second in what Wan 2.1 makes.
pub const CLIP_FPS: u32 = 16;
/// Pictures in a clip: about two seconds (Wan wants 4n + 1).
pub const CLIP_FRAMES: u32 = 33;

fn s(v: impl ToString) -> String {
    v.to_string()
}

/// `sd-cli` arguments for a picture (Z-Image-Turbo: 8 steps, no guidance).
pub fn picture_args(models: &Path, prompt: &str, size: (u32, u32), seed: i64, offload: bool, out: &Path) -> Vec<String> {
    let f = |name: &str| models.join(name).display().to_string();
    let mut a = vec![
        s("--diffusion-model"),
        f("z_image_turbo-Q4_K.gguf"),
        s("--vae"),
        f("ae.safetensors"),
        s("--llm"),
        f("Qwen3-4B-Instruct-2507-Q4_K_M.gguf"),
        s("-p"),
        s(prompt),
        s("--cfg-scale"),
        s("1.0"),
        s("--steps"),
        s("8"),
        s("-W"),
        s(size.0),
        s("-H"),
        s(size.1),
        s("-s"),
        s(seed),
        s("-o"),
        out.display().to_string(),
    ];
    if offload {
        a.push(s("--offload-to-cpu"));
    }
    a
}

/// `sd-cli` arguments for a short clip (Wan 2.1 text-to-video 1.3B).
pub fn clip_args(models: &Path, prompt: &str, avoid: &str, size: (u32, u32), seed: i64, offload: bool, out: &Path) -> Vec<String> {
    let f = |name: &str| models.join(name).display().to_string();
    let mut a = vec![
        s("-M"),
        s("vid_gen"),
        s("--diffusion-model"),
        f("wan2.1_t2v_1.3B_fp16.safetensors"),
        s("--vae"),
        f("wan_2.1_vae.safetensors"),
        s("--t5xxl"),
        f("umt5-xxl-encoder-Q4_K_M.gguf"),
        s("-p"),
        s(prompt),
        s("-n"),
        s(avoid),
        s("--cfg-scale"),
        s("6.0"),
        s("--sampling-method"),
        s("euler"),
        s("--flow-shift"),
        s("3.0"),
        s("-W"),
        s(size.0),
        s("-H"),
        s(size.1),
        s("--video-frames"),
        s(CLIP_FRAMES),
        s("-s"),
        s(seed),
        s("-o"),
        out.display().to_string(),
    ];
    if offload {
        a.push(s("--offload-to-cpu"));
    }
    a
}

/// `ace-lm` then `ace-synth`, both reading the model folder.
pub fn music_args(models: &Path, request: &Path) -> [Vec<String>; 2] {
    let planned = planned_request(request);
    [
        vec![s("--models"), models.display().to_string(), s("--request"), request.display().to_string()],
        vec![s("--models"), models.display().to_string(), s("--request"), planned.display().to_string()],
    ]
}

/// The request `ace-lm` writes beside the first, numbered ("request0.json").
pub fn planned_request(request: &Path) -> PathBuf {
    let stem = request.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    request.with_file_name(format!("{stem}0.json"))
}

/// The sound `ace-synth` writes for a planned request ("request00.wav").
pub fn music_output(request: &Path) -> PathBuf {
    let planned = planned_request(request);
    let stem = planned.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    planned.with_file_name(format!("{stem}0.wav"))
}

/// How far a program is, from a line it printed: sd-cli's progress bar
/// ("  |=====>      | 3/8 - 1.20s/it") or acestep.cpp's step lines
/// ("[DiT] step 3/8"). Other "n/m" in what they print (sizes, dates, file
/// names) are not taken for progress.
pub fn step_of(line: &str) -> Option<f32> {
    let ratio = |w: &str| -> Option<f32> {
        let (a, b) = w.trim().split_once('/')?;
        let (a, b): (u32, u32) = (a.parse().ok()?, b.parse().ok()?);
        (b > 0 && a <= b).then(|| a as f32 / b as f32)
    };
    let line = line.trim();
    // sd-cli: a bar between two '|', then "n/m", then " - <time>/it" or "s/it".
    if let Some(open) = line.find('|') {
        let rest = &line[open + 1..];
        let close = rest.find('|')?;
        let after = rest[close + 1..].trim_start();
        let word = after.split_whitespace().next()?;
        let tail = after[word.len()..].trim_start();
        return (tail.is_empty() || tail.starts_with('-')).then(|| ratio(word)).flatten();
    }
    // acestep.cpp: "step n/m".
    let lower = line.to_ascii_lowercase();
    let at = lower.find("step ")?;
    ratio(lower[at + 5..].split_whitespace().next()?)
}

/// Runs a program to its end. `go()` turning false stops it;
/// `progress(share)` hears how far it is.
pub trait Maker {
    fn run(&mut self, program: &Path, args: &[String], go: &dyn Fn() -> bool, progress: &mut dyn FnMut(f32)) -> MakeResult<()>;
}

/// Runs programs for real, with no console window on Windows.
#[derive(Default)]
pub struct SystemMaker;

impl Maker for SystemMaker {
    fn run(&mut self, program: &Path, args: &[String], go: &dyn Fn() -> bool, progress: &mut dyn FnMut(f32)) -> MakeResult<()> {
        use std::io::{BufRead, BufReader};
        let mut cmd = std::process::Command::new(program);
        cmd.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        if let Some(dir) = program.parent().filter(|d| !d.as_os_str().is_empty()) {
            // Its own libraries sit next to it.
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if crate::child::closing() {
            return Err(MakeError::Cancelled);
        }
        crate::child::prepare(&mut cmd);
        let _running = crate::child::Running::start();
        let mut child = cmd.spawn().map_err(|e| MakeError::Failed(format!("{}: {e}", program.display())))?;
        crate::child::adopt(&child);
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let mut readers = Vec::new();
        for pipe in [
            child.stdout.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
            child.stderr.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || {
                // sd-cli redraws its bar with '\r': read pieces, not only lines.
                let mut r = BufReader::new(pipe);
                let mut buf = Vec::new();
                while r.read_until(b'\r', &mut buf).is_ok_and(|n| n > 0) {
                    for l in String::from_utf8_lossy(&buf).split('\n') {
                        let _ = tx.send(l.to_owned());
                    }
                    buf.clear();
                }
            }));
        }
        drop(tx);
        let mut tail: Vec<String> = Vec::new();
        loop {
            while let Ok(line) = rx.try_recv() {
                if let Some(p) = step_of(&line) {
                    progress(p);
                }
                if !line.trim().is_empty() {
                    tail.push(line.trim().to_owned());
                    if tail.len() > 8 {
                        tail.remove(0);
                    }
                }
            }
            if let Some(status) = child.try_wait()? {
                for r in readers {
                    let _ = r.join();
                }
                while let Ok(line) = rx.try_recv() {
                    if !line.trim().is_empty() {
                        tail.push(line.trim().to_owned());
                    }
                }
                if status.success() {
                    return Ok(());
                }
                let said = tail.iter().rev().take(4).rev().cloned().collect::<Vec<_>>().join("\n");
                let lower = said.to_ascii_lowercase();
                if lower.contains("out of memory") || lower.contains("outofdevicememory") || lower.contains("failed to allocate") {
                    return Err(MakeError::Failed("outOfMemory".into()));
                }
                return Err(MakeError::Failed(said));
            }
            if !go() || crate::child::closing() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(MakeError::Cancelled);
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    }
}

/// Makes a picture with `sd-cli` into `out` (a PNG).
#[allow(clippy::too_many_arguments)]
pub fn picture(
    maker: &mut dyn Maker,
    sd: &Path,
    models: &Path,
    prompt: &str,
    size: (u32, u32),
    seed: i64,
    offload: bool,
    out: &Path,
    go: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f32),
) -> MakeResult<()> {
    let _ = std::fs::remove_file(out);
    maker.run(sd, &picture_args(models, prompt, size, seed, offload, out), go, progress)?;
    made(out)
}

fn made(out: &Path) -> MakeResult<()> {
    if std::fs::metadata(out).is_ok_and(|m| m.len() > 0) {
        Ok(())
    } else {
        Err(MakeError::Failed("nothing was made".into()))
    }
}

/// Makes a short clip with `sd-cli` (an AVI it writes beside `out`), then
/// writes it as an MP4 at `out`.
#[allow(clippy::too_many_arguments)]
pub fn clip(
    maker: &mut dyn Maker,
    sd: &Path,
    models: &Path,
    prompt: &str,
    avoid: &str,
    size: (u32, u32),
    seed: i64,
    offload: bool,
    out: &Path,
    go: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f32),
) -> MakeResult<()> {
    let avi = out.with_extension("avi");
    let _ = std::fs::remove_file(&avi);
    maker.run(sd, &clip_args(models, prompt, avoid, size, seed, offload, &avi), go, &mut |p| progress(p * 0.95))?;
    made(&avi)?;
    let r = to_mp4(&avi, out, CLIP_FPS);
    let _ = std::fs::remove_file(&avi);
    r
}

/// Re-writes a video as an MP4 at `fps`, picture by picture.
pub fn to_mp4(from: &Path, out: &Path, fps: u32) -> MakeResult<()> {
    let info = qassa_media::probe(from)?;
    let (w, h) = (info.width.max(2) & !1, info.height.max(2) & !1);
    let count = ((info.duration.as_seconds() * fps as f64).round() as i64).max(1);
    let mut dec = VideoDecoder::open_with(from, false)?;
    let quality = VideoQuality { hardware: false, ..VideoQuality::default() };
    let mut writer = Mp4Writer::create(out, w, h, (fps as i32, 1), 0, quality)?;
    for i in 0..count {
        let frame = dec.frame_covering(Time::from_seconds(i as f64 / fps as f64), w, h)?;
        writer.write_video(&frame, i)?;
    }
    writer.finish()?;
    Ok(())
}

/// Makes music with acestep.cpp: the request is written, planned by
/// `ace-lm`, then played by `ace-synth`; the WAV it writes is moved to `out`.
pub fn music(
    maker: &mut dyn Maker,
    programs: &Path,
    models: &Path,
    request: &serde_json::Value,
    out: &Path,
    go: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f32),
) -> MakeResult<()> {
    let dir = out.parent().ok_or_else(|| MakeError::Failed("no folder".into()))?;
    let stem = out.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "music".into());
    let req = dir.join(format!("{stem}-request.json"));
    std::fs::write(&req, serde_json::to_vec_pretty(request).map_err(|e| MakeError::Failed(e.to_string()))?)?;
    let exe = |name: &str| programs.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() });
    let [lm, synth] = music_args(models, &req);
    let cleanup = || {
        let _ = std::fs::remove_file(&req);
        let _ = std::fs::remove_file(planned_request(&req));
    };
    let r =
        maker.run(&exe("ace-lm"), &lm, go, &mut |p| progress(p * 0.3)).and_then(|_| maker.run(&exe("ace-synth"), &synth, go, &mut |p| progress(0.3 + p * 0.7)));
    if let Err(e) = r {
        cleanup();
        return Err(e);
    }
    let wav = music_output(&req);
    let moved = made(&wav).and_then(|_| std::fs::rename(&wav, out).map_err(MakeError::from));
    cleanup();
    moved
}

/// A stand-in: runs nothing, writes what the program would have written
/// (a tiny picture, a short video, a request and a sound), and keeps what
/// it was asked to run.
#[derive(Default)]
pub struct FakeMaker {
    pub ran: Vec<(String, Vec<String>)>,
}

impl Maker for FakeMaker {
    fn run(&mut self, program: &Path, args: &[String], go: &dyn Fn() -> bool, progress: &mut dyn FnMut(f32)) -> MakeResult<()> {
        if !go() {
            return Err(MakeError::Cancelled);
        }
        let name = program.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.ran.push((name.clone(), args.to_vec()));
        let after = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(PathBuf::from);
        progress(0.5);
        match name.as_str() {
            "sd-cli" => {
                let out = after("-o").ok_or_else(|| MakeError::Failed("no output".into()))?;
                let size: Vec<u32> = ["-W", "-H"].iter().filter_map(|f| after(f)?.to_str()?.parse().ok()).collect();
                let (w, h) = (size.first().copied().unwrap_or(64) / 8, size.get(1).copied().unwrap_or(64) / 8);
                let frame =
                    qassa_media::RgbaFrame { width: w, height: h, data: (0..w * h).flat_map(|i| [(i % 255) as u8, 90, 160, 255]).collect(), time: Time::ZERO };
                if args.iter().any(|a| a == "vid_gen") {
                    let q = VideoQuality { hardware: false, ..VideoQuality::default() };
                    let mut wr = Mp4Writer::create(&out, w & !1, h & !1, (CLIP_FPS as i32, 1), 0, q)?;
                    let frame = qassa_media::RgbaFrame {
                        width: w & !1,
                        height: h & !1,
                        data: (0..(w & !1) * (h & !1)).flat_map(|_| [40u8, 90, 160, 255]).collect(),
                        time: Time::ZERO,
                    };
                    for i in 0..CLIP_FRAMES as i64 {
                        wr.write_video(&frame, i)?;
                    }
                    wr.finish()?;
                } else {
                    std::fs::write(&out, qassa_engine::export_png(&frame).map_err(|e| MakeError::Failed(e.to_string()))?)?;
                }
            }
            "ace-lm" => {
                let req = after("--request").ok_or_else(|| MakeError::Failed("no request".into()))?;
                std::fs::copy(&req, planned_request(&req))?;
            }
            "ace-synth" => {
                let planned = after("--request").ok_or_else(|| MakeError::Failed("no request".into()))?;
                let stem = planned.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                std::fs::write(planned.with_file_name(format!("{stem}0.wav")), b"RIFF stand-in")?;
            }
            _ => {}
        }
        progress(1.0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qassa-make-run-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_picture_is_asked_for_with_the_pinned_files_and_lands_where_asked() {
        let dir = temp("picture");
        let out = dir.join("scene.png");
        let mut fake = FakeMaker::default();
        let mut last = 0.0;
        picture(&mut fake, Path::new("/pack/sd-cli"), Path::new("/pack/models"), "a calm sea", (576, 1024), 42, true, &out, &|| true, &mut |p| last = p)
            .unwrap();
        assert!(out.exists() && last == 1.0);
        let args = &fake.ran[0].1;
        for f in crate::catalog::PICTURE_FILES {
            assert!(args.iter().any(|a| a.ends_with(f.file)), "{} passed", f.file);
        }
        assert!(args.windows(2).any(|w| w == ["--steps", "8"]) && args.windows(2).any(|w| w == ["-W", "576"]) && args.contains(&"--offload-to-cpu".to_owned()));
        assert!(args.windows(2).any(|w| w[0] == "-p" && w[1] == "a calm sea"));
        // Stopped before it runs: nothing made.
        let r = picture(&mut FakeMaker::default(), Path::new("sd-cli"), Path::new("m"), "x", (64, 64), 1, false, &out, &|| false, &mut |_| {});
        assert!(matches!(r, Err(MakeError::Cancelled)) && !out.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clip_is_made_with_wan_and_written_as_mp4() {
        let dir = temp("clip");
        let out = dir.join("clip.mp4");
        let mut fake = FakeMaker::default();
        clip(&mut fake, Path::new("/pack/sd-cli"), Path::new("/m"), "waves", crate::prompt::CLIP_AVOID, (480, 832), 3, false, &out, &|| true, &mut |_| {})
            .unwrap();
        let args = &fake.ran[0].1;
        assert!(args.windows(2).any(|w| w == ["-M", "vid_gen"]) && args.windows(2).any(|w| w == ["--video-frames", "33"]));
        for f in crate::catalog::CLIP_FILES {
            assert!(args.iter().any(|a| a.ends_with(f.file)), "{}", f.file);
        }
        let info = qassa_media::probe(&out).unwrap();
        assert!((info.duration.as_seconds() - 33.0 / 16.0).abs() < 0.2, "{}", info.duration.as_seconds());
        assert!(!out.with_extension("avi").exists(), "the program's own file is cleared away");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn music_is_planned_then_played_and_tidied_up() {
        let dir = temp("music");
        let out = dir.join("song.wav");
        let mut fake = FakeMaker::default();
        let req = crate::prompt::music_request("", crate::prompt::MusicMood::Calm, 30.0, 5, None);
        music(&mut fake, Path::new("/ace"), Path::new("/ace/models"), &req, &out, &|| true, &mut |_| {}).unwrap();
        assert_eq!(fake.ran.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["ace-lm", "ace-synth"]);
        assert!(fake.ran[1].1.last().unwrap().ends_with("song-request0.json"));
        assert!(out.exists());
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 1, "only the music stays: {left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_is_read_from_the_programs_bar() {
        assert_eq!(step_of("  |=========>      | 3/8 - 2.10s/it"), Some(0.375));
        assert_eq!(step_of("|==================================================| 8/8 - 1.03it/s"), Some(1.0));
        assert_eq!(step_of("[DiT] step 2/8"), Some(0.25));
        assert_eq!(step_of("loading model"), None);
        assert_eq!(step_of("9/8"), None);
        // Other "n/m" a program prints are not progress.
        assert_eq!(step_of("[INFO] sampling completed 8/8"), None);
        assert_eq!(step_of("loaded 3/4 tensors from /models/a|b 1/2 GB"), None);
        assert_eq!(step_of("date 1/12"), None);
    }

    /// Tests that run real programs go one at a time: closing the app stops them all.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn the_system_maker_reports_failures_and_stops() {
        if cfg!(windows) {
            return;
        }
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = SystemMaker;
        let mut seen = Vec::new();
        m.run(Path::new("sh"), &["-c".into(), "printf '|==>   | 1/4 - 1.00s/it\\r|=====| 4/4 - 1.00s/it\\n'".into()], &|| true, &mut |p| seen.push(p)).unwrap();
        assert_eq!(seen.last(), Some(&1.0));
        let e = m.run(Path::new("sh"), &["-c".into(), "echo 'ErrorOutOfDeviceMemory' >&2; exit 1".into()], &|| true, &mut |_| {}).unwrap_err();
        assert_eq!(e.to_string(), "it could not be made: outOfMemory");
        let stopped = m.run(Path::new("sh"), &["-c".into(), "sleep 5".into()], &|| false, &mut |_| {});
        assert!(matches!(stopped, Err(MakeError::Cancelled)));
    }

    /// The program's process id, written by the program itself.
    #[cfg(unix)]
    fn pid_in(file: &Path) -> u32 {
        for _ in 0..200 {
            if let Some(p) = std::fs::read_to_string(file).ok().and_then(|s| s.trim().parse().ok()) {
                return p;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the program never started");
    }

    #[cfg(unix)]
    fn alive(pid: u32) -> bool {
        // A reaped process has no entry; kill(pid, 0) says whether it exists.
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn stop_and_closing_the_app_end_the_program() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("qassa-make-child-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let run_until = |file: PathBuf, go: Arc<AtomicBool>| {
            std::thread::spawn(move || {
                let script = format!("echo $$ > '{}'; exec sleep 30", file.display());
                SystemMaker.run(Path::new("sh"), &["-c".into(), script], &|| go.load(Ordering::SeqCst), &mut |_| {})
            })
        };
        // Stop: the program is killed and waited for.
        let go = Arc::new(AtomicBool::new(true));
        let t = run_until(dir.join("a.pid"), go.clone());
        let pid = pid_in(&dir.join("a.pid"));
        assert!(alive(pid));
        go.store(false, Ordering::SeqCst);
        assert!(matches!(t.join().unwrap(), Err(MakeError::Cancelled)));
        assert!(!alive(pid), "the program still runs after Stop");
        // Closing the app: stop_all ends what runs and waits for it.
        let t = run_until(dir.join("b.pid"), Arc::new(AtomicBool::new(true)));
        let pid = pid_in(&dir.join("b.pid"));
        assert_eq!(crate::child::running(), 1);
        assert!(crate::child::stop_all(std::time::Duration::from_secs(5)));
        assert!(matches!(t.join().unwrap(), Err(MakeError::Cancelled)));
        assert!(!alive(pid), "the program outlived the app");
        // Nothing new starts while closing.
        let late = SystemMaker.run(Path::new("true"), &[], &|| true, &mut |_| {});
        assert!(matches!(late, Err(MakeError::Cancelled)));
        crate::child::open_again();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_program_dies_with_the_thread_that_started_it() {
        // What Qassa being killed looks like to the program: its parent goes.
        let dir = std::env::temp_dir().join(format!("qassa-make-orphan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("c.pid");
        let f = file.clone();
        std::thread::spawn(move || {
            let f = f.as_path();
            let mut cmd = std::process::Command::new("sh");
            cmd.args(["-c", &format!("echo $$ > '{}'; exec sleep 30", f.display())]);
            crate::child::prepare(&mut cmd);
            // Started, then the starting thread ends without waiting for it.
            std::mem::forget(cmd.spawn().unwrap());
            pid_in(f);
        })
        .join()
        .unwrap();
        let pid = pid_in(&file);
        let mut gone = false;
        for _ in 0..200 {
            // Killed, it stays a zombie until reaped: read its state.
            let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            if state.is_empty() || state.split_whitespace().nth(2) == Some("Z") {
                gone = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(gone, "the program outlived its parent");
        unsafe { libc::waitpid(pid as i32, std::ptr::null_mut(), 0) };
        let _ = std::fs::remove_dir_all(&dir);
    }
}
