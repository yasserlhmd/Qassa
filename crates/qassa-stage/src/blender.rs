//! "Open in Blender", for people who already have Blender: Qassa never
//! ships or installs it. The scene goes out as a GLB file and Blender opens
//! with it imported; whatever is saved back as a GLB (or glTF/VRM) file can
//! come into the scene as an object.

use std::path::{Path, PathBuf};
use std::process::Command;

/// How to start Blender on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blender {
    /// A program file.
    Program(PathBuf),
    /// The Flatpak from Flathub.
    Flatpak,
    /// The Snap.
    Snap,
}

/// Where Blender is usually installed, newest versions first.
fn usual_places() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "windows") {
        for root in [std::env::var_os("ProgramFiles"), std::env::var_os("ProgramFiles(x86)")].into_iter().flatten() {
            let base = Path::new(&root).join("Blender Foundation");
            if let Ok(dirs) = std::fs::read_dir(&base) {
                let mut found: Vec<PathBuf> = dirs.flatten().map(|d| d.path().join("blender.exe")).filter(|p| p.is_file()).collect();
                found.sort();
                found.reverse();
                v.extend(found);
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            v.push(Path::new(&local).join("Programs").join("Blender Foundation").join("Blender").join("blender.exe"));
        }
    } else if cfg!(target_os = "macos") {
        v.push("/Applications/Blender.app/Contents/MacOS/Blender".into());
        if let Some(home) = std::env::var_os("HOME") {
            v.push(Path::new(&home).join("Applications/Blender.app/Contents/MacOS/Blender"));
        }
    } else {
        v.push("/usr/bin/blender".into());
        v.push("/usr/local/bin/blender".into());
        v.push("/opt/blender/blender".into());
    }
    v
}

fn on_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths).map(|d| d.join(name)).find(|p| p.is_file())
}

/// Finds Blender, if installed. `QASSA_BLENDER` names it directly.
pub fn find() -> Option<Blender> {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        return None;
    }
    if let Some(p) = std::env::var_os("QASSA_BLENDER") {
        let p = PathBuf::from(p);
        return p.is_file().then_some(Blender::Program(p));
    }
    let exe = if cfg!(target_os = "windows") { "blender.exe" } else { "blender" };
    if let Some(p) = on_path(exe) {
        return Some(Blender::Program(p));
    }
    if let Some(p) = usual_places().into_iter().find(|p| p.is_file()) {
        return Some(Blender::Program(p));
    }
    if cfg!(target_os = "linux") {
        let flatpak = ["/var/lib/flatpak/app/org.blender.Blender"]
            .iter()
            .map(PathBuf::from)
            .chain(std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share/flatpak/app/org.blender.Blender")));
        if flatpak.into_iter().any(|p| p.exists()) {
            return Some(Blender::Flatpak);
        }
        if Path::new("/snap/bin/blender").exists() {
            return Some(Blender::Snap);
        }
    }
    None
}

/// The Python line Blender runs: clear its start scene and import the file.
pub fn import_script(glb: &Path) -> String {
    let path = glb.to_string_lossy().replace('\\', "\\\\").replace('\'', "\\'");
    format!("import bpy; bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.gltf(filepath='{path}')")
}

impl Blender {
    /// The command that opens Blender with `glb` imported.
    pub fn open_command(&self, glb: &Path) -> Command {
        let script = import_script(glb);
        let mut c = match self {
            Blender::Program(p) => Command::new(p),
            Blender::Flatpak => {
                let mut c = Command::new("flatpak");
                c.args(["run", "--filesystem=host", "org.blender.Blender"]);
                c
            }
            Blender::Snap => Command::new("/snap/bin/blender"),
        };
        c.args(["--python-expr", &script]);
        c
    }

    pub fn label(&self) -> String {
        match self {
            Blender::Program(p) => p.to_string_lossy().into_owned(),
            Blender::Flatpak => "Flatpak (org.blender.Blender)".into(),
            Blender::Snap => "Snap".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_import_line_quotes_the_path() {
        let s = import_script(Path::new("/tmp/it's here/scene.glb"));
        assert!(s.contains("filepath='/tmp/it\\'s here/scene.glb'"), "{s}");
        assert!(s.contains("import_scene.gltf"));
    }

    #[test]
    fn opening_passes_the_script() {
        let c = Blender::Program("/usr/bin/blender".into()).open_command(Path::new("/tmp/a.glb"));
        let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args[0], "--python-expr");
        let f = Blender::Flatpak.open_command(Path::new("/tmp/a.glb"));
        assert_eq!(f.get_program(), "flatpak");
    }
}
