//! Colour grades from other apps: 3D LUTs in the .cube format (Resolve,
//! Premiere, Final Cut, most LUT packs). Read once and kept, then looked up
//! per pixel with trilinear mixing.
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

/// A 3D colour table: `size` points a side, red changing fastest.
#[derive(Debug, Clone, PartialEq)]
pub struct Lut3d {
    pub size: usize,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub data: Vec<[f32; 3]>,
}

/// The biggest table read (256 points a side is 16 million entries: too much).
pub const MAX_SIZE: usize = 129;

impl Lut3d {
    /// Reads .cube text. 1D tables and broken files are refused with a
    /// sentence a person can act on.
    pub fn parse(text: &str) -> Result<Lut3d, String> {
        let mut size = 0usize;
        let (mut min, mut max) = ([0.0f32; 3], [1.0f32; 3]);
        let mut data = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let head = parts.next().unwrap_or("");
            let nums = |parts: std::str::SplitWhitespace| -> Result<[f32; 3], String> {
                let v: Vec<f32> =
                    parts.take(3).map(|p| p.parse::<f32>().map_err(|_| "the .cube file has a number it cannot read".to_string())).collect::<Result<_, _>>()?;
                if v.len() != 3 {
                    return Err("the .cube file has a line with fewer than three numbers".into());
                }
                Ok([v[0], v[1], v[2]])
            };
            match head {
                "TITLE" => {}
                "LUT_1D_SIZE" => return Err("this is a 1D LUT; Qassa reads 3D LUTs (most colour grades are 3D)".into()),
                "LUT_3D_SIZE" => {
                    size = parts.next().and_then(|n| n.parse().ok()).ok_or("the .cube file's size cannot be read")?;
                    if !(2..=MAX_SIZE).contains(&size) {
                        return Err(format!("the .cube file is {size} points a side; Qassa reads 2 to {MAX_SIZE}"));
                    }
                    data.reserve(size * size * size);
                }
                "DOMAIN_MIN" => min = nums(parts)?,
                "DOMAIN_MAX" => max = nums(parts)?,
                "LUT_3D_INPUT_RANGE" => {
                    let v = nums(line.split_whitespace())?;
                    let _ = v;
                }
                _ if head.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') => {
                    data.push(nums(line.split_whitespace())?);
                }
                // Other keywords from newer writers are skipped.
                _ => {}
            }
        }
        if size == 0 {
            return Err("this file is not a 3D .cube LUT (no LUT_3D_SIZE line)".into());
        }
        if data.len() != size * size * size {
            return Err(format!("the .cube file should have {} colours but has {}", size * size * size, data.len()));
        }
        if (0..3).any(|c| max[c] <= min[c]) {
            return Err("the .cube file's range is empty".into());
        }
        Ok(Lut3d { size, min, max, data })
    }

    /// The table's colour for `rgb` (each 0 to 1), mixed from the eight
    /// nearest points.
    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        let last = (n - 1) as f32;
        let mut i0 = [0usize; 3];
        let mut f = [0f32; 3];
        for c in 0..3 {
            let v = ((rgb[c] - self.min[c]) / (self.max[c] - self.min[c])).clamp(0.0, 1.0) * last;
            let lo = (v.floor() as usize).min(n - 2);
            i0[c] = lo;
            f[c] = v - lo as f32;
        }
        let at = |r: usize, g: usize, b: usize| self.data[(b * n + g) * n + r];
        let mut out = [0f32; 3];
        for (dr, wr) in [(0, 1.0 - f[0]), (1, f[0])] {
            for (dg, wg) in [(0, 1.0 - f[1]), (1, f[1])] {
                for (db, wb) in [(0, 1.0 - f[2]), (1, f[2])] {
                    let w = wr * wg * wb;
                    if w == 0.0 {
                        continue;
                    }
                    let p = at(i0[0] + dr, i0[1] + dg, i0[2] + db);
                    for c in 0..3 {
                        out[c] += p[c] * w;
                    }
                }
            }
        }
        out.map(|v| v.clamp(0.0, 1.0))
    }
}

type Cache = Mutex<HashMap<String, Result<Arc<Lut3d>, String>>>;

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The LUT in the file at `path`, read once. A file that can't be read
/// gives the reason (and the picture shows without it).
pub fn load(path: &str) -> Result<Arc<Lut3d>, String> {
    let mut map = cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = map.get(path) {
        return found.clone();
    }
    let read = std::fs::read(Path::new(path)).map_err(|e| format!("could not open the .cube file: {e}"));
    let lut = read.and_then(|bytes| Lut3d::parse(&String::from_utf8_lossy(&bytes))).map(Arc::new);
    map.insert(path.to_string(), lut.clone());
    lut
}

/// Forgets a file read before (after it changed on disk).
pub fn forget(path: &str) {
    cache().lock().unwrap_or_else(|e| e.into_inner()).remove(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(n: usize) -> String {
        let mut s = format!("TITLE \"id\"\nLUT_3D_SIZE {n}\n");
        let step = |i: usize| i as f32 / (n - 1) as f32;
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    s.push_str(&format!("{} {} {}\n", step(r), step(g), step(b)));
                }
            }
        }
        s
    }

    #[test]
    fn an_identity_lut_changes_nothing() {
        let lut = Lut3d::parse(&identity(5)).unwrap();
        for rgb in [[0.0, 0.0, 0.0], [0.3, 0.6, 0.9], [1.0, 1.0, 1.0], [0.125, 0.5, 0.77]] {
            let out = lut.sample(rgb);
            for c in 0..3 {
                assert!((out[c] - rgb[c]).abs() < 1e-5, "{rgb:?} -> {out:?}");
            }
        }
    }

    #[test]
    fn a_lut_maps_colours_and_mixes_between_points() {
        // Red and blue swapped.
        let mut s = "LUT_3D_SIZE 2\n".to_string();
        for b in 0..2 {
            for g in 0..2 {
                for r in 0..2 {
                    s.push_str(&format!("{b} {g} {r}\n"));
                }
            }
        }
        let lut = Lut3d::parse(&s).unwrap();
        assert_eq!(lut.sample([1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]);
        let mid = lut.sample([0.5, 0.25, 0.0]);
        assert!((mid[0] - 0.0).abs() < 1e-5 && (mid[1] - 0.25).abs() < 1e-5 && (mid[2] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn broken_files_are_refused_with_a_reason() {
        assert!(Lut3d::parse("LUT_1D_SIZE 4\n0 0 0\n").unwrap_err().contains("1D"));
        assert!(Lut3d::parse("hello").unwrap_err().contains("LUT_3D_SIZE"));
        assert!(Lut3d::parse("LUT_3D_SIZE 2\n0 0 0\n").unwrap_err().contains("should have 8"));
        assert!(Lut3d::parse("LUT_3D_SIZE 999\n").is_err());
    }

    #[test]
    fn qassa_s_own_cube_export_reads_back() {
        let look = qassa_timeline::Look { warmth: 0.5, contrast: 0.3, ..Default::default() };
        let text = crate::colour::cube(&look, "warm");
        let lut = Lut3d::parse(&text).unwrap();
        assert_eq!(lut.size, crate::colour::CUBE_SIZE);
        let direct = crate::colour::grade([0.4, 0.5, 0.6], &look);
        let via = lut.sample([0.4, 0.5, 0.6]);
        for c in 0..3 {
            assert!((direct[c] - via[c]).abs() < 0.01);
        }
    }
}
