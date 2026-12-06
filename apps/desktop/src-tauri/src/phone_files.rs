//! Files picked on a phone. Android's file picker hands out `content://`
//! addresses, which FFmpeg cannot open, so on import each one is copied into
//! the Qassa folder first ("Media"), under a readable name with the right
//! ending. iOS hands out `file://` addresses of copies in the app's temporary
//! folder, which iOS empties when it likes: those are moved into "Media" too.
//! On a computer, paths pass through unchanged.
//!
//! Every picker on a phone goes through here: "Add clips" inside
//! import_media, every other picker (logo, background, subtitles, "On top",
//! series and ad clips, style videos) through [`local_files`] first.

// The naming helpers are only called on a phone (and in the tests).
#![cfg_attr(desktop, allow(dead_code))]

#[cfg(mobile)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(mobile)]
use tauri::AppHandle;

/// The file type from its first bytes, for files that came without a name
/// ending. Videos, pictures and sound people pick on a phone.
pub fn sniff_ext(head: &[u8]) -> &'static str {
    let at = |i: usize, s: &[u8]| head.get(i..i + s.len()) == Some(s);
    if at(4, b"ftyp") {
        return match head.get(8..12) {
            Some(b"qt  ") => "mov",
            Some(b"M4A ") | Some(b"M4B ") => "m4a",
            Some(b"heic") | Some(b"heix") | Some(b"mif1") | Some(b"msf1") => "heic",
            Some(b"avif") => "avif",
            Some(b"3gp4") | Some(b"3gp5") | Some(b"3gp6") | Some(b"3g2a") => "3gp",
            _ => "mp4",
        };
    }
    if at(0, &[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if at(0, &[0x89, b'P', b'N', b'G']) {
        "png"
    } else if at(0, b"GIF8") {
        "gif"
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        "webp"
    } else if at(0, b"RIFF") && at(8, b"WAVE") {
        "wav"
    } else if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
        "webm"
    } else if at(0, b"OggS") {
        "ogg"
    } else if at(0, b"fLaC") {
        "flac"
    } else if at(0, b"ID3") || (head.len() > 1 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0) {
        "mp3"
    } else if head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head).starts_with(b"WEBVTT") {
        "vtt"
    } else if head.windows(3).any(|w| w == b"-->") {
        "srt"
    } else {
        "mp4"
    }
}

/// The ending in a picked address's name ("subs.SRT" gives "srt"), when it
/// has one: subtitles, styles and pictures keep what they are.
pub fn ext_from_uri(uri: &str) -> Option<String> {
    let name = last_name(uri);
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && is_ending(ext)).then(|| ext.to_ascii_lowercase())
}

