//! The "Presenter pack": the lip-sync model needs PyTorch, which Qassa does
//! not carry. When the person asks for it (after seeing the size and what
//! this computer can do), Qassa sets up, inside its own data folder:
//!
//! 1. `uv` (Astral, MIT/Apache-2.0), a pinned release checked against its
//!    SHA-256;
//! 2. its own Python 3.10, installed by uv (nothing changes in the system);
//! 3. the helper's packages from a lock file with every file's hash
//!    (`helper/requirements-<os>.lock`), then PyTorch for the graphics card
//!    (CUDA for NVIDIA, ROCm for AMD on Linux, Metal on a Mac) from a lock
//!    of its own, every file's hash too (`helper/torch-<kind>.lock`), both
//!    with `--require-hashes --no-deps` and no package index or setting
//!    taken from the computer's environment;
//! 4. the helper script (`helper/helper.py`) and the model files, each at a
//!    fixed revision and checked against its digest.
//!
//! Removing the pack deletes that folder. [`plan`] decides what to do from
//! the device's facts; [`install`] does it through a [`Runner`], so the
//! steps are tested without a network.

use crate::faces::SFACE;
use crate::{PresenterError, PresenterResult};
use qassa_clone::hf;
use qassa_clone::models::{Digest, ModelFile};
use qassa_engine::device::{Accel, PresenterFit};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Bumped when the helper, its packages or its models change, so an older
/// pack is set up again.
pub const PACK_VERSION: u32 = 2;
pub const UV_VERSION: &str = "0.13.12";
pub const PYTHON: &str = "3.10";
/// The PyTorch every torch lock pins.
pub const TORCH: [&str; 2] = ["torch==2.5.1", "torchvision==0.20.1"];
/// Where packages come from when the lock does not say: PyPI.
pub const PYPI: &str = "https://pypi.org/simple";
pub const HELPER: &str = include_str!("../helper/helper.py");

/// One uv release file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UvBuild {
    pub os: &'static str,
    pub arch: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub approx_bytes: u64,
}

/// SHA-256 sums from the release's own `.sha256` files.
pub const UV_BUILDS: [UvBuild; 4] = [
    UvBuild {
        os: "linux",
        arch: "x86_64",
        file: "uv-x86_64-unknown-linux-gnu.tar.gz",
        url: "https://github.com/astral-sh/uv/releases/download/0.13.12/uv-x86_64-unknown-linux-gnu.tar.gz",
        sha256: "0bc2e0afabc7791518b20545e54bc5dec8c401b4063ce4b5060133a73210f8ee",
        approx_bytes: 17_324_785,
    },
    UvBuild {
        os: "linux",
        arch: "aarch64",
        file: "uv-aarch64-unknown-linux-gnu.tar.gz",
        url: "https://github.com/astral-sh/uv/releases/download/0.13.12/uv-aarch64-unknown-linux-gnu.tar.gz",
        sha256: "33566e9a9736a658745e843cae59e9d749c46b370ec1a96394a1bbae4cfc64bc",
        approx_bytes: 16_500_000,
    },
    UvBuild {
        os: "windows",
        arch: "x86_64",
        file: "uv-x86_64-pc-windows-msvc.zip",
        url: "https://github.com/astral-sh/uv/releases/download/0.13.12/uv-x86_64-pc-windows-msvc.zip",
        sha256: "12c4aa5774d2924cbc8b9b7a6b351951f9dfc5d7f11995742ed558434114bd1d",
        approx_bytes: 19_000_000,
    },
    UvBuild {
        os: "macos",
        arch: "aarch64",
        file: "uv-aarch64-apple-darwin.tar.gz",
        url: "https://github.com/astral-sh/uv/releases/download/0.13.12/uv-aarch64-apple-darwin.tar.gz",
        sha256: "d905e1a64548255c3ed1235fc933e5f7d0d5b7351d2b458c715d47577fe1412c",
        approx_bytes: 16_000_000,
    },
];

pub fn uv_build(os: &str, arch: &str) -> Option<&'static UvBuild> {
    UV_BUILDS.iter().find(|b| b.os == os && b.arch == arch)
}

/// The lock file of the helper's packages for this system (x86-64 Linux
/// and Windows, Apple silicon Macs).
pub fn lock_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some(include_str!("../helper/requirements-linux.lock")),
        ("windows", "x86_64") => Some(include_str!("../helper/requirements-windows.lock")),
        ("macos", "aarch64") => Some(include_str!("../helper/requirements-macos.lock")),
        _ => None,
    }
}

