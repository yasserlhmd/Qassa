//! More fonts for the words: the list from the library's fonts.json, and
//! downloading a family (its TTF files and licence) from the google/fonts
//! repository the first time someone picks it.

use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager};

/// The most one font file may weigh (these families are far smaller).
const MAX_FILE: u64 = 40 << 20;
const RAW: &str = "https://raw.githubusercontent.com/google/fonts/";

/// Downloaded fonts live in the app's data folder, a folder per family.
pub fn set_dir(app: &tauri::App) {
    if let Ok(dir) = app.path().app_data_dir() {
        qassa_engine::fonts::set_fonts_dir(dir.join("fonts"));
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FontName {
    en: String,
    ar: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Font {
    id: String,
    family: String,
    name: FontName,
    /// "sans", "kufi", "naskh", "display" (empty for Latin-only fonts).
    style: String,
    /// It has Arabic letters (else English letters only).
    arabic: bool,
    /// Comes with the app (Cairo).
    built_in: bool,
    downloaded: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    id: String,
    /// 0 to 1.
    progress: f32,
}

fn catalogue() -> Result<Vec<(Font, String)>, String> {
    let text = qassa_engine::overlays::read_file("fonts/fonts.json").ok_or("The font list is missing.")?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let dir = qassa_engine::fonts::fonts_dir();
    let mut out = Vec::new();
    for (group, arabic) in [("arabicLatin", true), ("latinOnly", false)] {
        for f in v[group].as_array().into_iter().flatten() {
            let (Some(id), Some(family), Some(source)) = (f["id"].as_str(), f["family"].as_str(), f["googleFonts"].as_str()) else { continue };
            if !safe_id(id) {
                continue;
            }
            let name = |lang: &str| f["name"][lang].as_str().unwrap_or(family).to_string();
            let built_in = f["alreadyBundled"].as_str().is_some();
            let downloaded = !built_in && dir.as_ref().is_some_and(|d| !qassa_engine::fonts::files_in(&d.join(id)).is_empty());
            let font = Font {
                id: id.into(),
                family: family.into(),
                name: FontName { en: name("en"), ar: name("ar") },
                style: f["style"].as_str().unwrap_or("").into(),
                arabic,
                built_in,
                downloaded,
            };
            out.push((font, source.to_string()));
        }
    }
    Ok(out)
}

fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() < 64 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Every font people can pick, Arabic ones first, and which are on the computer.
#[tauri::command(async)]
pub fn fonts_list() -> Result<Vec<Font>, String> {
    Ok(catalogue()?.into_iter().map(|(f, _)| f).collect())
}

/// Downloads a family's fonts (progress as "font-download" events) and
/// tells the engine, which draws with them from the next frame on.
#[tauri::command(async)]
pub fn font_download(app: AppHandle, id: String) -> Result<Font, String> {
    let (mut font, source) = catalogue()?.into_iter().find(|(f, _)| f.id == id).ok_or("There is no such font.")?;
    if font.built_in || font.downloaded {
        return Ok(font);
    }
    let dir = qassa_engine::fonts::fonts_dir().ok_or("There is no folder to keep fonts in.")?;
    let emit = |progress: f32| {
        let _ = app.emit("font-download", Progress { id: id.clone(), progress });
    };
    emit(0.0);
    if let Err(e) = download(&source, &dir, &id, &emit) {
        let _ = std::fs::remove_dir_all(dir.join(format!("{id}.part")));
        return Err(format!("Could not download the font: {e}"));
    }
    qassa_engine::fonts::installed();
    emit(1.0);
    font.downloaded = true;
    Ok(font)
}

/// A family's bold font file, to show its name in it in the app.
#[tauri::command(async)]
pub fn font_file(id: String) -> Result<Response, String> {
    let (font, _) = catalogue()?.into_iter().find(|(f, _)| f.id == id).ok_or("There is no such font.")?;
    if font.built_in {
        return Ok(Response::new(qassa_engine::fonts::built_in().to_vec()));
    }
    let dir = qassa_engine::fonts::fonts_dir().ok_or("There is no folder to keep fonts in.")?;
    let files = qassa_engine::fonts::files_in(&dir.join(&id));
    let file = qassa_engine::fonts::boldest(&files).ok_or("The font is not downloaded.")?;
    std::fs::read(file).map(Response::new).map_err(|e| e.to_string())
}

/// One file of a google/fonts folder, as the GitHub contents API lists it.
#[derive(serde::Deserialize)]
struct Entry {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    size: u64,
    download_url: Option<String>,
}

/// The files worth keeping: the TTF fonts and the licence.
fn wanted(entries: Vec<Entry>) -> Vec<(String, String, u64)> {
    entries
        .into_iter()
        .filter(|e| e.kind == "file" && e.size <= MAX_FILE)
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".ttf") || e.name == "OFL.txt")
        .filter(|e| !e.name.contains(['/', '\\']) && !e.name.starts_with('.'))
        .filter_map(|e| Some((e.name, e.download_url.filter(|u| u.starts_with(RAW))?, e.size)))
        .collect()
}

fn download(source: &str, dir: &Path, id: &str, progress: &dyn Fn(f32)) -> Result<(), String> {
    let agent = agent();
    let api = format!("https://api.github.com/repos/google/fonts/contents/{source}");
    let text = agent
        .get(&api)
        .header("User-Agent", "Qassa")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(why)?
        .body_mut()
        .with_config()
        .limit(1 << 20)
        .read_to_string()
        .map_err(why)?;
    let entries: Vec<Entry> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let files = wanted(entries);
    if !files.iter().any(|(n, _, _)| n.to_ascii_lowercase().ends_with(".ttf")) {
        return Err("the font's files were not found".into());
    }
    let total: u64 = files.iter().map(|f| f.2).sum::<u64>().max(1);
    // Into a folder of its own first, so a stopped download never looks finished.
    let part: PathBuf = dir.join(format!("{id}.part"));
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).map_err(|e| e.to_string())?;
    let mut done = 0u64;
    let mut last = 0u64;
    for (name, url, size) in &files {
        let mut resp = agent.get(url).header("User-Agent", "Qassa").call().map_err(why)?;
        let mut body = resp.body_mut().with_config().limit(size + 1).reader();
        let mut out = std::fs::File::create(part.join(name)).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = body.read(&mut buf).map_err(why)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            if done - last > total / 100 {
                last = done;
                progress((done as f32 / total as f32).min(0.99));
            }
        }
        out.sync_all().map_err(|e| e.to_string())?;
    }
    let target = dir.join(id);
    let _ = std::fs::remove_dir_all(&target);
    std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
    Ok(())
}

