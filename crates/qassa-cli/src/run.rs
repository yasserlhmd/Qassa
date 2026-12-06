//! Argument parsing and the work behind each command.

use qassa_engine::Engine;
use qassa_engine::{export, export_to_size, ExportOptions};
use qassa_style::{ApplyFiles, Strength, StyleRecipe};
use qassa_timeline::{AssetKind, Timeline};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const HELP: &str = "\
qassa: Qassa video editor, without a window

USAGE:
  qassa export PROJECT.qassa [-o OUT.mp4] [OPTIONS]
  qassa make FILE... -o OUT.mp4 [--style ID] [OPTIONS]
  qassa batch FOLDER -o OUTDIR [--style ID] [OPTIONS]
  qassa styles
  qassa info FILE

OPTIONS:
  --style ID          a ready-made style (see `qassa styles`) or a .qassastyle file
  --strength S        light, match (default) or strong
  --no-music          leave out the style's music
  --shape S           vertical (1080x1920), square (1080x1080) or wide (1920x1080);
                      make/batch default: the first video's own shape
  --size WxH          render at another size, e.g. 720x1280
  --max-mb N          keep the file under N megabytes
  --quiet             no progress on stderr
  -h, --help          this help
";

const VIDEO_EXTENSIONS: [&str; 6] = ["mp4", "mov", "mkv", "webm", "avi", "m4v"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub style: Option<String>,
    pub strength: Strength,
    pub music: bool,
    pub shape: Option<(u32, u32)>,
    pub size: Option<(u32, u32)>,
    pub max_mb: Option<u32>,
    pub quiet: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Help,
    Styles,
    Info(PathBuf),
    Export { project: PathBuf, out: PathBuf, opts: Options },
    Make { files: Vec<PathBuf>, out: PathBuf, opts: Options },
    Batch { folder: PathBuf, out: PathBuf, opts: Options },
}

fn size(text: &str) -> Result<(u32, u32), String> {
    let bad = || format!("usage: a size is like 1080x1920, not \"{text}\"");
    let (w, h) = text.split_once(['x', 'X']).ok_or_else(bad)?;
    let (w, h): (u32, u32) = (w.trim().parse().map_err(|_| bad())?, h.trim().parse().map_err(|_| bad())?);
    if !(16..=8192).contains(&w) || !(16..=8192).contains(&h) {
        return Err(bad());
    }
    // Encoders want even sizes.
    Ok((w & !1, h & !1))
}

fn shape(text: &str) -> Result<(u32, u32), String> {
    match text {
        "vertical" | "tall" | "9:16" => Ok((1080, 1920)),
        "square" | "1:1" => Ok((1080, 1080)),
        "wide" | "16:9" => Ok((1920, 1080)),
        other => Err(format!("usage: --shape is vertical, square or wide, not \"{other}\"")),
    }
}

/// Reads the command line.
pub fn parse(args: Vec<OsString>) -> Result<Cmd, String> {
    let mut a = pico_args::Arguments::from_vec(args);
    if a.contains(["-h", "--help"]) {
        return Ok(Cmd::Help);
    }
    let usage = |e: pico_args::Error| format!("usage: {e} (see qassa --help)");
    let mut opts = Options {
        style: a.opt_value_from_str("--style").map_err(usage)?,
        music: !a.contains("--no-music"),
        quiet: a.contains("--quiet"),
        max_mb: a.opt_value_from_str("--max-mb").map_err(usage)?,
        ..Options::default()
    };
    if let Some(s) = a.opt_value_from_str::<_, String>("--strength").map_err(usage)? {
        opts.strength = match s.as_str() {
            "light" => Strength::Light,
            "match" => Strength::Match,
            "strong" => Strength::Strong,
            other => return Err(format!("usage: --strength is light, match or strong, not \"{other}\"")),
        };
    }
    if let Some(s) = a.opt_value_from_str::<_, String>("--shape").map_err(usage)? {
        opts.shape = Some(shape(&s)?);
    }
    if let Some(s) = a.opt_value_from_str::<_, String>("--size").map_err(usage)? {
        opts.size = Some(size(&s)?);
    }
    if opts.max_mb == Some(0) {
        return Err("usage: --max-mb must be 1 or more".into());
    }
    let out: Option<PathBuf> = a.opt_value_from_os_str(["-o", "--out"], |s| Ok::<_, String>(PathBuf::from(s))).map_err(usage)?;
    let command: Option<String> = a.subcommand().map_err(usage)?;
    let rest: Vec<PathBuf> = a.finish().into_iter().map(PathBuf::from).collect();
    if let Some(flag) = rest.iter().find(|p| p.to_string_lossy().starts_with("--")) {
        return Err(format!("usage: unknown option {} (see qassa --help)", flag.display()));
    }
    let one = |what: &str| -> Result<PathBuf, String> {
        match rest.as_slice() {
            [p] => Ok(p.clone()),
            _ => Err(format!("usage: give one {what} (see qassa --help)")),
        }
    };
    let need_out = || out.clone().ok_or_else(|| "usage: say where to save with -o (see qassa --help)".to_string());
    Ok(match command.as_deref() {
        None | Some("help") => Cmd::Help,
        Some("styles") => Cmd::Styles,
        Some("info") => Cmd::Info(one("file")?),
        Some("export") => {
            let project = one("project")?;
            let out = out.clone().unwrap_or_else(|| project.with_extension("mp4"));
            Cmd::Export { project, out, opts }
        }
        Some("make") => {
            if rest.is_empty() {
                return Err("usage: give the files to put in the video (see qassa --help)".into());
            }
            Cmd::Make { files: rest.clone(), out: need_out()?, opts }
        }
        Some("batch") => Cmd::Batch { folder: one("folder")?, out: need_out()?, opts },
        Some(other) => return Err(format!("usage: unknown command \"{other}\" (see qassa --help)")),
    })
}