/// Where PyTorch for the card comes from: PyPI for NVIDIA on Linux (its
/// wheels are the CUDA 12.4 build) and for Macs; PyTorch's own index for
/// NVIDIA on Windows and AMD on Linux.
pub fn torch_index(accel: Accel, os: &str) -> &'static str {
    match (accel, os) {
        (Accel::Cuda, "windows") => "https://download.pytorch.org/whl/cu124",
        (Accel::Rocm, _) => "https://download.pytorch.org/whl/rocm6.2",
        _ => PYPI,
    }
}

/// The lock of PyTorch's files for the card on this system (every file's
/// hash), if there is one.
pub fn torch_lock_for(os: &str, accel: Accel) -> Option<&'static str> {
    match (os, accel) {
        ("linux", Accel::Cuda) => Some(include_str!("../helper/torch-linux-cuda.lock")),
        ("windows", Accel::Cuda) => Some(include_str!("../helper/torch-windows-cuda.lock")),
        ("linux", Accel::Rocm) => Some(include_str!("../helper/torch-linux-rocm.lock")),
        ("macos", Accel::Mps) => Some(include_str!("../helper/torch-macos.lock")),
        _ => None,
    }
}

/// The packages a lock pins ("name==version" lines).
pub fn lock_pins(lock: &str) -> Vec<&str> {
    lock.lines().filter(|l| l.chars().next().is_some_and(|c| c.is_ascii_lowercase())).map(|l| l.trim_end_matches(['\\', ' '])).collect()
}

/// Whether every pin in `lock` has at least one hash.
pub fn fully_hashed(lock: &str) -> bool {
    let mut pins = 0;
    let mut hashed = 0;
    let mut open = false;
    for line in lock.lines() {
        if line.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
            pins += 1;
            open = true;
        } else if open && line.trim_start().starts_with("--hash=sha256:") {
            hashed += 1;
            open = false;
        }
    }
    pins > 0 && hashed == pins
}

/// The model files, in the pack's "models" folder. MuseTalk 1.5 (MIT), the
/// VAE it was trained with (stabilityai/sd-vae-ft-mse, MIT), Whisper tiny
/// (MIT) for the sound, and SFace (Apache-2.0) for the face check.
/// Each at a fixed revision of its repository, with its digest (SHA-256 for
/// the large files; Git's SHA-1 for the small config files, the only digest
/// published for those).
pub const MODELS: [ModelFile; 8] = [
    ModelFile {
        file: "musetalkV15/unet.pth",
        url: hf!("TMElyralab/MuseTalk", "2bcb936e2fddb4d86db4c62fd45b387d0c061571", "musetalkV15/unet.pth"),
        approx_bytes: 3_400_074_924,
        digest: Digest::Sha256("7ebf6c98c181e20838e4c0054e96e944ac60d5d692cc01db42839fe11b787007"),
    },
    ModelFile {
        file: "musetalkV15/musetalk.json",
        url: hf!("TMElyralab/MuseTalk", "2bcb936e2fddb4d86db4c62fd45b387d0c061571", "musetalkV15/musetalk.json"),
        approx_bytes: 748,
        digest: Digest::GitBlobSha1("b822db87e503a283fbbee73617f89dcd294cb91c"),
    },
    ModelFile {
        file: "sd-vae/config.json",
        url: hf!("stabilityai/sd-vae-ft-mse", "31f26fdeee1355a5c34592e401dd41e45d25a493", "config.json"),
        approx_bytes: 547,
        digest: Digest::GitBlobSha1("0db26717579be63eb0ddbf15b43faa43700dfe5a"),
    },
    ModelFile {
        file: "sd-vae/diffusion_pytorch_model.safetensors",
        url: hf!("stabilityai/sd-vae-ft-mse", "31f26fdeee1355a5c34592e401dd41e45d25a493", "diffusion_pytorch_model.safetensors"),
        approx_bytes: 334_643_276,
        digest: Digest::Sha256("a1d993488569e928462932c8c38a0760b874d166399b14414135bd9c42df5815"),
    },
    ModelFile {
        file: "whisper/config.json",
        url: hf!("openai/whisper-tiny", "169d4a4341b33bc18d8881c4b69c2e104e1cc0af", "config.json"),
        approx_bytes: 1_983,
        digest: Digest::GitBlobSha1("417aa9de49a132dd3eb6a56d3be2718b15f08917"),
    },
    ModelFile {
        file: "whisper/preprocessor_config.json",
        url: hf!("openai/whisper-tiny", "169d4a4341b33bc18d8881c4b69c2e104e1cc0af", "preprocessor_config.json"),
        approx_bytes: 184_990,
        digest: Digest::GitBlobSha1("c2048dfa9fd94a052e62e908d2c4dfb18534b4d2"),
    },
    ModelFile {
        file: "whisper/model.safetensors",
        url: hf!("openai/whisper-tiny", "169d4a4341b33bc18d8881c4b69c2e104e1cc0af", "model.safetensors"),
        approx_bytes: 151_061_672,
        digest: Digest::Sha256("7ebd0e69e78190ffe1438491fa05cc1f5c1aa3a4c4db3bc1723adbb551ea2395"),
    },
    SFACE,
];

