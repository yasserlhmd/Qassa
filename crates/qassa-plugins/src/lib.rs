//! Plugins: small sound and picture effects anyone can write, in any
//! language that builds to WebAssembly (Rust, C, Zig, AssemblyScript…).
//! They run inside a sealed box (the Wasmi interpreter): no files, no
//! network, no way out, and a limit on how long each call may take, so a
//! broken plugin can only fail its own effect. The same plugin works on
//! every system Qassa runs on, phones included. See docs/plugins.md.
//!
//! A plugin is a folder with `plugin.json` (name, kind, settings) and
//! `plugin.wasm` (or `plugin.wat`). It exports `memory`,
//! `qassa_alloc(bytes) -> ptr`, optional `qassa_reset()`, and
//! `qassa_audio(ptr, frames, rate, params, n)` (stereo f32, changed in place)
//! or `qassa_video(ptr, width, height, ms, params, n)` (RGBA bytes, in place).
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use thiserror::Error;
use wasmi::{Config, Engine, Instance, Linker, Memory, Module, Store, TypedFunc};

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("plugin {0} is not installed")]
    Unknown(String),
    #[error("plugin {0}: {1}")]
    Broken(String, String),
    #[error("plugin {0} took too long and was stopped")]
    TooSlow(String),
    #[error("{0}")]
    Io(String),
}

pub type PluginResult<T> = Result<T, PluginError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginKind {
    Audio,
    Video,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Param {
    pub id: String,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub kind: PluginKind,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub params: Vec<Param>,
    /// Comes with Qassa.
    #[serde(default)]
    pub builtin: bool,
}

/// Most settings a plugin may have.
pub const MAX_PARAMS: usize = 16;

impl Manifest {
    pub fn validate(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty() && self.id.len() <= 80 && self.id.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
        if !id_ok {
            return Err("a plugin id uses letters, digits, dots, dashes and underscores".into());
        }
        if self.name.trim().is_empty() || self.params.len() > MAX_PARAMS {
            return Err(format!("a plugin needs a name and at most {MAX_PARAMS} settings"));
        }
        if self.params.iter().any(|p| !(p.min.is_finite() && p.max.is_finite() && p.min < p.max && (p.min..=p.max).contains(&p.default))) {
            return Err("a plugin setting needs min < max and its default between them".into());
        }
        Ok(())
    }

    /// `values` brought to this plugin's settings: missing ones take their
    /// default, every one kept inside its range.
    pub fn settle(&self, values: &[f32]) -> Vec<f32> {
        self.params.iter().enumerate().map(|(i, p)| values.get(i).copied().filter(|v| v.is_finite()).unwrap_or(p.default).clamp(p.min, p.max)).collect()
    }
}

/// The plugins that come with Qassa, as text so anyone can read them.
const BUILTIN: &[(&str, &str)] = &[
    (include_str!("../builtin/echo.json"), include_str!("../builtin/echo.wat")),
    (include_str!("../builtin/crusher.json"), include_str!("../builtin/crusher.wat")),
    (include_str!("../builtin/posterize.json"), include_str!("../builtin/posterize.wat")),
    (include_str!("../builtin/scanlines.json"), include_str!("../builtin/scanlines.wat")),
];

struct Loaded {
    manifest: Manifest,
    module: Module,
}

struct Registry {
    engine: Engine,
    plugins: BTreeMap<String, Arc<Loaded>>,
    folder: Option<PathBuf>,
}

fn registry() -> &'static Mutex<Registry> {
    static R: OnceLock<Mutex<Registry>> = OnceLock::new();
    R.get_or_init(|| {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let mut plugins = BTreeMap::new();
        for (json, wat) in BUILTIN {
            let mut manifest: Manifest = serde_json::from_str(json).expect("built-in plugin manifest");
            manifest.builtin = true;
            let module = Module::new(&engine, wat.as_bytes()).expect("built-in plugin compiles");
            plugins.insert(manifest.id.clone(), Arc::new(Loaded { manifest, module }));
        }
        Mutex::new(Registry { engine, plugins, folder: None })
    })
}

/// Where installed plugins live; loads the ones already there. Returns the
/// plugins that could not be loaded, with why.
pub fn set_folder(dir: impl Into<PathBuf>) -> Vec<(PathBuf, String)> {
    let dir = dir.into();
    let mut r = registry().lock().expect("plugin registry");
    r.folder = Some(dir.clone());
    let mut bad = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                if let Err(err) = load_into(&mut r, &e.path()) {
                    bad.push((e.path(), err.to_string()));
                }
            }
        }
    }
    bad
}

