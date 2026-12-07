//! Setting a part of the pack up, after the person saw its size and how it
//! runs here: the program build (stable-diffusion.cpp, shared by pictures
//! and clips; checked against its SHA-256 and unpacked inside Qassa's own
//! data folder), then the model files (each at a fixed revision, checked
//! against its digest, resumed when stopped), then a mark that it is ready.
//! Removing a part deletes its folder (and the program, once no part uses
//! it). Like the Presenter pack: [`plan`] decides from this device's facts,
//! [`install`] does it through a [`Runner`], so it is tested offline.

use crate::catalog::{pack, sd_build, Build, Engine, Runtime};
use crate::fit::Fit;
use crate::{Kind, MakeError, MakeResult};
use qassa_clone::models::ModelFile;
use qassa_engine::device::Level;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Bumped when a part's files change, so an older set-up is done again.
pub const PACK_VERSION: u32 = 1;

/// Where everything is, inside Qassa's data folder.
#[derive(Clone, Debug)]
pub struct Layout {
    pub dir: PathBuf,
}

impl Layout {
    pub fn new(dir: impl Into<PathBuf>) -> Layout {
        Layout { dir: dir.into() }
    }
    pub fn part(&self, kind: Kind) -> PathBuf {
        self.dir.join(kind.name())
    }
    pub fn models(&self, kind: Kind) -> PathBuf {
        self.part(kind).join("models")
    }
    pub fn marker(&self, kind: Kind) -> PathBuf {
        self.part(kind).join("pack.json")
    }
    /// stable-diffusion.cpp's unpacked build.
    pub fn sd_dir(&self) -> PathBuf {
        self.dir.join("sd")
    }
    pub fn sd_marker(&self) -> PathBuf {
        self.sd_dir().join("build.json")
    }
    /// The `sd-cli` program, wherever its archive put it.
    pub fn sd_cli(&self) -> Option<PathBuf> {
        let names: &[&str] = if cfg!(windows) { &["sd-cli.exe", "sd.exe"] } else { &["sd-cli", "sd"] };
        names.iter().find_map(|n| find_file(&self.sd_dir(), n, 3))
    }
    /// The folder of acestep.cpp's programs.
    pub fn ace_dir(&self) -> PathBuf {
        self.part(Kind::Music).join("bin")
    }
    /// Where made things wait before they go into a project.
    pub fn made(&self) -> PathBuf {
        self.dir.join("made")
    }
}

fn find_file(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    if depth == 0 {
        return None;
    }
    std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| find_file(&e.path(), name, depth - 1))
}

/// Which stable-diffusion.cpp build is unpacked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildMark {
    pub file: String,
    pub engine: Engine,
}

/// Written last, when a part is ready.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub pack_version: u32,
    pub kind: Kind,
    /// Seconds since 1970.
    pub installed_at: u64,
}

/// What a set-up downloads and how much room it takes.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub kind: Kind,
    pub engine: Engine,
    /// The program build to download, when it is not here yet.
    #[serde(skip)]
    pub runtime: Option<&'static Build>,
    pub download_bytes: u64,
    pub disk_bytes: u64,
}

/// Why there is no plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// This device can't run it (the fit's reason: "card", "memory", "phone").
    NotHere(&'static str),
    /// No build for this system.
    System,
    /// Its program has no pinned build in this version yet.
    NotReady,
    /// The build is for a newer system than this one (Linux: its C library,
    /// glibc, is older than the one the build was made with).
    OldSystem,
}

/// What a program build needs from the system, found before anything is
/// downloaded.
#[derive(Clone, Debug, PartialEq)]
pub struct Host {
    pub os: String,
    pub arch: String,
    /// Linux: the C library's version (major, minor), when known.
    pub glibc: Option<(u32, u32)>,
    /// Whether the Vulkan loader (the graphics card's way in) is installed.
    pub vulkan: bool,
}

