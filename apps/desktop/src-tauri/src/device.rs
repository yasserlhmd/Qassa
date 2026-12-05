//! "What this device can do": reads the system's facts, runs the engine's
//! speed test once, keeps the profile in the app's settings folder and
//! makes it again when the hardware or drivers change. Nothing leaves the
//! device.

use qassa_engine::device::{self, Facts, Gpu, Level, Profile, Tier, Verdict};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// The profile in memory once read or made.
static CURRENT: Mutex<Option<Profile>> = Mutex::new(None);

fn profile_path(app: &AppHandle) -> Option<PathBuf> {
    match std::env::var_os("QASSA_PROJECTS_DIR") {
        Some(d) => Some(PathBuf::from(d).join(".device.json")),
        None => Some(app.path().app_config_dir().ok()?.join("device.json")),
    }
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn vendor_of(name: &str) -> &'static str {
    let n = name.to_ascii_lowercase();
    if n.contains("nvidia") || n.contains("geforce") || n.contains("quadro") || n.contains("rtx") {
        "nvidia"
    } else if n.contains("amd") || n.contains("radeon") || n.contains("ati ") {
        "amd"
    } else if n.contains("intel") {
        "intel"
    } else if n.contains("apple") {
        "apple"
    } else {
        "other"
    }
}

/// Graphics cards, from the tools each system has.
fn gpus() -> Vec<Gpu> {
    let mut out: Vec<Gpu> = Vec::new();
    // A phone's graphics share its memory and have no tools to ask.
    if cfg!(mobile) {
        return out;
    }
    // NVIDIA's own tool knows the card's memory on every system.
    if let Some(text) = run("nvidia-smi", &["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"]) {
        for line in text.lines() {
            let mut parts = line.split(',');
            let name = parts.next().unwrap_or("").trim().to_owned();
            let mb: Option<f32> = parts.next().and_then(|m| m.trim().parse().ok());
            if !name.is_empty() {
                out.push(Gpu { name, vendor: "nvidia".into(), discrete: true, memory_gb: mb.map(|m| m / 1024.0) });
            }
        }
    }
    if cfg!(target_os = "linux") {
        if let Some(text) = run("lspci", &["-mm"]) {
            for line in text.lines().filter(|l| l.contains("VGA") || l.contains("3D controller") || l.contains("Display controller")) {
                let fields: Vec<&str> = line.split('"').filter(|f| !f.trim().is_empty()).collect();
                let name = fields.get(2..4).map(|f| f.join(" ")).unwrap_or_else(|| line.to_owned());
                let vendor = vendor_of(&name);
                if vendor == "nvidia" && out.iter().any(|g| g.vendor == "nvidia") {
                    continue;
                }
                out.push(Gpu { name, vendor: vendor.into(), discrete: vendor == "nvidia", memory_gb: None });
            }
        }
        // AMD cards report their own memory here.
        if let Ok(dir) = std::fs::read_dir("/sys/class/drm") {
            for e in dir.flatten() {
                let vram = e.path().join("device/mem_info_vram_total");
                if let Some(bytes) = std::fs::read_to_string(vram).ok().and_then(|t| t.trim().parse::<f64>().ok()) {
                    let gb = (bytes / 1_073_741_824.0) as f32;
                    if let Some(g) = out.iter_mut().find(|g| g.vendor == "amd" && g.memory_gb.is_none()) {
                        // Under 2 GB is the share an integrated chip borrows.
                        g.discrete = gb >= 2.0;
                        g.memory_gb = Some(gb);
                    }
                }
            }
        }
    } else if cfg!(windows) {
        let ps = "Get-CimInstance Win32_VideoController | ForEach-Object { \"$($_.Name)|$($_.AdapterRAM)\" }";
        if let Some(text) = run("powershell", &["-NoProfile", "-Command", ps]) {
            for line in text.lines() {
                let (name, ram) = line.split_once('|').unwrap_or((line, ""));
                let vendor = vendor_of(name);
                if name.trim().is_empty() || (vendor == "nvidia" && out.iter().any(|g| g.vendor == "nvidia")) {
                    continue;
                }
                // AdapterRAM stops at 4 GB; better than nothing for AMD.
                let gb = ram.trim().parse::<f64>().ok().map(|b| (b / 1_073_741_824.0) as f32);
                let discrete = vendor == "nvidia" || (vendor == "amd" && gb.is_some_and(|g| g >= 2.0));
                out.push(Gpu { name: name.trim().to_owned(), vendor: vendor.into(), discrete, memory_gb: gb });
            }
        }
    } else if cfg!(target_os = "macos") {
        if let Some(text) = run("sysctl", &["-n", "machdep.cpu.brand_string"]) {
            let name = if text.contains("Apple") { format!("{} graphics", text.trim()) } else { "Mac graphics".into() };
            out.push(Gpu { vendor: vendor_of(&name).into(), name, discrete: false, memory_gb: None });
        }
    }
    out
}

fn on_battery() -> Option<bool> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    let mut seen = false;
    for e in dir.flatten() {
        let kind = std::fs::read_to_string(e.path().join("type")).unwrap_or_default();
        if kind.trim() == "Battery" {
            seen = true;
            if std::fs::read_to_string(e.path().join("status")).unwrap_or_default().trim() == "Discharging" {
                return Some(true);
            }
        }
    }
    seen.then_some(false)
}