/// What happens, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StepKind {
    /// Download and unpack uv.
    Uv,
    /// Python and the helper's own environment.
    Python,
    /// The helper's packages, from the lock file.
    Packages,
    /// PyTorch for the graphics card.
    Torch,
    /// The model files.
    Models,
    /// The helper script, and the mark that the pack is ready.
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub kind: StepKind,
    /// About how much it downloads.
    pub download: u64,
    /// About how much room it takes once set up.
    pub disk: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub accel: Accel,
    #[serde(skip)]
    pub uv: &'static UvBuild,
    #[serde(skip)]
    pub os: &'static str,
    #[serde(skip)]
    pub arch: &'static str,
    pub steps: Vec<Step>,
    pub download_bytes: u64,
    pub disk_bytes: u64,
}

/// Why there is no plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// This computer can't run it (the device fit's reason).
    NotHere(&'static str),
    /// No uv or lock file for this system.
    System,
    /// This card's PyTorch is not pinned in this version yet (its lock has
    /// no hashes): not offered until an update brings it.
    NotReady,
}

/// Rounded sizes by what runs the models (download, disk).
fn torch_size(accel: Accel) -> (u64, u64) {
    match accel {
        // torch for CUDA with NVIDIA's libraries.
        Accel::Cuda => (3_200_000_000, 6_500_000_000),
        Accel::Rocm => (4_400_000_000, 13_000_000_000),
        Accel::Mps | Accel::None => (90_000_000, 350_000_000),
    }
}

fn os_name(os: &str) -> Option<&'static str> {
    ["linux", "windows", "macos"].into_iter().find(|o| *o == os)
}

fn arch_name(arch: &str) -> Option<&'static str> {
    ["x86_64", "aarch64"].into_iter().find(|a| *a == arch)
}

/// What to download and set up for this computer. `models_missing` is the
/// models still to download (all of them on a first install).
pub fn plan(fit: &PresenterFit, os: &str, arch: &str, models_missing: u64) -> Result<Plan, PlanError> {
    if fit.accel == Accel::None {
        return Err(PlanError::NotHere(fit.reason.unwrap_or("card")));
    }
    let (Some(os), Some(arch)) = (os_name(os), arch_name(arch)) else {
        return Err(PlanError::System);
    };
    let uv = uv_build(os, arch).ok_or(PlanError::System)?;
    lock_for(os, arch).ok_or(PlanError::System)?;
    if !torch_lock_for(os, fit.accel).is_some_and(fully_hashed) {
        return Err(PlanError::NotReady);
    }
    let (torch_down, torch_disk) = torch_size(fit.accel);
    let steps = vec![
        Step { kind: StepKind::Uv, download: uv.approx_bytes, disk: 50_000_000 },
        Step { kind: StepKind::Python, download: 30_000_000, disk: 120_000_000 },
        Step { kind: StepKind::Packages, download: 350_000_000, disk: 1_200_000_000 },
        Step { kind: StepKind::Torch, download: torch_down, disk: torch_disk },
        Step { kind: StepKind::Models, download: models_missing, disk: models_missing },
        Step { kind: StepKind::Finish, download: 0, disk: HELPER.len() as u64 },
    ];
    Ok(Plan { accel: fit.accel, uv, os, arch, download_bytes: steps.iter().map(|s| s.download).sum(), disk_bytes: steps.iter().map(|s| s.disk).sum(), steps })
}

/// Where everything is inside the pack's folder.
#[derive(Clone, Debug)]
pub struct Layout {
    pub dir: PathBuf,
}