impl Host {
    /// No checks beyond the system and processor: for tests and plain plans.
    pub fn plain(os: &str, arch: &str) -> Host {
        Host { os: os.into(), arch: arch.into(), glibc: None, vulkan: true }
    }

    /// This computer.
    pub fn this() -> Host {
        Host { os: std::env::consts::OS.into(), arch: std::env::consts::ARCH.into(), glibc: glibc(), vulkan: vulkan_here() }
    }
}

/// The C library's version on Linux with glibc.
fn glibc() -> Option<(u32, u32)> {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: returns a static NUL-ended string ("2.39").
        let v = unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) };
        parse_version(&v.to_string_lossy())
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    None
}

/// "2.39" as (2, 39).
pub fn parse_version(v: &str) -> Option<(u32, u32)> {
    let mut parts = v.trim().split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()?))
}

/// Whether the Vulkan loader is installed where programs look for it.
fn vulkan_here() -> bool {
    if cfg!(target_os = "linux") {
        let dirs = ["/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/usr/lib64", "/usr/lib", "/lib/x86_64-linux-gnu", "/lib64", "/lib"];
        dirs.iter().any(|d| Path::new(d).join("libvulkan.so.1").exists())
    } else if cfg!(windows) {
        std::env::var_os("SystemRoot").is_some_and(|r| Path::new(&r).join("System32").join("vulkan-1.dll").exists())
    } else {
        true
    }
}

/// The C library a build was made with (the stable-diffusion.cpp Linux
/// builds come from Ubuntu 24.04: glibc 2.39).
pub fn needs_glibc(build: &Build) -> Option<(u32, u32)> {
    (build.os == "linux").then_some((2, 39))
}

/// The build a fit asks for, if the right one is unpacked.
fn runtime_ready(layout: &Layout, build: &Build) -> bool {
    let mark: Option<BuildMark> = std::fs::read(layout.sd_marker()).ok().and_then(|b| serde_json::from_slice(&b).ok());
    mark.is_some_and(|m| m.file == build.file.file) && layout.sd_cli().is_some()
}

/// What to download and set up for `kind` on this device.
pub fn plan(kind: Kind, fit: &Fit, os: &str, arch: &str, layout: &Layout) -> Result<Plan, PlanError> {
    plan_on(kind, fit, &Host::plain(os, arch), layout)
}

/// [`plan`] for a host whose system libraries were looked at: with no
/// Vulkan loader the processor build is used, and a build made for a
/// newer system is not offered (it would download and then not start).
pub fn plan_on(kind: Kind, fit: &Fit, host: &Host, layout: &Layout) -> Result<Plan, PlanError> {
    let (os, arch) = (host.os.as_str(), host.arch.as_str());
    if fit.level == Level::NotHere {
        return Err(PlanError::NotHere(fit.reason.unwrap_or("card")));
    }
    let p = pack(kind);
    let models = qassa_clone::models::missing_bytes(p.files, &layout.models(kind));
    let runtime = match p.runtime {
        Runtime::BuiltIn => None,
        Runtime::AceStepCpp(builds) => {
            // Nothing pinned yet: not offered until an update brings a build.
            let b = builds.iter().find(|b| b.os == os && b.arch == arch).ok_or(if builds.is_empty() { PlanError::NotReady } else { PlanError::System })?;
            Some(b)
        }
        Runtime::StableDiffusionCpp => {
            let engine = if fit.engine == Engine::Vulkan && !host.vulkan { Engine::Cpu } else { fit.engine };
            let b = sd_build(os, arch, engine).ok_or(PlanError::System)?;
            if let (Some(need), Some(have)) = (needs_glibc(b), host.glibc) {
                if have < need {
                    return Err(PlanError::OldSystem);
                }
            }
            (!runtime_ready(layout, b)).then_some(b)
        }
    };
    let engine = runtime.map_or(fit.engine, |b| b.engine);
    let rt = runtime.map_or(0, |b| b.file.approx_bytes);
    // An unpacked build takes about three times its archive.
    Ok(Plan { kind, engine, runtime, download_bytes: models + rt, disk_bytes: models + rt * 3 })
}