/// The style asked for: a preset id or a `.qassastyle` file.
pub fn style(id: &str) -> Result<StyleRecipe, String> {
    if let Some(r) = qassa_style::preset(id) {
        return Ok(r);
    }
    let path = Path::new(id);
    if path.is_file() {
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        if meta.len() > 256 << 10 {
            return Err(format!("{id} is too big to be a style"));
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("could not read {id}: {e}"))?;
        return qassa_style::read_style(&text).map_err(|e| e.to_string());
    }
    Err(format!("no style called \"{id}\" (see qassa styles)"))
}

/// Where made music and sounds are kept between runs.
fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("qassa")
}

fn written(path: PathBuf, make: impl FnOnce() -> Vec<u8>) -> Result<PathBuf, String> {
    if !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("part");
        std::fs::write(&tmp, make()).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| format!("could not save {}: {e}", path.display()))?;
    }
    Ok(path)
}

/// A new timeline with these files on it, in the order given.
pub fn timeline_of(files: &[PathBuf], shape: Option<(u32, u32)>) -> Result<Engine, String> {
    let mut engine = Engine::new(Timeline::default());
    engine.import(files).map_err(|e| e.to_string())?;
    let mut tl = engine.timeline().clone();
    let own = tl.assets.values().find(|a| a.kind == AssetKind::Video && a.width > 0 && a.height > 0).map(|a| (a.width & !1, a.height & !1));
    if let Some((w, h)) = shape.or(own) {
        tl.reshape(w, h);
        engine = Engine::new(tl);
    }
    Ok(engine)
}

/// Applies a style the way the app does, music and beat included.
pub fn apply_style(engine: &mut Engine, recipe: &StyleRecipe, opts: &Options) -> Result<qassa_style::Applied, String> {
    recipe.validate()?;
    let seconds = engine.length().as_seconds() as f32;
    let mut parts: Vec<&str> = qassa_style::all_parts();
    if !opts.music {
        parts.retain(|p| *p != "music" && *p != "beat");
    }
    let mut files = ApplyFiles::default();
    let rate = 44_100;
    if let (true, Some(m)) = (opts.music, &recipe.music) {
        let name = format!("qassa-music-{:?}-1-{}.wav", m.mood, (seconds * 1000.0).round() as u64).to_lowercase();
        files.music = Some(written(cache_dir().join(name), || qassa_music::wav(&qassa_music::compose(m.mood, seconds, 1, rate), rate))?);
    }
    if recipe.sfx_on_cuts {
        let e = qassa_music::sfx::Effect::Whoosh;
        let path = written(cache_dir().join("qassa-sfx-whoosh.wav"), || qassa_music::wav(&qassa_music::sfx::effect(e, rate), rate))?;
        files.whoosh = Some((path, e.hit() as f64));
    }
    if recipe.on_beat.on && opts.music {
        files.beats = match &files.music {
            Some(m) => qassa_engine::beats::file_beats(m).ok(),
            None => qassa_engine::beats::music_beats(engine.timeline()).ok(),
        };
    }
    qassa_style::apply(engine, recipe, opts.strength, &parts, &files).map_err(|e| e.to_string())
}