fn load_into(r: &mut Registry, dir: &Path) -> PluginResult<Manifest> {
    let read = |name: &str| std::fs::read(dir.join(name));
    let json = read("plugin.json").map_err(|e| PluginError::Io(format!("{}: no plugin.json ({e})", dir.display())))?;
    let mut manifest: Manifest = serde_json::from_slice(&json).map_err(|e| PluginError::Io(format!("plugin.json does not read: {e}")))?;
    manifest.validate().map_err(|e| PluginError::Broken(manifest.id.clone(), e))?;
    manifest.builtin = false;
    if r.plugins.get(&manifest.id).is_some_and(|p| p.manifest.builtin) {
        return Err(PluginError::Broken(manifest.id.clone(), "this id belongs to a plugin that comes with Qassa".into()));
    }
    let code = read("plugin.wasm").or_else(|_| read("plugin.wat")).map_err(|_| PluginError::Broken(manifest.id.clone(), "no plugin.wasm".into()))?;
    let module = Module::new(&r.engine, &code[..]).map_err(|e| PluginError::Broken(manifest.id.clone(), e.to_string()))?;
    // It must have what its kind needs.
    let need = match manifest.kind {
        PluginKind::Audio => "qassa_audio",
        PluginKind::Video => "qassa_video",
    };
    for name in ["memory", "qassa_alloc", need] {
        if module.get_export(name).is_none() {
            return Err(PluginError::Broken(manifest.id.clone(), format!("it does not export {name}")));
        }
    }
    r.plugins.insert(manifest.id.clone(), Arc::new(Loaded { manifest: manifest.clone(), module }));
    Ok(manifest)
}

/// Installs the plugin folder `from` (copied into the plugins folder) and
/// loads it.
pub fn install(from: &Path) -> PluginResult<Manifest> {
    let mut r = registry().lock().expect("plugin registry");
    // Check it loads before copying anything.
    let manifest = load_into(&mut r, from)?;
    if let Some(folder) = r.folder.clone() {
        let to = folder.join(&manifest.id);
        std::fs::create_dir_all(&to).map_err(|e| PluginError::Io(e.to_string()))?;
        for name in ["plugin.json", "plugin.wasm", "plugin.wat", "README.md", "LICENSE"] {
            let src = from.join(name);
            if src.exists() {
                std::fs::copy(&src, to.join(name)).map_err(|e| PluginError::Io(e.to_string()))?;
            }
        }
    }
    Ok(manifest)
}

/// Removes an installed plugin (not one that comes with Qassa).
pub fn uninstall(id: &str) -> PluginResult<()> {
    let mut r = registry().lock().expect("plugin registry");
    match r.plugins.get(id) {
        None => return Err(PluginError::Unknown(id.into())),
        Some(p) if p.manifest.builtin => return Err(PluginError::Broken(id.into(), "it comes with Qassa".into())),
        _ => {}
    }
    r.plugins.remove(id);
    if let Some(folder) = &r.folder {
        let _ = std::fs::remove_dir_all(folder.join(id));
    }
    Ok(())
}

/// Every plugin, built-in ones first.
pub fn list() -> Vec<Manifest> {
    let r = registry().lock().expect("plugin registry");
    let mut all: Vec<Manifest> = r.plugins.values().map(|p| p.manifest.clone()).collect();
    all.sort_by_key(|m| (!m.builtin, m.name.to_lowercase()));
    all
}

pub fn manifest(id: &str) -> Option<Manifest> {
    registry().lock().expect("plugin registry").plugins.get(id).map(|p| p.manifest.clone())
}

/// Fuel for one call: generous for real work, stops an endless loop in well under a second.
const FUEL_PER_UNIT: u64 = 400;
const FUEL_BASE: u64 = 2_000_000;

/// One running copy of a plugin, with its own memory (an echo remembers
/// what it heard). Make one per clip and effect.
pub struct Running {
    pub manifest: Manifest,
    store: Store<()>,
    memory: Memory,
    alloc: TypedFunc<i32, i32>,
    reset: Option<TypedFunc<(), ()>>,
    audio: Option<TypedFunc<(i32, i32, i32, i32, i32), ()>>,
    video: Option<TypedFunc<(i32, i32, i32, i32, i32, i32), ()>>,
    params_at: i32,
    data_at: i32,
    data_len: usize,
}