/// Downloads and unpacks, for [`install`].
pub trait Runner {
    /// Downloads whatever of `files` is missing into `dir` (resuming,
    /// checking each against its digest).
    fn fetch(&mut self, files: &[ModelFile], dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> MakeResult<()>;
    /// Unpacks a zip archive into `dir`.
    fn unzip(&mut self, archive: &Path, dir: &Path) -> MakeResult<()>;
    /// Starts the unpacked program once (`--version`), so one that can't
    /// run here is found now, not on the first picture.
    fn check(&mut self, program: &Path) -> MakeResult<()>;
}

/// The stage being set up, for the progress bar: "program", "models", "finish".
pub type Stage = &'static str;

/// Sets `plan` up. `progress(stage, share)` returns false to stop; a
/// stopped set-up goes on from where it was next time.
pub fn install(plan: &Plan, layout: &Layout, runner: &mut dyn Runner, now: u64, progress: &mut dyn FnMut(Stage, f32) -> bool) -> MakeResult<()> {
    let kind = plan.kind;
    std::fs::create_dir_all(layout.part(kind))?;
    if let Some(build) = plan.runtime {
        let dir = if matches!(pack(kind).runtime, Runtime::AceStepCpp(_)) { layout.ace_dir() } else { layout.sd_dir() };
        // An older build goes; a download of this one stopped half way stays, to go on.
        clear_except(&dir, &format!("{}.download", build.file.file))?;
        std::fs::create_dir_all(&dir)?;
        let mut going = true;
        runner.fetch(&[build.file], &dir, &mut |d, t| {
            going = progress("program", d as f32 / t.max(1) as f32);
            going
        })?;
        if !going {
            return Err(MakeError::Cancelled);
        }
        let archive = build.file.path_in(&dir);
        runner.unzip(&archive, &dir)?;
        let _ = std::fs::remove_file(&archive);
        let _ = std::fs::remove_file(dir.join(format!("{}.verified", build.file.file)));
        if dir == layout.sd_dir() {
            let Some(cli) = layout.sd_cli() else {
                return Err(MakeError::Failed("sd-cli is not in its archive".into()));
            };
            if let Err(e) = runner.check(&cli) {
                // Not kept: it would look set up and fail on every picture.
                let _ = std::fs::remove_dir_all(&dir);
                return Err(e);
            }
            let mark = BuildMark { file: build.file.file.into(), engine: build.engine };
            std::fs::write(layout.sd_marker(), serde_json::to_vec_pretty(&mark).map_err(|e| MakeError::Failed(e.to_string()))?)?;
        }
    }
    if !progress("models", 0.0) {
        return Err(MakeError::Cancelled);
    }
    let mut going = true;
    runner.fetch(pack(kind).files, &layout.models(kind), &mut |d, t| {
        going = progress("models", d as f32 / t.max(1) as f32);
        going
    })?;
    if !going {
        return Err(MakeError::Cancelled);
    }
    let marker = Marker { pack_version: PACK_VERSION, kind, installed_at: now };
    std::fs::write(layout.marker(kind), serde_json::to_vec_pretty(&marker).map_err(|e| MakeError::Failed(e.to_string()))?)?;
    progress("finish", 1.0);
    Ok(())
}

/// Empties `dir` but for the file named `keep`.
fn clear_except(dir: &Path, keep: &str) -> MakeResult<()> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(()) };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy() == keep {
            continue;
        }
        let p = e.path();
        if p.is_dir() {
            std::fs::remove_dir_all(&p)?;
        } else {
            std::fs::remove_file(&p)?;
        }
    }
    Ok(())
}

/// Whether there is room for a set-up taking `disk_bytes`, with `free_bytes`
/// free: what it takes, and 2 GB to spare for videos and exports.
pub fn room_for(disk_bytes: u64, free_bytes: u64) -> bool {
    free_bytes >= disk_bytes.saturating_add(2_000_000_000)
}