/// Refuses to write the video over one of the files it is made from.
pub fn refuse_inputs(tl: &Timeline, out: &Path) -> Result<(), String> {
    // A file that is not there yet cannot be one of the inputs.
    let Ok(out_real) = std::fs::canonicalize(out) else { return Ok(()) };
    for a in tl.assets.values() {
        if std::fs::canonicalize(&a.path).is_ok_and(|p| p == out_real) {
            return Err(format!("will not save over {}: it is one of the videos used; pick another name with -o", out.display()));
        }
    }
    Ok(())
}

/// Where `batch` saves each video: "name.mp4" in `out`, numbered
/// ("name 2.mp4") when two videos share a name (a.mp4 and a.mov) or the
/// name is one of the videos themselves (saving into the same folder).
pub fn batch_outputs(videos: &[PathBuf], out: &Path) -> Vec<PathBuf> {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let inputs: Vec<PathBuf> = videos.iter().map(|v| real(v)).collect();
    let mut taken: Vec<PathBuf> = Vec::new();
    videos
        .iter()
        .map(|v| {
            let name = v.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "video".into());
            let free = |p: &PathBuf| {
                let r = real(p);
                !taken.contains(&r) && !inputs.contains(&r)
            };
            let path = std::iter::once(out.join(format!("{name}.mp4")))
                .chain((2..).map(|n| out.join(format!("{name} {n}.mp4"))))
                .find(free)
                .expect("some name is free");
            taken.push(real(&path));
            path
        })
        .collect()
}

fn render(tl: &Timeline, out: &Path, opts: &Options) -> Result<(), String> {
    if tl.duration().as_seconds() <= 0.0 {
        return Err("there is nothing on the timeline to render".into());
    }
    refuse_inputs(tl, out)?;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    }
    let options = ExportOptions { size: opts.size, ..ExportOptions::default() };
    let name = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut last = -1i32;
    let quiet = opts.quiet;
    let progress = move |p: f32| {
        let pct = (p * 100.0) as i32;
        if !quiet && pct != last {
            last = pct;
            eprint!("\r{name}: {pct}%   ");
            let _ = std::io::stderr().flush();
        }
        true
    };
    match opts.max_mb {
        Some(mb) => export_to_size(tl, out, options, mb as u64 * 1_000_000, progress).map(|_| ()),
        None => export(tl, out, options, progress),
    }
    .map_err(|e| e.to_string())?;
    if !opts.quiet {
        eprintln!();
    }
    println!("{}", out.display());
    Ok(())
}

fn make(files: &[PathBuf], out: &Path, opts: &Options) -> Result<(), String> {
    let mut engine = timeline_of(files, opts.shape)?;
    if let Some(id) = &opts.style {
        let recipe = style(id)?;
        apply_style(&mut engine, &recipe, opts)?;
    }
    render(engine.timeline(), out, opts)
}

/// The videos in a folder, in name order.
pub fn videos_in(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|e| format!("could not read {}: {e}", folder.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().and_then(|x| x.to_str()).is_some_and(|x| VIDEO_EXTENSIONS.contains(&x.to_ascii_lowercase().as_str())))
        .collect();
    found.sort();
    Ok(found)
}

