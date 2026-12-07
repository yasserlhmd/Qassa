//! Drawn scenes, made on this computer: a chart's frames (SVGs from
//! chartMath.ts) turned into a short video, a picture turned into lines, and
//! those lines drawn on a board as a short video (whiteboard). The videos
//! are then placed like any scene's clip (scenes.rs).

use qassa_engine::drawing::{self, Board, TimedStroke};
use qassa_media::VideoDecoder;
use qassa_timeline::Time;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::AppHandle;

fn code(c: &str) -> String {
    format!("scenes:{c}")
}

/// The longest a drawn scene can be (seconds).
const LONGEST: f64 = 120.0;
/// The most SVG frames one chart sends.
const MOST_FRAMES: usize = 400;

fn out_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = crate::basics::made_dir(app, "drawings")?;
    Ok(dir.join(format!("drawing-{}.mp4", crate::basics::stamp())))
}

fn size(w: u32, h: u32) -> (u32, u32) {
    (w.clamp(16, 4096), h.clamp(16, 4096))
}

/// A chart (or any drawn frames) as a silent video `seconds` long: the
/// frames in turn at 30 a second, the last one held. Gives its path.
#[tauri::command(async)]
pub fn drawing_svg_video(app: AppHandle, frames: Vec<String>, width: u32, height: u32, seconds: f64) -> Result<String, String> {
    if frames.is_empty() || frames.len() > MOST_FRAMES || !(0.2..=LONGEST).contains(&seconds) {
        return Err(code("draw"));
    }
    let (w, h) = size(width, height);
    let path = out_path(&app)?;
    drawing::svg_video(&path, &frames, w, h, seconds).map_err(|_| code("draw"))?;
    Ok(path.to_string_lossy().into_owned())
}

/// The largest table file read (a chart shows a few rows; this is plenty).
const MOST_TABLE_BYTES: u64 = 1 << 20;

/// A spreadsheet saved as CSV (or TSV, or plain text): its words, for the
/// chart's table. Excel's UTF-16 and a leading byte-order mark are read too.
#[tauri::command(async)]
pub fn drawing_read_table(path: String) -> Result<String, String> {
    let p = std::path::Path::new(&path);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !["csv", "tsv", "txt"].contains(&ext.as_str()) {
        return Err(code("table"));
    }
    let len = std::fs::metadata(p).map_err(|_| code("table"))?.len();
    if len > MOST_TABLE_BYTES {
        return Err(code("table"));
    }
    let bytes = std::fs::read(p).map_err(|_| code("table"))?;
    Ok(table_text(&bytes))
}

/// Bytes of a table file as text: UTF-16 with its mark, else UTF-8 (a bad byte becomes �).
pub fn table_text(bytes: &[u8]) -> String {
    let utf16 = |le: bool| {
        let units: Vec<u16> =
            bytes[2..].chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, ..] => utf16(true),
        [0xfe, 0xff, ..] => utf16(false),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// A picture's lines and its shape.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineArt {
    pub strokes: Vec<drawing::Stroke>,
    pub width: u32,
    pub height: u32,
}

/// A picture turned into lines (its edges, followed and simplified), with
/// `detail` from 0 (main shapes) to 1 (fine lines too).
#[tauri::command(async)]
pub fn drawing_lines(path: String, detail: f32) -> Result<LineArt, String> {
    let side = drawing::line_art_size(detail);
    let mut dec = VideoDecoder::open(&path).map_err(|_| code("photo"))?;
    let (pw, ph) = dec.source_size();
    let frame = dec.frame_at(Time::ZERO, side, side).map_err(|_| code("photo"))?;
    let strokes = drawing::line_art(&frame, detail);
    Ok(LineArt { strokes, width: pw.max(frame.width), height: ph.max(frame.height) })
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrokeSpec {
    pub points: Vec<[f32; 2]>,
    pub start: f64,
    pub end: f64,
}

/// A whiteboard scene: the lines with their timing, the board, where the
/// picture sits on it (x, y, w, h in parts of the frame) and the picture
/// itself when it should come in, in colour, at the end.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardSpec {
    pub strokes: Vec<StrokeSpec>,
    pub seconds: f64,
    pub back: String,
    pub ink: String,
    #[serde(default = "line_width")]
    pub width: f32,
    #[serde(rename = "box")]
    pub area: crate::scenes::BoxSpec,
    #[serde(default)]
    pub pen: bool,
    #[serde(default)]
    pub photo: Option<String>,
}

fn line_width() -> f32 {
    0.006
}

/// The drawing on its board as a silent video. Gives its path.
#[tauri::command(async)]
pub fn drawing_board_video(app: AppHandle, board: BoardSpec, width: u32, height: u32) -> Result<String, String> {
    if board.strokes.is_empty() || !(0.5..=LONGEST).contains(&board.seconds) {
        return Err(code("draw"));
    }
    let (w, h) = size(width, height);
    let a = board.area;
    let photo = match &board.photo {
        Some(p) => {
            let (pw, ph) = (((a.w * w as f32).round() as u32).max(2), ((a.h * h as f32).round() as u32).max(2));
            let f = VideoDecoder::open(p).and_then(|mut d| d.frame_covering(Time::ZERO, pw, ph)).map_err(|_| code("photo"))?;
            let (_, _, x, y) = qassa_timeline::cover_crop(f.width, f.height, pw, ph, (0.5, 0.5));
            Some(crop(&f, x, y, pw, ph))
        }
        None => None,
    };
    let strokes: Vec<TimedStroke> = board
        .strokes
        .into_iter()
        .filter(|s| s.points.len() >= 2 && s.end >= s.start)
        .map(|s| TimedStroke { points: s.points, start: s.start, end: s.end })
        .collect();
    let spec = Board {
        strokes: &strokes,
        seconds: board.seconds,
        back: crate::scenes::hex(&board.back),
        ink: crate::scenes::hex(&board.ink),
        width: board.width.clamp(0.001, 0.05),
        area: [a.x, a.y, a.w, a.h],
        pen: board.pen,
        reveal: photo.as_ref(),
    };
    let path = out_path(&app)?;
    drawing::board_video(&path, &spec, w, h).map_err(|_| code("draw"))?;
    Ok(path.to_string_lossy().into_owned())
}

/// `w` by `h` of `f` from (`x`, `y`).
fn crop(f: &qassa_media::RgbaFrame, x: u32, y: u32, w: u32, h: u32) -> qassa_media::RgbaFrame {
    let (w, h) = (w.min(f.width.saturating_sub(x)).max(1), h.min(f.height.saturating_sub(y)).max(1));
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * f.width + x) * 4) as usize;
        data.extend_from_slice(&f.data[start..start + (w * 4) as usize]);
    }
    qassa_media::RgbaFrame { width: w, height: h, data, time: Time::ZERO }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_files_read_in_any_usual_encoding() {
        assert_eq!(table_text(b"a,1\nb,2"), "a,1\nb,2");
        assert_eq!(table_text(&[0xef, 0xbb, 0xbf, b'x']), "x");
        let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain("جدة,5".encode_utf16().flat_map(|u| u.to_le_bytes())).collect();
        assert_eq!(table_text(&utf16), "جدة,5");
    }

    #[test]
    fn crop_takes_the_middle() {
        let mut data = vec![0u8; 4 * 4 * 4];
        data[(4 + 2) * 4] = 9;
        let f = qassa_media::RgbaFrame { width: 4, height: 4, data, time: Time::ZERO };
        let c = crop(&f, 1, 1, 2, 2);
        assert_eq!((c.width, c.height), (2, 2));
        assert_eq!(c.data[4], 9);
    }
}
