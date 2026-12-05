//! Fonts people download (the first time they pick one), beside the
//! built-in Cairo. The app says where they live; each family has a folder
//! of its own (`<dir>/<id>/*.ttf`). Painters load every downloaded font when
//! made, and again after [`installed`] says a new one arrived.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Where downloaded fonts are kept (the app's data folder).
pub fn set_fonts_dir(dir: impl Into<PathBuf>) {
    *DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.into());
    installed();
}

/// The downloaded fonts' folder, if the app set one.
pub fn fonts_dir() -> Option<PathBuf> {
    DIR.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Says a font was downloaded (or removed): painters load fonts again
/// before they next draw.
pub fn installed() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

/// Goes up each time the downloaded fonts change.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

/// The built-in Cairo ExtraBold, for showing its name in the app.
pub fn built_in() -> &'static [u8] {
    crate::captions::FONT
}

/// Of a family's files, the one that best shows how it looks in bold:
/// a bold file, else a variable one, else the first.
pub fn boldest(files: &[PathBuf]) -> Option<&PathBuf> {
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let roman = |p: &&PathBuf| !name(p).contains("italic");
    files
        .iter()
        .filter(roman)
        .find(|p| name(p).contains("-bold."))
        .or_else(|| files.iter().filter(roman).find(|p| name(p).contains("bold")))
        .or_else(|| files.iter().filter(roman).find(|p| name(p).contains('[')))
        .or_else(|| files.first())
}

/// Every downloaded font file, in a steady order.
pub fn files() -> Vec<PathBuf> {
    fonts_dir().map(|d| files_in(&d)).unwrap_or_default()
}

/// The font files in `dir` and its folders (one level down), leaving out
/// unfinished downloads (`*.part` folders).
pub fn files_in(dir: &Path) -> Vec<PathBuf> {
    let is_font =
        |p: &Path| p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"));
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && path.extension().is_some_and(|e| e == "part") {
            continue;
        }
        if path.is_dir() {
            out.extend(std::fs::read_dir(&path).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_font(p)));
        } else if is_font(&path) {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// Loads every downloaded font into a font database (resvg and
/// cosmic-text share the same fontdb).
pub fn load_into(db: &mut resvg::usvg::fontdb::Database) {
    for file in files() {
        // A damaged file is skipped by fontdb itself.
        let _ = db.load_font_file(&file);
    }
}

/// The database's own spelling of `family`, when it has it (any case).
pub fn find_family(db: &resvg::usvg::fontdb::Database, family: &str) -> Option<String> {
    let family = family.trim();
    db.faces().flat_map(|f| f.families.iter()).find(|(name, _)| name.eq_ignore_ascii_case(family)).map(|(name, _)| name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_font_files_in_family_folders_and_counts_changes() {
        let dir = std::env::temp_dir().join(format!("qassa-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cairo-copy")).unwrap();
        std::fs::write(dir.join("cairo-copy/Copy-Bold.ttf"), crate::captions::FONT).unwrap();
        std::fs::write(dir.join("cairo-copy/OFL.txt"), "licence").unwrap();
        std::fs::write(dir.join("cairo-copy/Half.ttf.part"), "x").unwrap();
        std::fs::create_dir_all(dir.join("amiri.part")).unwrap();
        std::fs::write(dir.join("amiri.part/Amiri-Bold.ttf"), "x").unwrap();
        std::fs::write(dir.join("Loose.OTF"), "not really a font").unwrap();
        let found = files_in(&dir);
        assert_eq!(found, vec![dir.join("Loose.OTF"), dir.join("cairo-copy/Copy-Bold.ttf")]);

        let before = generation();
        installed();
        assert!(generation() > before);

        let mut db = resvg::usvg::fontdb::Database::new();
        for f in &found {
            let _ = db.load_font_file(f);
        }
        assert_eq!(find_family(&db, "cairo").as_deref(), Some("Cairo"));
        assert_eq!(find_family(&db, "Amiri"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn picks_the_bold_file_to_show_a_family() {
        let p = |n: &str| PathBuf::from(format!("/f/{n}"));
        let files = vec![p("Tajawal-Black.ttf"), p("Tajawal-Bold.ttf"), p("Tajawal-ExtraBold.ttf"), p("Tajawal-Regular.ttf")];
        assert_eq!(boldest(&files), Some(&p("Tajawal-Bold.ttf")));
        let files = vec![p("Inter-Italic[opsz,wght].ttf"), p("Inter[opsz,wght].ttf")];
        assert_eq!(boldest(&files), Some(&p("Inter[opsz,wght].ttf")));
        assert_eq!(boldest(&[p("Lalezar-Regular.ttf")]), Some(&p("Lalezar-Regular.ttf")));
        assert_eq!(boldest(&[]), None);
    }
}