/// Whether a part is set up and current.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub installed: bool,
    /// Room its folder takes now (with the shared program, for pictures and clips).
    pub bytes: u64,
    /// Bytes of an unfinished download, kept to resume.
    pub partial: u64,
}

pub fn status(kind: Kind, layout: &Layout) -> Status {
    let marker: Option<Marker> = std::fs::read(layout.marker(kind)).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let files_here = pack(kind).files.iter().all(|f| std::fs::metadata(f.path_in(&layout.models(kind))).is_ok_and(|m| m.len() > 0));
    let program = match pack(kind).runtime {
        Runtime::StableDiffusionCpp => layout.sd_cli().is_some(),
        Runtime::BuiltIn => true,
        Runtime::AceStepCpp(_) => layout.ace_dir().is_dir(),
    };
    let installed = marker.is_some_and(|m| m.pack_version == PACK_VERSION) && files_here && program;
    let partial = folder_bytes_matching(&layout.models(kind), ".download");
    Status { installed, bytes: folder_bytes(&layout.part(kind)), partial }
}

fn folder_bytes(dir: &Path) -> u64 {
    folder_bytes_matching(dir, "")
}

fn folder_bytes_matching(dir: &Path, suffix: &str) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => folder_bytes_matching(&e.path(), suffix),
            Ok(t) if t.is_file() && e.file_name().to_string_lossy().ends_with(suffix) => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// Deletes a part, and stable-diffusion.cpp once neither pictures nor clips need it.
pub fn remove(kind: Kind, layout: &Layout) -> MakeResult<()> {
    let dir = layout.part(kind);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    let sd_used = [Kind::Picture, Kind::Clip].iter().any(|k| layout.part(*k).exists());
    if !sd_used && layout.sd_dir().exists() {
        std::fs::remove_dir_all(layout.sd_dir())?;
    }
    Ok(())
}

/// Downloads and unpacks for real.
#[derive(Default)]
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn fetch(&mut self, files: &[ModelFile], dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> MakeResult<()> {
        Ok(qassa_clone::models::prepare(files, dir, progress)?)
    }

    fn unzip(&mut self, archive: &Path, dir: &Path) -> MakeResult<()> {
        unzip(archive, dir)
    }

    fn check(&mut self, program: &Path) -> MakeResult<()> {
        check_program(program, std::time::Duration::from_secs(30))
    }
}

/// Runs `program --version`; an error says, in its last words, why it
/// does not start (a missing library, a too-old system).
pub fn check_program(program: &Path, wait: std::time::Duration) -> MakeResult<()> {
    let mut cmd = std::process::Command::new(program);
    cmd.arg("--version").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    if let Some(dir) = program.parent().filter(|d| !d.as_os_str().is_empty()) {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    crate::child::prepare(&mut cmd);
    let _running = crate::child::Running::start();
    let mut child = cmd.spawn().map_err(|e| MakeError::Runtime(e.to_string()))?;
    crate::child::adopt(&child);
    let end = std::time::Instant::now() + wait;
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            let mut said = String::new();
            if let Some(mut e) = child.stderr.take() {
                use std::io::Read;
                let _ = e.read_to_string(&mut said);
            }
            let last = said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_owned();
            return Err(MakeError::Runtime(if last.is_empty() { format!("exit {status}") } else { last }));
        }
        if std::time::Instant::now() >= end || crate::child::closing() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(MakeError::Runtime("it did not answer".into()));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Unpacks a zip archive into `dir`, refusing any entry that would land
/// outside it. Programs are made runnable.
pub fn unzip(archive: &Path, dir: &Path) -> MakeResult<()> {
    let bad = |e: zip::result::ZipError| MakeError::Failed(format!("could not unpack: {e}"));
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive)?).map_err(bad)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(bad)?;
        let Some(name) = entry.enclosed_name() else {
            return Err(MakeError::Failed("unsafe path in the archive".to_owned()));
        };
        let to = dir.join(name);
        if entry.is_dir() {
            std::fs::create_dir_all(&to)?;
            continue;
        }
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut out = std::fs::File::create(&to)?;
        std::io::copy(&mut entry, &mut out)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(())
}