/// Reads the facts. Takes a moment (asks the system's tools).
pub fn facts() -> Facts {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    let cpu = sys.cpus().first().map(|c| c.brand().trim().to_owned()).unwrap_or_default();
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let home = dirs_home();
    let free_disk_gb = disks
        .list()
        .iter()
        .filter(|d| home.as_ref().is_some_and(|h| h.starts_with(d.mount_point())))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space() as f32 / 1_073_741_824.0);
    Facts {
        os: std::env::consts::OS.into(),
        cpu,
        cores: sys.cpus().len() as u32,
        arm: cfg!(target_arch = "aarch64"),
        memory_gb: sys.total_memory() as f32 / 1_073_741_824.0,
        free_disk_gb,
        on_battery: on_battery(),
        gpus: gpus(),
        nouveau: cfg!(target_os = "linux") && std::path::Path::new("/sys/module/nouveau").exists(),
    }
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn save(app: &AppHandle, p: &Profile) {
    if let Some(path) = profile_path(app) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, serde_json::to_string_pretty(p).unwrap_or_default());
    }
}

/// The saved profile, if any, without measuring anything.
pub fn saved(app: &AppHandle) -> Option<Profile> {
    if let Some(p) = CURRENT.lock().ok()?.clone() {
        return Some(p);
    }
    let p: Profile = serde_json::from_str(&std::fs::read_to_string(profile_path(app)?).ok()?).ok()?;
    Some(p)
}

/// The tier to pick models by: the profile's, else one from memory alone.
pub fn tier(app: &AppHandle) -> Tier {
    saved(app).map(|p| p.tier()).unwrap_or_else(|| {
        let mut sys = sysinfo::System::new();
        sys.refresh_memory();
        let f = Facts { memory_gb: sys.total_memory() as f32 / 1_073_741_824.0, ..Facts::default() };
        device::tier_of(&f, &device::Speed::default())
    })
}

/// The profile, made now if missing, old or `again`. Things that failed
/// earlier stay off until the drivers change.
fn current(app: &AppHandle, again: bool) -> Result<Profile, String> {
    let facts = facts();
    let old = saved(app);
    let mut p = match old.clone() {
        Some(p) if !again && !p.stale(&facts) => p,
        _ => {
            let dir = app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir());
            let _ = std::fs::create_dir_all(&dir);
            let mut made = device::build(facts.clone(), &dir, now()).map_err(|e| e.to_string())?;
            // Choices the person made survive a new test.
            if let Some(o) = old.filter(|o| o.fingerprint == made.fingerprint) {
                made.overrides = o.overrides;
                made.failed = o.failed;
            }
            made
        }
    };
    // Battery and disk change all the time: always fresh.
    p.facts.on_battery = facts.on_battery;
    p.facts.free_disk_gb = facts.free_disk_gb;
    if !qassa_media::hw_decode_allowed() && !p.failed.iter().any(|f| f == "hw-decode") {
        p.failed.push("hw-decode".into());
    }
    save(app, &p);
    *CURRENT.lock().map_err(|e| e.to_string())? = Some(p.clone());
    Ok(p)
}

/// At start-up: a graphics decoder that failed before stays off.
pub fn apply_saved(app: &AppHandle) {
    if let Some(p) = saved(app) {
        if p.failed.iter().any(|f| f == "hw-decode") {
            qassa_media::disable_hw_decode();
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    profile: Profile,
    tier: Tier,
    verdicts: Vec<Verdict>,
    tips: Vec<&'static str>,
    /// Features that run slower or not at all here.
    weak: usize,
}

fn view(app: &AppHandle, mut p: Profile) -> DeviceView {
    // The models really in use, including picks made on the AI models screen.
    for job in ["captions", "shorts"] {
        p.overrides.insert(job.into(), crate::models::chosen_size(app, job).into());
    }
    let verdicts = device::verdicts(&p);
    // Features still to come don't make a computer sound weak.
    let weak = verdicts
        .iter()
        .filter(|v| !matches!(v.feature.as_str(), "yourVoice" | "presenter"))
        .filter(|v| matches!(v.level, Level::Slower | Level::NotHere))
        .count();
    DeviceView { tier: p.tier(), tips: device::tips(&p), verdicts, weak, profile: p }
}

#[tauri::command]
pub async fn device_profile(app: AppHandle, again: Option<bool>) -> Result<DeviceView, String> {
    tauri::async_runtime::spawn_blocking(move || current(&app, again.unwrap_or(false)).map(|p| view(&app, p))).await.map_err(|e| e.to_string())?
}

/// "Use this instead" for a feature's model; None goes back to automatic.
#[tauri::command]
pub fn device_override(app: AppHandle, feature: String, value: Option<String>) -> Result<DeviceView, String> {
    let mut p = saved(&app).ok_or("Open the device screen first.")?;
    match value {
        Some(v) => p.overrides.insert(feature, v),
        None => p.overrides.remove(&feature),
    };
    save(&app, &p);
    *CURRENT.lock().map_err(|e| e.to_string())? = Some(p.clone());
    Ok(view(&app, p))
}

/// Back to automatic: no choices, nothing marked as failed.
#[tauri::command]
pub fn device_reset(app: AppHandle) -> Result<DeviceView, String> {
    let mut p = saved(&app).ok_or("Open the device screen first.")?;
    p.overrides.clear();
    p.failed.clear();
    qassa_media::enable_hw_decode();
    save(&app, &p);
    *CURRENT.lock().map_err(|e| e.to_string())? = Some(p.clone());
    crate::models::reset_choices(&app)?;
    Ok(view(&app, p))
}