/// The same HTTP client the model downloads use: it also trusts the
/// computer's own certificates (company networks, antivirus). A download
/// that stalls gives up instead of waiting for ever, so the font can be
/// picked again to retry.
fn agent() -> ureq::Agent {
    use std::time::Duration;
    ureq::Agent::config_builder()
        // The same certificates as every other download (the built-in list on Android).
        .tls_config(qassa_net::tls_config())
        // Reaching the server.
        .timeout_connect(Some(Duration::from_secs(20)))
        // No bytes for this long: the connection has stalled.
        .timeout_per_read(Some(Duration::from_secs(30)))
        // One file, start to end, even on a slow connection (files are at most 40 MB).
        .timeout_per_call(Some(Duration::from_secs(10 * 60)))
        .build()
        .new_agent()
}

/// What to tell people when a download failed.
fn why(e: impl std::fmt::Display) -> String {
    let text = e.to_string();
    if text.to_ascii_lowercase().contains("timeout") || text.to_ascii_lowercase().contains("timed out") {
        "the connection stopped answering. Check the internet and pick the font again to retry".into()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_fonts_and_the_licence_from_google_fonts() {
        let json = r#"[
            {"name":"Tajawal-Bold.ttf","type":"file","size":10,"download_url":"https://raw.githubusercontent.com/google/fonts/main/ofl/tajawal/Tajawal-Bold.ttf"},
            {"name":"Cairo[slnt,wght].ttf","type":"file","size":10,"download_url":"https://raw.githubusercontent.com/google/fonts/main/ofl/cairo/Cairo%5Bslnt%2Cwght%5D.ttf"},
            {"name":"OFL.txt","type":"file","size":1,"download_url":"https://raw.githubusercontent.com/google/fonts/main/ofl/tajawal/OFL.txt"},
            {"name":"METADATA.pb","type":"file","size":1,"download_url":"https://raw.githubusercontent.com/google/fonts/main/ofl/tajawal/METADATA.pb"},
            {"name":"Evil.ttf","type":"file","size":1,"download_url":"https://example.com/Evil.ttf"},
            {"name":"static","type":"dir","size":0,"download_url":null}
        ]"#;
        let names: Vec<String> = wanted(serde_json::from_str(json).unwrap()).into_iter().map(|f| f.0).collect();
        assert_eq!(names, vec!["Tajawal-Bold.ttf", "Cairo[slnt,wght].ttf", "OFL.txt"]);
        assert!(safe_id("ibm-plex-sans-arabic") && !safe_id("../x") && !safe_id(""));
    }

    #[test]
    fn a_stalled_download_says_how_to_retry() {
        assert!(why(ureq::Error::Timeout(ureq::Timeout::PerRead)).contains("pick the font again"));
        assert!(why(std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out reading response")).contains("retry"));
        assert_eq!(why("404 Not Found"), "404 Not Found");
    }
}