/// A name ending: a few letters or digits ("mp4", "qassastyle").
fn is_ending(e: &str) -> bool {
    (1..=10).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The address's last part, decoded: ".../document/primary%3ADownload%2Fa.srt"
/// gives "a.srt" (a folder inside the part counts too).
fn last_name(uri: &str) -> String {
    let last = uri.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let decoded = percent_decode(last);
    match decoded.rsplit_once('/') {
        Some((_, tail)) if !tail.is_empty() => tail.to_owned(),
        _ => decoded,
    }
}

/// A readable name from a `content://` address's last part:
/// ".../document/video%3A1234" becomes "video 1234". Never empty, never a
/// character a file name cannot have.
pub fn name_from_uri(uri: &str) -> String {
    let decoded = last_name(uri);
    // A name that already has an ending keeps only its stem.
    let stem = match decoded.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && is_ending(e) => s.to_owned(),
        _ => decoded,
    };
    let clean: String = stem.chars().map(|c| if "/\\:*?\"<>|%".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        "Phone video".into()
    } else {
        clean.chars().take(80).collect()
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Paths the engine can open: `content://` ones are copied into the Qassa
/// folder's "Media" first. A file copied before (same name and size) is not
/// copied again.
#[cfg(mobile)]
pub fn local_copies(app: &AppHandle, paths: &[String]) -> Result<Vec<String>, String> {
    use std::io::Write;
    use tauri_plugin_fs::{FsExt, OpenOptions};
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        if let Some(path) = file_url_path(p) {
            out.push(keep_picked(app, &path)?);
            continue;
        }
        if !p.starts_with("content://") {
            out.push(p.clone());
            continue;
        }
        let url: url::Url = p.parse().map_err(|e| format!("{p}: {e}"))?;
        let mut opts = OpenOptions::new();
        opts.read(true);
        let mut src = app.fs().open(url, opts).map_err(|e| format!("could not open the picked file: {e}"))?;
        let mut head = vec![0u8; 64];
        let n = read_up_to(&mut src, &mut head).map_err(|e| e.to_string())?;
        head.truncate(n);
        let dir = crate::projects::projects_dir(app)?.join("Media");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let size = src.metadata().map(|m| m.len()).ok();
        let ext = ext_from_uri(p).unwrap_or_else(|| sniff_ext(&head).to_owned());
        let target = free_target(&dir, &name_from_uri(p), &ext, size);
        if !target.exists() {
            let part = target.with_extension("part");
            let mut dst = std::fs::File::create(&part).map_err(|e| e.to_string())?;
            dst.write_all(&head).map_err(|e| e.to_string())?;
            std::io::copy(&mut src, &mut dst).map_err(|e| format!("could not copy the picked file: {e}"))?;
            dst.flush().map_err(|e| e.to_string())?;
            drop(dst);
            std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
        }
        out.push(target.display().to_string());
    }
    Ok(out)
}

/// The path in a `file://` address (what iOS's pickers hand out).
pub fn file_url_path(p: &str) -> Option<PathBuf> {
    if !p.starts_with("file://") {
        return None;
    }
    url::Url::parse(p).ok()?.to_file_path().ok()
}

/// A picked file in the temporary folder is moved into "Media" (it would
/// disappear otherwise); a file anywhere else is used where it is.
#[cfg(mobile)]
fn keep_picked(app: &AppHandle, path: &Path) -> Result<String, String> {
    let tmp = std::env::temp_dir();
    let inside_tmp = match (path.canonicalize(), tmp.canonicalize()) {
        (Ok(p), Ok(t)) => p.starts_with(t),
        _ => path.starts_with(&tmp),
    };
    if !inside_tmp {
        return Ok(path.display().to_string());
    }
    let dir = crate::projects::projects_dir(app)?.join("Media");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = match path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()) {
        Some(e) if !e.is_empty() && e.len() <= 5 => e,
        _ => {
            let mut head = vec![0u8; 64];
            let n = std::fs::File::open(path).and_then(|mut f| read_up_to(&mut f, &mut head)).map_err(|e| e.to_string())?;
            sniff_ext(&head[..n]).to_owned()
        }
    };
    let size = std::fs::metadata(path).map(|m| m.len()).ok();
    let target = free_target(&dir, &name_from_uri(&name), &ext, size);
    if !target.exists() && std::fs::rename(path, &target).is_err() {
        std::fs::copy(path, &target).map_err(|e| format!("could not copy the picked file: {e}"))?;
        let _ = std::fs::remove_file(path);
    }
    Ok(target.display().to_string())
}