impl Layout {
    pub fn new(dir: impl Into<PathBuf>) -> Layout {
        Layout { dir: dir.into() }
    }
    pub fn uv_dir(&self) -> PathBuf {
        self.dir.join("uv")
    }
    /// The uv program, wherever the archive put it inside its folder.
    pub fn uv(&self) -> Option<PathBuf> {
        let name = if cfg!(windows) { "uv.exe" } else { "uv" };
        find_file(&self.uv_dir(), name, 2)
    }
    pub fn venv(&self) -> PathBuf {
        self.dir.join("venv")
    }
    pub fn python(&self) -> PathBuf {
        if cfg!(windows) {
            self.venv().join("Scripts").join("python.exe")
        } else {
            self.venv().join("bin").join("python")
        }
    }
    pub fn models(&self) -> PathBuf {
        self.dir.join("models")
    }
    pub fn helper(&self) -> PathBuf {
        self.dir.join("helper.py")
    }
    pub fn lock(&self) -> PathBuf {
        self.dir.join("requirements.lock")
    }
    pub fn torch_lock(&self) -> PathBuf {
        self.dir.join("torch.lock")
    }
    pub fn marker(&self) -> PathBuf {
        self.dir.join("pack.json")
    }
    pub fn log(&self) -> PathBuf {
        self.dir.join("helper.log")
    }
    /// What uv is told, so it keeps everything inside the pack. Whatever
    /// the computer's environment says about uv, pip or Python is not passed
    /// on at all ([`cleared_env`]).
    pub fn uv_env(&self) -> Vec<(String, String)> {
        vec![
            ("UV_CACHE_DIR".into(), self.dir.join("cache").display().to_string()),
            ("UV_PYTHON_INSTALL_DIR".into(), self.dir.join("python").display().to_string()),
            ("UV_PYTHON_PREFERENCE".into(), "only-managed".into()),
            ("UV_NO_CONFIG".into(), "1".into()),
        ]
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

/// Settings from the computer's environment that could send uv to another
/// package index or change what Python loads: never passed to the pack's
/// programs (`UV_*`, `PIP_*`, `PYTHON*`, and the system's proxy-free CA
/// overrides stay as they are).
pub fn cleared_env(vars: impl Iterator<Item = String>) -> Vec<String> {
    vars.filter(|k| {
        let up = k.to_ascii_uppercase();
        up.starts_with("UV_") || up.starts_with("PIP_") || up.starts_with("PYTHON") || up == "VIRTUAL_ENV" || up == "CONDA_PREFIX"
    })
    .collect()
}

/// Written last, when everything is in place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marker {
    pub pack_version: u32,
    pub accel: Accel,
    pub uv: String,
    /// Seconds since 1970.
    pub installed_at: u64,
}

/// Whether the pack is there and current.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub installed: bool,
    /// An older pack: set up again before use.
    pub outdated: bool,
    pub accel: Option<Accel>,
    /// Room the folder takes now.
    pub bytes: u64,
}

pub fn status(layout: &Layout) -> Status {
    let marker: Option<Marker> = std::fs::read(layout.marker()).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let ready = marker.is_some() && layout.python().is_file() && layout.helper().is_file();
    let current = marker.as_ref().is_some_and(|m| m.pack_version == PACK_VERSION);
    Status { installed: ready && current, outdated: ready && !current, accel: marker.map(|m| m.accel), bytes: folder_bytes(&layout.dir) }
}