/// Runs a command.
pub fn run(cmd: Cmd) -> Result<(), String> {
    match cmd {
        Cmd::Help => print!("{HELP}"),
        Cmd::Styles => {
            for r in qassa_style::presets() {
                println!("{:<20} {}", r.id, r.name.en);
            }
        }
        Cmd::Info(path) => {
            let asset = qassa_media::asset_from_file("file", &path).map_err(|e| e.to_string())?;
            println!("{}", serde_json::to_string_pretty(&asset).map_err(|e| e.to_string())?);
        }
        Cmd::Export { project, out, opts } => {
            let engine = Engine::open(&project).map_err(|e| e.to_string())?;
            render(engine.timeline(), &out, &opts)?;
        }
        Cmd::Make { files, out, opts } => make(&files, &out, &opts)?,
        Cmd::Batch { folder, out, opts } => {
            let videos = videos_in(&folder)?;
            if videos.is_empty() {
                return Err(format!("no videos in {}", folder.display()));
            }
            let mut failed = 0;
            for (v, to) in videos.iter().zip(batch_outputs(&videos, &out)) {
                if let Err(e) = make(std::slice::from_ref(v), &to, &opts) {
                    eprintln!("qassa: {}: {e}", v.display());
                    failed += 1;
                }
            }
            if failed > 0 {
                return Err(format!("{failed} of {} videos could not be made", videos.len()));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<OsString> {
        s.split_whitespace().map(OsString::from).collect()
    }

    #[test]
    fn reads_each_command() {
        assert_eq!(parse(args("")).unwrap(), Cmd::Help);
        assert_eq!(parse(args("--help")).unwrap(), Cmd::Help);
        assert_eq!(parse(args("styles")).unwrap(), Cmd::Styles);
        assert_eq!(parse(args("info a.mp4")).unwrap(), Cmd::Info("a.mp4".into()));
        match parse(args("export trip.qassa")).unwrap() {
            Cmd::Export { project, out, .. } => assert_eq!((project, out), ("trip.qassa".into(), "trip.mp4".into())),
            other => panic!("{other:?}"),
        }
        match parse(args("make a.mp4 b.mov -o out.mp4 --style fast-hype --strength strong --shape vertical --max-mb 25 --no-music")).unwrap() {
            Cmd::Make { files, out, opts } => {
                assert_eq!(files, vec![PathBuf::from("a.mp4"), "b.mov".into()]);
                assert_eq!(out, PathBuf::from("out.mp4"));
                assert_eq!(opts.style.as_deref(), Some("fast-hype"));
                assert_eq!(opts.strength, Strength::Strong);
                assert_eq!(opts.shape, Some((1080, 1920)));
                assert_eq!(opts.max_mb, Some(25));
                assert!(!opts.music);
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(parse(args("batch clips -o done")).unwrap(), Cmd::Batch { .. }));
    }

    #[test]
    fn explains_mistakes() {
        for bad in [
            "make a.mp4",
            "batch clips",
            "export",
            "make -o x.mp4",
            "frobnicate",
            "make a.mp4 -o x.mp4 --strength huge",
            "make a.mp4 -o x.mp4 --size 10",
            "make a.mp4 -o x.mp4 --max-mb 0",
            "make a.mp4 -o x.mp4 --wat",
        ] {
            let e = parse(args(bad)).unwrap_err();
            assert!(e.starts_with("usage"), "{bad}: {e}");
        }
    }

    #[test]
    fn sizes_are_even_and_sane() {
        assert_eq!(size("721x1281").unwrap(), (720, 1280));
        assert!(size("0x100").is_err());
        assert!(size("99999x100").is_err());
        assert_eq!(shape("square").unwrap(), (1080, 1080));
    }

    #[test]
    fn finds_presets_and_refuses_unknown_styles() {
        assert_eq!(style("calm-vlog").unwrap().id, "calm-vlog");
        assert!(style("no-such-style").is_err());
    }

    #[test]
    fn lists_only_videos_in_name_order() {
        let dir = std::env::temp_dir().join(format!("qassa-cli-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["b.MP4", "a.mov", "notes.txt", "c.wav"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let names: Vec<String> = videos_in(&dir).unwrap().iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["a.mov", "b.MP4"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn batch_never_saves_over_a_video_or_another_result() {
        let dir = std::env::temp_dir().join(format!("qassa-cli-batch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["a.mp4", "a.mov", "b.mkv"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let videos = videos_in(&dir).unwrap();
        let name = |p: &PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
        // Into the same folder: a.mp4 is a video, so neither result takes it.
        let same: Vec<String> = batch_outputs(&videos, &dir).iter().map(name).collect();
        assert_eq!(same, ["a 2.mp4", "a 3.mp4", "b.mp4"]);
        // Into another folder: only the clash between a.mov and a.mp4 is numbered.
        let other: Vec<String> = batch_outputs(&videos, &dir.join("done")).iter().map(name).collect();
        assert_eq!(other, ["a.mp4", "a 2.mp4", "b.mp4"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn make_refuses_to_save_over_its_own_video() {
        let dir = std::env::temp_dir().join(format!("qassa-cli-same-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.mp4");
        std::fs::write(&a, b"source").unwrap();
        let mut tl = Timeline::default();
        let asset = qassa_timeline::Asset {
            id: "a1".into(),
            kind: AssetKind::Video,
            path: a.display().to_string(),
            duration: qassa_timeline::Time::from_seconds(1.0),
            width: 16,
            height: 16,
            has_audio: false,
            audio: Default::default(),
        };
        tl.assets.insert(asset.id.clone(), asset);
        // The same file, even written another way.
        let other_way = dir.join(".").join("a.mp4");
        assert!(refuse_inputs(&tl, &other_way).unwrap_err().contains("will not save over"));
        assert!(refuse_inputs(&tl, &dir.join("b.mp4")).is_ok());
        assert_eq!(std::fs::read(&a).unwrap(), b"source");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