impl Running {
    pub fn start(id: &str) -> PluginResult<Running> {
        let (engine, loaded) = {
            let r = registry().lock().expect("plugin registry");
            (r.engine.clone(), r.plugins.get(id).cloned().ok_or_else(|| PluginError::Unknown(id.into()))?)
        };
        let broken = |e: wasmi::Error| PluginError::Broken(id.into(), e.to_string());
        let mut store = Store::new(&engine, ());
        store.set_fuel(FUEL_BASE * 10).map_err(broken)?;
        let instance: Instance = Linker::<()>::new(&engine).instantiate_and_start(&mut store, &loaded.module).map_err(broken)?;
        let memory = instance.get_memory(&store, "memory").ok_or_else(|| PluginError::Broken(id.into(), "no memory".into()))?;
        let alloc = instance.get_typed_func::<i32, i32>(&store, "qassa_alloc").map_err(broken)?;
        let reset = instance.get_typed_func::<(), ()>(&store, "qassa_reset").ok();
        let audio = instance.get_typed_func(&store, "qassa_audio").ok();
        let video = instance.get_typed_func(&store, "qassa_video").ok();
        let params_at = alloc.call(&mut store, (MAX_PARAMS * 4) as i32).map_err(broken)?;
        Ok(Running { manifest: loaded.manifest.clone(), store, memory, alloc, reset, audio, video, params_at, data_at: 0, data_len: 0 })
    }

    fn room(&mut self, bytes: usize) -> PluginResult<()> {
        if bytes > self.data_len {
            let want = bytes.next_power_of_two().max(4096);
            self.store.set_fuel(FUEL_BASE).map_err(|e| self.broken(e))?;
            self.data_at = self.alloc.call(&mut self.store, want as i32).map_err(|e| self.broken(e))?;
            self.data_len = want;
        }
        let end = self.data_at as usize + bytes;
        if end > self.memory.data_size(&self.store) {
            return Err(PluginError::Broken(self.manifest.id.clone(), "its memory is too small".into()));
        }
        Ok(())
    }

    fn broken(&self, e: impl ToString) -> PluginError {
        let text = e.to_string();
        if text.to_lowercase().contains("fuel") {
            PluginError::TooSlow(self.manifest.id.clone())
        } else {
            PluginError::Broken(self.manifest.id.clone(), text)
        }
    }