fn folder_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => folder_bytes(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// Deletes the pack.
pub fn remove(layout: &Layout) -> PresenterResult<()> {
    if layout.dir.exists() {
        std::fs::remove_dir_all(&layout.dir)?;
    }
    Ok(())
}

/// Does the downloading and the running, for [`install`].
pub trait Runner {
    /// Downloads whatever of `files` is missing into `dir` (resuming).
    fn fetch(&mut self, files: &[ModelFile], dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> PresenterResult<()>;
    /// Runs a program to its end; `go()` turning false stops it.
    fn run(&mut self, program: &Path, args: &[String], env: &[(String, String)], go: &dyn Fn() -> bool) -> PresenterResult<()>;
    /// Downloads are checked against their SHA-256 (not the stand-in's
    /// placeholder files).
    fn checks_sums(&self) -> bool {
        true
    }
}

/// The program runs of each step (after uv is in place).
pub fn commands(plan: &Plan, layout: &Layout, uv: &Path) -> Vec<(StepKind, PathBuf, Vec<String>)> {
    let s = |x: &str| x.to_owned();
    let py = layout.python().display().to_string();
    let locked = |index: &str, lock: PathBuf| {
        vec![
            s("pip"),
            s("install"),
            s("--python"),
            py.clone(),
            s("--require-hashes"),
            s("--no-deps"),
            s("--index-url"),
            s(index),
            s("-r"),
            lock.display().to_string(),
        ]
    };
    vec![
        (StepKind::Python, uv.to_path_buf(), vec![s("python"), s("install"), s(PYTHON)]),
        (StepKind::Python, uv.to_path_buf(), vec![s("venv"), s("--python"), s(PYTHON), layout.venv().display().to_string()]),
        (StepKind::Packages, uv.to_path_buf(), locked(PYPI, layout.lock())),
        (StepKind::Torch, uv.to_path_buf(), locked(torch_index(plan.accel, plan.os), layout.torch_lock())),
    ]
}

/// Sets up the pack. `progress(step, share)` returns false to stop, and so
/// does `go()` (asked while a program runs); a stopped install goes on from
/// where it was next time (downloads resume, uv skips what it already has).
pub fn install(
    plan: &Plan,
    layout: &Layout,
    runner: &mut dyn Runner,
    now: u64,
    go: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(StepKind, f32) -> bool,
) -> PresenterResult<()> {
    std::fs::create_dir_all(&layout.dir)?;
    let stop = || PresenterError::Cancelled;
    // 1. uv, checked against its published SHA-256.
    if !progress(StepKind::Uv, 0.0) {
        return Err(stop());
    }
    let uv = match layout.uv() {
        Some(uv) => uv,
        None => {
            let file = ModelFile { file: plan.uv.file, url: plan.uv.url, approx_bytes: plan.uv.approx_bytes, digest: Digest::Sha256(plan.uv.sha256) };
            let mut going = true;
            runner.fetch(&[file], &layout.dir, &mut |d, t| {
                going = progress(StepKind::Uv, d as f32 / t.max(1) as f32 * 0.9);
                going
            })?;
            let archive = layout.dir.join(plan.uv.file);
            if runner.checks_sums() && crate::faces::sha256_file(&archive)? != plan.uv.sha256 {
                let _ = std::fs::remove_file(&archive);
                return Err(PresenterError::Damaged);
            }
            std::fs::create_dir_all(layout.uv_dir())?;
            let tar = PathBuf::from(if cfg!(windows) { "tar.exe" } else { "tar" });
            let args = vec!["-xf".to_owned(), archive.display().to_string(), "-C".to_owned(), layout.uv_dir().display().to_string()];
            runner.run(&tar, &args, &[], go)?;
            let _ = std::fs::remove_file(&archive);
            let _ = std::fs::remove_file(layout.dir.join(format!("{}.verified", plan.uv.file)));
            layout.uv().ok_or_else(|| PresenterError::Install("uv is not in its archive".into()))?
        }
    };
    // 2-4. Python, the packages, PyTorch.
    let lock = lock_for(plan.os, plan.arch).ok_or_else(|| PresenterError::Install("no packages for this system".into()))?;
    std::fs::write(layout.lock(), lock)?;
    let torch =
        torch_lock_for(plan.os, plan.accel).filter(|l| fully_hashed(l)).ok_or_else(|| PresenterError::Install("PyTorch is not pinned for this card".into()))?;
    std::fs::write(layout.torch_lock(), torch)?;
    let env = layout.uv_env();
    let runs = commands(plan, layout, &uv);
    for (i, (kind, program, args)) in runs.iter().enumerate() {
        if !progress(*kind, i as f32 / runs.len() as f32) {
            return Err(stop());
        }
        runner.run(program, args, &env, go)?;
    }
    // 5. The model files (with folders for the ones in folders).
    let models = layout.models();
    for f in MODELS.iter() {
        if let Some(parent) = f.path_in(&models).parent() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let mut going = true;
    runner.fetch(&MODELS, &models, &mut |d, t| {
        going = progress(StepKind::Models, d as f32 / t.max(1) as f32);
        going
    })?;
    if !going {
        return Err(stop());
    }
    // 6. The helper, then the mark.
    std::fs::write(layout.helper(), HELPER)?;
    let marker = Marker { pack_version: PACK_VERSION, accel: plan.accel, uv: UV_VERSION.into(), installed_at: now };
    std::fs::write(layout.marker(), serde_json::to_vec_pretty(&marker).map_err(|e| PresenterError::Install(e.to_string()))?)?;
    progress(StepKind::Finish, 1.0);
    Ok(())
}

/// Runs programs and downloads for real.
#[derive(Default)]
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn fetch(&mut self, files: &[ModelFile], dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> PresenterResult<()> {
        Ok(qassa_clone::models::prepare(files, dir, progress)?)
    }

    fn run(&mut self, program: &Path, args: &[String], env: &[(String, String)], go: &dyn Fn() -> bool) -> PresenterResult<()> {
        let mut cmd = std::process::Command::new(program);
        for k in cleared_env(std::env::vars_os().filter_map(|(k, _)| k.into_string().ok())) {
            cmd.env_remove(k);
        }
        cmd.args(args).envs(env.iter().map(|(k, v)| (k, v))).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null());
        cmd.stderr(std::process::Stdio::piped());
        no_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| PresenterError::Install(format!("{}: {e}", program.display())))?;
        // Read what it says on its own thread, so a full pipe never stalls it.
        let mut err = child.stderr.take();
        let said = std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(e) = err.as_mut() {
                let _ = std::io::Read::read_to_string(e, &mut s);
            }
            s
        });
        loop {
            if let Some(status) = child.try_wait()? {
                let text = said.join().unwrap_or_default();
                if status.success() {
                    return Ok(());
                }
                let tail: String = text.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
                return Err(PresenterError::Install(tail));
            }
            if !go() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(PresenterError::Cancelled);
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    }
}