/// A stand-in that downloads nothing: it writes small files in place of the
/// real ones, and an `sd-cli` in place of the archive's.
#[derive(Default)]
pub struct FakeRunner {
    pub fetched: Vec<String>,
    /// Pretend each file takes this long (for the app's test mode).
    pub pause: std::time::Duration,
    /// The unpacked program does not start, saying this.
    pub broken: Option<String>,
}

impl Runner for FakeRunner {
    fn fetch(&mut self, files: &[ModelFile], dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> MakeResult<()> {
        let total = files.iter().map(|f| f.approx_bytes).sum::<u64>().max(1);
        let mut done = 0;
        for f in files {
            std::thread::sleep(self.pause);
            let path = f.path_in(dir);
            if let Some(p) = path.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::write(&path, b"stand-in")?;
            self.fetched.push(f.file.to_owned());
            done += f.approx_bytes;
            if !progress(done, total) {
                return Err(MakeError::Cancelled);
            }
        }
        Ok(())
    }

    fn unzip(&mut self, _archive: &Path, dir: &Path) -> MakeResult<()> {
        let bin = dir.join("build");
        std::fs::create_dir_all(&bin)?;
        std::fs::write(bin.join(if cfg!(windows) { "sd-cli.exe" } else { "sd-cli" }), b"stand-in")?;
        Ok(())
    }

    fn check(&mut self, _program: &Path) -> MakeResult<()> {
        match &self.broken {
            Some(why) => Err(MakeError::Runtime(why.clone())),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::fit;
    use qassa_engine::device::{Facts, Gpu};

    fn temp(name: &str) -> Layout {
        let d = std::env::temp_dir().join(format!("qassa-make-pack-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Layout::new(d)
    }

    fn gamer() -> Facts {
        Facts {
            os: "linux".into(),
            cores: 8,
            memory_gb: 32.0,
            gpus: vec![Gpu { name: "RTX".into(), vendor: "nvidia".into(), discrete: true, memory_gb: Some(12.0) }],
            ..Facts::default()
        }
    }

    #[test]
    fn the_plan_shows_the_size_and_shares_the_program() {
        let layout = temp("plan");
        let f = fit(Kind::Picture, &gamer());
        let p = plan(Kind::Picture, &f, "linux", "x86_64", &layout).unwrap();
        assert_eq!(p.engine, Engine::Vulkan);
        assert_eq!(p.runtime.unwrap().file.file, "sd-master-2f88688-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip");
        assert_eq!(p.download_bytes, pack(Kind::Picture).model_bytes() + p.runtime.unwrap().file.approx_bytes);
        // Depth needs nothing but its model.
        let d = plan(Kind::Depth, &fit(Kind::Depth, &gamer()), "linux", "x86_64", &layout).unwrap();
        assert!(d.runtime.is_none() && d.download_bytes == 99_060_839);
        // Music: its program isn't pinned yet, so it is not offered.
        assert_eq!(plan(Kind::Music, &fit(Kind::Music, &gamer()), "linux", "x86_64", &layout), Err(PlanError::NotReady));
        // Can't run here: no plan, with the reason.
        let weak = Facts { memory_gb: 8.0, gpus: vec![], ..gamer() };
        assert_eq!(plan(Kind::Clip, &fit(Kind::Clip, &weak), "linux", "x86_64", &layout), Err(PlanError::NotHere("memory")));
        assert_eq!(plan(Kind::Picture, &f, "freebsd", "x86_64", &layout), Err(PlanError::System));
    }

    #[test]
    fn a_part_sets_up_and_the_shared_program_stays_while_used() {
        let layout = temp("install");
        let f = fit(Kind::Picture, &gamer());
        let p = plan(Kind::Picture, &f, "linux", "x86_64", &layout).unwrap();
        let mut runner = FakeRunner::default();
        let mut stages = Vec::new();
        install(&p, &layout, &mut runner, 7, &mut |s, _| {
            stages.push(s);
            true
        })
        .unwrap();
        assert_eq!(stages.first(), Some(&"program"));
        assert_eq!(stages.last(), Some(&"finish"));
        assert!(status(Kind::Picture, &layout).installed);
        assert!(layout.sd_cli().is_some());
        assert!(runner.fetched.contains(&"z_image_turbo-Q4_K.gguf".to_owned()));
        // Clips use the program already here: it is not downloaded again.
        let c = plan(Kind::Clip, &fit(Kind::Clip, &gamer()), "linux", "x86_64", &layout).unwrap();
        assert!(c.runtime.is_none(), "shared");
        install(&c, &layout, &mut FakeRunner::default(), 8, &mut |_, _| true).unwrap();
        assert!(status(Kind::Clip, &layout).installed);
        // Removing pictures keeps the program for clips; removing both removes it.
        remove(Kind::Picture, &layout).unwrap();
        assert!(!status(Kind::Picture, &layout).installed && layout.sd_cli().is_some());
        remove(Kind::Clip, &layout).unwrap();
        assert!(layout.sd_cli().is_none() && !layout.sd_dir().exists());
        // An older set-up is done again.
        let d = plan(Kind::Depth, &fit(Kind::Depth, &gamer()), "linux", "x86_64", &layout).unwrap();
        install(&d, &layout, &mut FakeRunner::default(), 9, &mut |_, _| true).unwrap();
        let mut m: Marker = serde_json::from_slice(&std::fs::read(layout.marker(Kind::Depth)).unwrap()).unwrap();
        m.pack_version = 0;
        std::fs::write(layout.marker(Kind::Depth), serde_json::to_vec(&m).unwrap()).unwrap();
        assert!(!status(Kind::Depth, &layout).installed);
        let _ = std::fs::remove_dir_all(&layout.dir);
    }

    #[test]
    fn the_system_is_checked_before_anything_downloads() {
        let layout = temp("host");
        let f = fit(Kind::Picture, &gamer());
        let new = Host { glibc: Some((2, 39)), ..Host::plain("linux", "x86_64") };
        assert_eq!(plan_on(Kind::Picture, &f, &new, &layout).unwrap().engine, Engine::Vulkan);
        // An older Linux: the build would not start, so it is not offered.
        let old = Host { glibc: Some((2, 35)), ..new.clone() };
        assert_eq!(plan_on(Kind::Picture, &f, &old, &layout), Err(PlanError::OldSystem));
        // Depth needs no program: fine anywhere.
        assert!(plan_on(Kind::Depth, &fit(Kind::Depth, &gamer()), &old, &layout).is_ok());
        // No Vulkan loader: the processor build instead.
        let novk = Host { vulkan: false, ..new };
        let p = plan_on(Kind::Picture, &f, &novk, &layout).unwrap();
        assert_eq!(p.engine, Engine::Cpu);
        assert!(!p.runtime.unwrap().file.file.contains("vulkan"));
        assert_eq!(parse_version("2.39"), Some((2, 39)));
        assert_eq!(parse_version("2.31-0ubuntu9"), Some((2, 31)));
        assert_eq!(parse_version("x"), None);
        assert!(room_for(6_700_000_000, 10_000_000_000) && !room_for(6_700_000_000, 7_000_000_000));
    }

    #[test]
    fn a_program_that_does_not_start_is_not_kept() {
        let layout = temp("broken");
        let p = plan(Kind::Picture, &fit(Kind::Picture, &gamer()), "linux", "x86_64", &layout).unwrap();
        let mut runner = FakeRunner { broken: Some("libvulkan.so.1: cannot open shared object file".into()), ..FakeRunner::default() };
        let e = install(&p, &layout, &mut runner, 1, &mut |_, _| true).unwrap_err();
        assert!(matches!(e, MakeError::Runtime(ref w) if w.contains("libvulkan")), "{e}");
        assert!(layout.sd_cli().is_none() && !status(Kind::Picture, &layout).installed);
        // For real: a program that says why it fails, and one that is fine.
        #[cfg(unix)]
        {
            let dir = layout.dir.join("bin");
            std::fs::create_dir_all(&dir).unwrap();
            let bad = dir.join("bad");
            std::fs::write(&bad, "#!/bin/sh\necho 'GLIBC_2.39 not found' >&2\nexit 1\n").unwrap();
            let good = dir.join("good");
            std::fs::write(&good, "#!/bin/sh\necho 'stable-diffusion.cpp version master'\n").unwrap();
            use std::os::unix::fs::PermissionsExt;
            for p in [&bad, &good] {
                std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            let e = check_program(&bad, std::time::Duration::from_secs(10)).unwrap_err();
            assert!(e.to_string().contains("GLIBC_2.39"), "{e}");
            check_program(&good, std::time::Duration::from_secs(10)).unwrap();
        }
        let _ = std::fs::remove_dir_all(&layout.dir);
    }

    #[test]
    fn a_stopped_program_download_goes_on_from_where_it_was() {
        let layout = temp("resume-program");
        let p = plan(Kind::Picture, &fit(Kind::Picture, &gamer()), "linux", "x86_64", &layout).unwrap();
        let build = p.runtime.unwrap();
        std::fs::create_dir_all(layout.sd_dir().join("old")).unwrap();
        let part = layout.sd_dir().join(format!("{}.download", build.file.file));
        std::fs::write(&part, b"half of it").unwrap();
        // Stopped as the models start: the program's part file was kept until it finished.
        struct Peek(bool);
        impl Runner for Peek {
            fn fetch(&mut self, files: &[ModelFile], dir: &Path, _: &mut dyn FnMut(u64, u64) -> bool) -> MakeResult<()> {
                if !self.0 {
                    self.0 = true;
                    assert!(dir.join(format!("{}.download", files[0].file)).exists(), "the half download is still here");
                    assert!(!dir.join("old").exists(), "the older build is gone");
                }
                Err(MakeError::Cancelled)
            }
            fn unzip(&mut self, _: &Path, _: &Path) -> MakeResult<()> {
                Ok(())
            }
            fn check(&mut self, _: &Path) -> MakeResult<()> {
                Ok(())
            }
        }
        let mut peek = Peek(false);
        assert!(install(&p, &layout, &mut peek, 1, &mut |_, _| true).is_err());
        assert!(peek.0);
        let _ = std::fs::remove_dir_all(&layout.dir);
    }

    #[test]
    fn a_stopped_setup_leaves_no_mark() {
        let layout = temp("stop");
        let p = plan(Kind::Depth, &fit(Kind::Depth, &gamer()), "linux", "x86_64", &layout).unwrap();
        let r = install(&p, &layout, &mut FakeRunner::default(), 1, &mut |s, _| s != "models");
        assert!(matches!(r, Err(MakeError::Cancelled)));
        assert!(!layout.marker(Kind::Depth).exists() && !status(Kind::Depth, &layout).installed);
        let _ = std::fs::remove_dir_all(&layout.dir);
    }

    #[test]
    fn an_archive_is_unpacked_safely() {
        use std::io::Write;
        let layout = temp("zip");
        std::fs::create_dir_all(&layout.dir).unwrap();
        let archive = layout.dir.join("sd.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            z.start_file("build/bin/sd-cli", opts).unwrap();
            z.write_all(b"#!/bin/sh\n").unwrap();
            z.finish().unwrap();
        }
        let to = layout.sd_dir();
        unzip(&archive, &to).unwrap();
        assert!(layout.sd_cli().is_some());
        let evil = layout.dir.join("evil.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&evil).unwrap());
            z.start_file("../../outside", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
        }
        assert!(unzip(&evil, &to).is_err(), "nothing lands outside the folder");
        let _ = std::fs::remove_dir_all(&layout.dir);
    }
}