    fn put_params(&mut self, values: &[f32]) -> usize {
        let settled = self.manifest.settle(values);
        let at = self.params_at as usize;
        let mem = self.memory.data_mut(&mut self.store);
        for (i, v) in settled.iter().enumerate() {
            mem[at + i * 4..at + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        settled.len()
    }

    /// Starts again from silence (after a jump in playback).
    pub fn reset(&mut self) -> PluginResult<()> {
        if let Some(f) = self.reset {
            self.store.set_fuel(FUEL_BASE * 10).map_err(|e| self.broken(e))?;
            f.call(&mut self.store, ()).map_err(|e| self.broken(e))?;
        }
        Ok(())
    }

    /// Runs a sound plugin on `samples` (stereo, interleaved) in place.
    pub fn audio(&mut self, samples: &mut [f32], rate: u32, values: &[f32]) -> PluginResult<()> {
        let f = self.audio.ok_or_else(|| PluginError::Broken(self.manifest.id.clone(), "it is not a sound plugin".into()))?;
        let bytes = samples.len() * 4;
        self.room(bytes)?;
        let n = self.put_params(values);
        let at = self.data_at as usize;
        {
            let mem = self.memory.data_mut(&mut self.store);
            for (i, s) in samples.iter().enumerate() {
                mem[at + i * 4..at + i * 4 + 4].copy_from_slice(&s.to_le_bytes());
            }
        }
        self.store.set_fuel(FUEL_BASE + FUEL_PER_UNIT * samples.len() as u64).map_err(|e| self.broken(e))?;
        f.call(&mut self.store, (self.data_at, (samples.len() / 2) as i32, rate as i32, self.params_at, n as i32)).map_err(|e| self.broken(e))?;
        let mem = self.memory.data(&self.store);
        for (i, s) in samples.iter_mut().enumerate() {
            let v = f32::from_le_bytes(mem[at + i * 4..at + i * 4 + 4].try_into().expect("4 bytes"));
            // A plugin cannot blow out the speakers.
            *s = if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 };
        }
        Ok(())
    }

    /// Runs a picture plugin on `rgba` (width × height × 4 bytes) in place.
    pub fn video(&mut self, rgba: &mut [u8], width: u32, height: u32, ms: i64, values: &[f32]) -> PluginResult<()> {
        let f = self.video.ok_or_else(|| PluginError::Broken(self.manifest.id.clone(), "it is not a picture plugin".into()))?;
        if rgba.len() != (width * height * 4) as usize {
            return Err(PluginError::Broken(self.manifest.id.clone(), "wrong picture size".into()));
        }
        self.room(rgba.len())?;
        let n = self.put_params(values);
        let at = self.data_at as usize;
        self.memory.data_mut(&mut self.store)[at..at + rgba.len()].copy_from_slice(rgba);
        self.store.set_fuel(FUEL_BASE + FUEL_PER_UNIT * (width * height) as u64).map_err(|e| self.broken(e))?;
        f.call(&mut self.store, (self.data_at, width as i32, height as i32, ms.clamp(0, i32::MAX as i64) as i32, self.params_at, n as i32))
            .map_err(|e| self.broken(e))?;
        rgba.copy_from_slice(&self.memory.data(&self.store)[at..at + rgba.len()]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_plugins_load() {
        let ids: Vec<String> = list().into_iter().map(|m| m.id).collect();
        for id in ["qassa.echo", "qassa.crusher", "qassa.posterize", "qassa.scanlines"] {
            assert!(ids.contains(&id.to_string()), "{id}");
        }
    }

    #[test]
    fn echo_repeats_a_click_later() {
        let mut p = Running::start("qassa.echo").unwrap();
        let rate = 1000;
        let mut s = vec![0.0f32; 2 * 1000];
        s[0] = 1.0;
        s[1] = 1.0;
        // 100 ms delay at 1000 Hz = 100 frames.
        p.audio(&mut s, rate, &[100.0, 0.0, 0.5]).unwrap();
        assert!((s[0] - 1.0).abs() < 1e-6);
        assert!((s[200] - 0.5).abs() < 1e-6, "echo at frame 100: {}", s[200]);
        assert!(s[400].abs() < 1e-6, "no repeats with feedback 0");
        // It remembers across calls.
        let mut more = vec![0.0f32; 2 * 200];
        let mut q = Running::start("qassa.echo").unwrap();
        let mut a = vec![0.0f32; 2 * 50];
        a[0] = 1.0;
        q.audio(&mut a, rate, &[100.0, 0.0, 1.0]).unwrap();
        q.audio(&mut more, rate, &[100.0, 0.0, 1.0]).unwrap();
        assert!((more[100] - 1.0).abs() < 1e-6, "echo lands in the next block");
    }

    #[test]
    fn crusher_steps_the_sound() {
        let mut p = Running::start("qassa.crusher").unwrap();
        let mut s: Vec<f32> = (0..200).map(|i| (i as f32 / 100.0).sin() * 0.9).collect();
        p.audio(&mut s, 48_000, &[2.0, 1.0]).unwrap();
        // 2 bits: only -1, -0.5, 0, 0.5, 1 are left.
        assert!(s.iter().all(|v| ((v * 2.0).round() - v * 2.0).abs() < 1e-6));
    }

    #[test]
    fn picture_plugins_change_pixels_and_keep_alpha() {
        let (w, h) = (8u32, 8u32);
        let mut px: Vec<u8> = (0..w * h).flat_map(|i| [(i * 4) as u8, 100, 200, 77]).collect();
        let before = px.clone();
        let mut p = Running::start("qassa.posterize").unwrap();
        p.video(&mut px, w, h, 0, &[2.0]).unwrap();
        assert!(px.chunks(4).all(|c| [0, 255].contains(&c[0]) && [0, 255].contains(&c[1]) && c[3] == 77));
        let mut tv = before.clone();
        let mut q = Running::start("qassa.scanlines").unwrap();
        q.video(&mut tv, w, h, 0, &[1.0, 1.0]).unwrap();
        // Odd rows go black, even rows stay.
        assert_eq!(&tv[..(w * 4) as usize], &before[..(w * 4) as usize]);
        assert!(tv[(w * 4) as usize..(w * 8) as usize].chunks(4).all(|c| c[0] == 0 && c[1] == 0 && c[3] == 77));
    }

    #[test]
    fn a_plugin_that_never_stops_is_stopped() {
        let dir = std::env::temp_dir().join(format!("qassa-plugin-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("plugin.json"), r#"{"id":"test.forever","name":"Forever","kind":"video","params":[]}"#).unwrap();
        std::fs::write(
            dir.join("plugin.wat"),
            r#"(module (memory (export "memory") 2)
                (func (export "qassa_alloc") (param i32) (result i32) (i32.const 1024))
                (func (export "qassa_video") (param i32 i32 i32 i32 i32 i32) (loop $l (br $l))))"#,
        )
        .unwrap();
        install(&dir).unwrap();
        let mut p = Running::start("test.forever").unwrap();
        let mut px = vec![0u8; 4 * 4 * 4];
        assert!(matches!(p.video(&mut px, 4, 4, 0, &[]), Err(PluginError::TooSlow(_))));
        uninstall("test.forever").unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bad_manifests_are_refused() {
        let m = Manifest {
            id: "x y".into(),
            name: "X".into(),
            kind: PluginKind::Audio,
            version: String::new(),
            author: String::new(),
            licence: String::new(),
            description: String::new(),
            params: vec![],
            builtin: false,
        };
        assert!(m.validate().is_err());
        let p = Param { id: "a".into(), name: "A".into(), min: 0.0, max: 1.0, default: 0.5 };
        let ok = Manifest { id: "x.y".into(), params: vec![p], ..m };
        ok.validate().unwrap();
        assert_eq!(ok.settle(&[7.0]), vec![1.0]);
        assert_eq!(ok.settle(&[]), vec![0.5]);
    }
}