/// No console window flashing up on Windows.
pub fn no_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// A stand-in that downloads and runs nothing: it writes the files the real
/// steps would leave (uv, the environment's python, empty model files), and
/// keeps what it was asked to do.
#[derive(Default)]
pub struct FakeRunner {
    pub fetched: Vec<String>,
    pub ran: Vec<Vec<String>>,
    /// Pretend each step takes this long (for the app's stand-in mode).
    pub pause: std::time::Duration,
}

impl Runner for FakeRunner {
    fn fetch(&mut self, files: &[ModelFile], dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> PresenterResult<()> {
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
                return Err(PresenterError::Cancelled);
            }
        }
        Ok(())
    }

    fn run(&mut self, program: &Path, args: &[String], _env: &[(String, String)], go: &dyn Fn() -> bool) -> PresenterResult<()> {
        std::thread::sleep(self.pause);
        if !go() {
            return Err(PresenterError::Cancelled);
        }
        let mut line = vec![program.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()];
        line.extend(args.iter().cloned());
        // Leave what the real program would.
        if line[0].starts_with("tar") {
            if let Some(to) = args.iter().position(|a| a == "-C").and_then(|i| args.get(i + 1)) {
                let dir = Path::new(to).join("uv-stand-in");
                std::fs::create_dir_all(&dir)?;
                std::fs::write(dir.join(if cfg!(windows) { "uv.exe" } else { "uv" }), b"#!/bin/sh\n")?;
            }
        }
        if args.first().map(String::as_str) == Some("venv") {
            if let Some(venv) = args.last() {
                let py = if cfg!(windows) { Path::new(venv).join("Scripts").join("python.exe") } else { Path::new(venv).join("bin").join("python") };
                std::fs::create_dir_all(py.parent().unwrap_or(Path::new(venv)))?;
                std::fs::write(py, b"")?;
            }
        }
        self.ran.push(line);
        Ok(())
    }

    fn checks_sums(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_engine::device::Level;

    fn fit(accel: Accel) -> PresenterFit {
        PresenterFit { accel, level: Level::Fast, seconds_per_second: 1.0, photo: false, reason: None }
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qassa-pack-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_plan_follows_the_card_and_shows_the_size() {
        let models: u64 = MODELS.iter().map(|m| m.approx_bytes).sum();
        let cuda = plan(&fit(Accel::Cuda), "linux", "x86_64", models).unwrap();
        let rocm = PresenterFit { accel: Accel::Rocm, ..fit(Accel::Rocm) };
        assert_eq!(
            cuda.steps.iter().map(|s| s.kind).collect::<Vec<_>>(),
            [StepKind::Uv, StepKind::Python, StepKind::Packages, StepKind::Torch, StepKind::Models, StepKind::Finish]
        );
        assert!(cuda.download_bytes > 6_000_000_000 && cuda.download_bytes < 9_000_000_000, "{}", cuda.download_bytes);
        assert!(torch_size(rocm.accel).1 > torch_size(cuda.accel).1, "ROCm's PyTorch is bigger");
        // Models already here are not counted again.
        assert_eq!(plan(&fit(Accel::Cuda), "linux", "x86_64", 0).unwrap().download_bytes, cuda.download_bytes - models);
        assert_eq!(cuda.uv.sha256.len(), 64);
        // Can't run here: no plan, with the reason; unknown systems neither.
        let none = PresenterFit { accel: Accel::None, level: Level::NotHere, seconds_per_second: 0.0, photo: false, reason: Some("cardMemory") };
        assert_eq!(plan(&none, "linux", "x86_64", 0), Err(PlanError::NotHere("cardMemory")));
        assert_eq!(plan(&fit(Accel::Cuda), "freebsd", "x86_64", 0), Err(PlanError::System));
        assert_eq!(plan(&fit(Accel::Cuda), "linux", "aarch64", 0), Err(PlanError::System), "no package lock for ARM Linux yet");
        assert!(plan(&fit(Accel::Mps), "macos", "aarch64", 0).is_ok());
    }

    #[test]
    fn pytorch_is_installed_from_a_hashed_lock_for_the_card() {
        assert_eq!(torch_index(Accel::Cuda, "windows"), "https://download.pytorch.org/whl/cu124");
        assert_eq!(torch_index(Accel::Cuda, "linux"), PYPI, "PyPI's Linux wheels are the CUDA 12.4 build");
        assert!(torch_index(Accel::Rocm, "linux").contains("rocm"));
        assert_eq!(torch_index(Accel::Mps, "macos"), PYPI);
        let layout = Layout::new("/p");
        let p = plan(&fit(Accel::Cuda), "linux", "x86_64", 0).unwrap();
        let runs = commands(&p, &layout, Path::new("/p/uv/uv"));
        for step in [StepKind::Packages, StepKind::Torch] {
            let args = &runs.iter().find(|r| r.0 == step).unwrap().2;
            assert!(args.contains(&"--require-hashes".to_owned()) && args.contains(&"--no-deps".to_owned()), "{step:?}: {args:?}");
            assert!(args.windows(2).any(|w| w[0] == "--index-url"), "{step:?}: the index is always named");
            assert!(args.windows(2).any(|w| w[0] == "-r"), "{step:?}: from a lock");
            assert!(!args.iter().any(|a| a.starts_with("torch==")), "{step:?}: never an unhashed name");
        }
        let torch = &runs.iter().find(|r| r.0 == StepKind::Torch).unwrap().2;
        assert!(torch.contains(&layout.torch_lock().display().to_string()));
        // uv keeps its cache and Python inside the pack.
        assert!(layout.uv_env().iter().all(|(_, v)| !v.contains('/') || v.starts_with("/p")));
    }

    #[test]
    fn every_torch_lock_pins_with_hashes_or_the_card_is_not_offered() {
        for (os, accel) in [("linux", Accel::Cuda), ("macos", Accel::Mps), ("windows", Accel::Cuda), ("linux", Accel::Rocm)] {
            let lock = torch_lock_for(os, accel).unwrap();
            assert!(fully_hashed(lock), "{os} {accel:?}");
            let pins = lock_pins(lock);
            assert!(pins.iter().any(|p| p.starts_with(TORCH[0])) && pins.iter().any(|p| p.starts_with(TORCH[1])), "{pins:?}");
        }
        assert!(lock_pins(torch_lock_for("linux", Accel::Cuda).unwrap()).iter().any(|p| p.starts_with("nvidia-cudnn-cu12==")));
        assert!(lock_pins(torch_lock_for("linux", Accel::Rocm).unwrap()).iter().any(|p| p.starts_with("pytorch-triton-rocm==")));
        // A card whose lock has no hashes yet: no plan, so nothing is downloaded.
        for (os, arch, accel) in [("windows", "x86_64", Accel::Cuda), ("linux", "x86_64", Accel::Rocm)] {
            let lock = torch_lock_for(os, accel).unwrap();
            if !fully_hashed(lock) {
                assert_eq!(plan(&fit(accel), os, arch, 0), Err(PlanError::NotReady));
            }
        }
        assert!(!fully_hashed("torch==2.5.1\n"));
        assert!(!fully_hashed("# only a comment\n"));
        assert!(fully_hashed("torch==2.5.1 \\\n    --hash=sha256:ab\n"));
    }

    #[test]
    fn the_environment_never_points_the_pack_elsewhere() {
        let vars = ["UV_INDEX_URL", "UV_EXTRA_INDEX_URL", "PIP_INDEX_URL", "PYTHONPATH", "PYTHONHOME", "pip_extra_index_url", "HOME", "PATH", "VIRTUAL_ENV"];
        let cleared = cleared_env(vars.iter().map(|v| v.to_string()));
        assert_eq!(cleared, ["UV_INDEX_URL", "UV_EXTRA_INDEX_URL", "PIP_INDEX_URL", "PYTHONPATH", "PYTHONHOME", "pip_extra_index_url", "VIRTUAL_ENV"]);
    }

    #[test]
    fn every_model_file_is_pinned_and_has_a_digest() {
        for f in MODELS.iter() {
            assert!(!f.url.contains("/resolve/main/"), "{}", f.url);
            assert!(f.digest != Digest::Unknown, "{}", f.file);
        }
    }

    #[test]
    fn every_lock_pins_with_hashes_and_leaves_pytorch_out() {
        for (os, arch) in [("linux", "x86_64"), ("windows", "x86_64"), ("macos", "aarch64")] {
            let lock = lock_for(os, arch).unwrap();
            let pins: Vec<&str> = lock.lines().filter(|l| l.chars().next().is_some_and(|c| c.is_ascii_lowercase())).collect();
            assert!(pins.len() > 30, "{os}");
            assert!(pins.iter().all(|l| l.contains("==")), "{os}: every package pinned");
            assert!(pins.iter().any(|l| l.starts_with("diffusers==0.30.2")));
            assert!(!pins.iter().any(|l| l.starts_with("torch==") || l.starts_with("nvidia-")), "{os}: PyTorch comes from its own index");
            assert!(lock.matches("--hash=sha256:").count() >= pins.len());
        }
    }

    #[test]
    fn the_stand_in_install_sets_up_a_pack_that_can_be_removed() {
        let layout = Layout::new(temp("install"));
        assert!(!status(&layout).installed);
        let p = plan(&fit(Accel::Cuda), "linux", "x86_64", 1).unwrap();
        let mut runner = FakeRunner::default();
        let mut steps = Vec::new();
        install(&p, &layout, &mut runner, 7, &|| true, &mut |k, _| {
            steps.push(k);
            true
        })
        .unwrap();
        assert_eq!(steps.first(), Some(&StepKind::Uv));
        assert_eq!(steps.last(), Some(&StepKind::Finish));
        assert_eq!(runner.ran[0][0], "tar", "uv is unpacked first");
        assert_eq!(&runner.ran[1][1..4], ["python", "install", "3.10"]);
        assert!(runner.fetched.contains(&"musetalkV15/unet.pth".to_owned()) && runner.fetched.contains(&"sface.onnx".to_owned()));
        let s = status(&layout);
        assert!(s.installed && !s.outdated && s.accel == Some(Accel::Cuda) && s.bytes > 0, "{s:?}");
        assert_eq!(std::fs::read_to_string(layout.helper()).unwrap(), HELPER);
        // Again: uv is already there, so it is not downloaded again.
        let mut again = FakeRunner::default();
        install(&p, &layout, &mut again, 8, &|| true, &mut |_, _| true).unwrap();
        assert!(!again.fetched.iter().any(|f| f.starts_with("uv-")));
        // An older pack is set up again.
        let mut m: Marker = serde_json::from_slice(&std::fs::read(layout.marker()).unwrap()).unwrap();
        m.pack_version = 0;
        std::fs::write(layout.marker(), serde_json::to_vec(&m).unwrap()).unwrap();
        assert!(status(&layout).outdated && !status(&layout).installed);
        remove(&layout).unwrap();
        assert!(!layout.dir.exists() && !status(&layout).installed);
        remove(&layout).unwrap();
    }

    #[test]
    fn a_stopped_install_leaves_no_mark() {
        let layout = Layout::new(temp("stop"));
        let p = plan(&fit(Accel::Cuda), "linux", "x86_64", 1).unwrap();
        let r = install(&p, &layout, &mut FakeRunner::default(), 1, &|| true, &mut |k, _| k != StepKind::Torch);
        assert!(matches!(r, Err(PresenterError::Cancelled)));
        assert!(!layout.marker().exists());
        let r = install(&p, &layout, &mut FakeRunner::default(), 1, &|| false, &mut |_, _| true);
        assert!(matches!(r, Err(PresenterError::Cancelled)), "stopped while a program runs");
        remove(&layout).unwrap();
    }

    #[test]
    fn a_damaged_uv_download_is_refused() {
        struct Bad;
        impl Runner for Bad {
            fn fetch(&mut self, files: &[ModelFile], dir: &Path, _: &mut dyn FnMut(u64, u64) -> bool) -> PresenterResult<()> {
                for f in files {
                    std::fs::write(f.path_in(dir), b"not uv")?;
                }
                Ok(())
            }
            fn run(&mut self, _: &Path, _: &[String], _: &[(String, String)], _: &dyn Fn() -> bool) -> PresenterResult<()> {
                panic!("nothing runs after a bad download")
            }
        }
        let layout = Layout::new(temp("bad"));
        let p = plan(&fit(Accel::Cuda), "linux", "x86_64", 1).unwrap();
        assert!(matches!(install(&p, &layout, &mut Bad, 1, &|| true, &mut |_, _| true), Err(PresenterError::Damaged)));
        assert!(!layout.dir.join(p.uv.file).exists(), "the bad file is thrown away");
        remove(&layout).unwrap();
    }

    #[test]
    fn the_system_runner_runs_and_reports_failures() {
        if cfg!(windows) {
            return;
        }
        let mut r = SystemRunner;
        r.run(Path::new("sh"), &["-c".into(), "exit 0".into()], &[], &|| true).unwrap();
        let e = r.run(Path::new("sh"), &["-c".into(), "echo broken >&2; exit 3".into()], &[], &|| true).unwrap_err();
        assert!(e.to_string().contains("broken"), "{e}");
        let stopped = r.run(Path::new("sh"), &["-c".into(), "sleep 5".into()], &[], &|| false);
        assert!(matches!(stopped, Err(PresenterError::Cancelled)));
    }
}