#[cfg(mobile)]
fn read_up_to(r: &mut impl std::io::Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// "name.ext", or the same file if it is already there with this size,
/// else "name 2.ext" and so on.
#[cfg(mobile)]
fn free_target(dir: &Path, name: &str, ext: &str, size: Option<u64>) -> PathBuf {
    let mut n = 1;
    loop {
        let file = if n == 1 { format!("{name}.{ext}") } else { format!("{name} {n}.{ext}") };
        let p = dir.join(file);
        match std::fs::metadata(&p) {
            Err(_) => return p,
            Ok(m) if size == Some(m.len()) => return p,
            Ok(_) => n += 1,
        }
    }
}

/// On a computer the picked paths are files already.
#[cfg(desktop)]
pub fn local_copies(_app: &tauri::AppHandle, paths: &[String]) -> Result<Vec<String>, String> {
    Ok(paths.to_vec())
}

/// Picked files the app can open (see [`local_copies`]): the web side calls
/// this after every file picker on a phone, before using what was picked.
#[tauri::command(async)]
pub fn local_files(app: tauri::AppHandle, paths: Vec<String>) -> Result<Vec<String>, String> {
    local_copies(&app, &paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_types_from_their_first_bytes() {
        let ftyp = |brand: &[u8; 4]| [&[0, 0, 0, 24][..], b"ftyp", brand, &[0; 8]].concat();
        assert_eq!(sniff_ext(&ftyp(b"isom")), "mp4");
        assert_eq!(sniff_ext(&ftyp(b"qt  ")), "mov");
        assert_eq!(sniff_ext(&ftyp(b"M4A ")), "m4a");
        assert_eq!(sniff_ext(&ftyp(b"heic")), "heic");
        assert_eq!(sniff_ext(&[0xFF, 0xD8, 0xFF, 0xE0]), "jpg");
        assert_eq!(sniff_ext(b"\x89PNG\r\n"), "png");
        assert_eq!(sniff_ext(b"RIFF\0\0\0\0WEBPVP8 "), "webp");
        assert_eq!(sniff_ext(b"RIFF\0\0\0\0WAVEfmt "), "wav");
        assert_eq!(sniff_ext(&[0x1A, 0x45, 0xDF, 0xA3, 1]), "webm");
        assert_eq!(sniff_ext(b"ID3\x04"), "mp3");
        assert_eq!(sniff_ext(&[0xFF, 0xFB, 0x90]), "mp3");
        assert_eq!(sniff_ext(b"OggS"), "ogg");
        assert_eq!(sniff_ext(b"WEBVTT\n\n00:01.000 --> 00:02.000"), "vtt");
        assert_eq!(sniff_ext(b"\xEF\xBB\xBFWEBVTT"), "vtt");
        assert_eq!(sniff_ext(b"1\r\n00:00:01,000 --> 00:00:02,000\r\nHi"), "srt");
        assert_eq!(sniff_ext(b""), "mp4", "unknown: FFmpeg looks inside anyway");
    }

    #[test]
    fn endings_from_phone_addresses() {
        assert_eq!(ext_from_uri("content://com.android.providers.downloads.documents/document/primary%3ADownload%2Fsubs.SRT").as_deref(), Some("srt"));
        assert_eq!(ext_from_uri("content://x/root/Look.qassastyle").as_deref(), Some("qassastyle"));
        assert_eq!(ext_from_uri("content://com.android.providers.media.documents/document/image%3A42"), None);
        assert_eq!(ext_from_uri("content://media/external/video/media/42"), None);
        assert_eq!(ext_from_uri("content://x/.hidden"), None);
    }

    #[test]
    fn paths_from_ios_file_addresses() {
        assert_eq!(file_url_path("content://media/external/video/media/42"), None);
        assert_eq!(file_url_path("/var/mobile/a.mov"), None);
        #[cfg(unix)]
        {
            assert_eq!(file_url_path("file:///private/var/mobile/tmp/IMG_0001.MOV"), Some(PathBuf::from("/private/var/mobile/tmp/IMG_0001.MOV")));
            assert_eq!(file_url_path("file:///tmp/My%20trip.mov"), Some(PathBuf::from("/tmp/My trip.mov")));
        }
    }

    #[test]
    fn readable_names_from_phone_addresses() {
        assert_eq!(name_from_uri("content://com.android.providers.media.documents/document/video%3A1000012345"), "video 1000012345");
        assert_eq!(name_from_uri("content://media/external/video/media/42"), "42");
        assert_eq!(name_from_uri("content://com.example.files/root/My%20trip.mp4"), "My trip");
        assert_eq!(name_from_uri("content://x/"), "x");
        assert_eq!(name_from_uri("content://x/%2F%3A"), "Phone video");
        assert_eq!(name_from_uri("content://x/%D8%B1%D8%AD%D9%84%D8%A9.mp4"), "رحلة");
        assert_eq!(name_from_uri("content://downloads/document/primary%3ADownload%2FMy%20subs.srt"), "My subs");
    }
}
