//! A PDF or slides to video: pages drawn to pictures on this computer
//! (hayro, a PDF renderer written in Rust: nothing is downloaded and the
//! file never leaves the computer), and each page's words read out of it,
//! for reading aloud. Slides saved as PDF work the same way.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask,
};
use hayro::kurbo::{BezPath, Point, Rect};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use qassa_media::RgbaFrame;
use qassa_timeline::Time;
use serde::Serialize;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use tauri::AppHandle;
use unicode_normalization::UnicodeNormalization;

/// The most pages one video takes.
pub const MAX_PAGES: usize = 60;
/// The biggest PDF read, in bytes, and the most pages it may have.
const MAX_BYTES: u64 = 200 * 1024 * 1024;
const MAX_FILE_PAGES: usize = 500;
/// A page's longer side, in pixels, when drawn.
const LONG_SIDE: f32 = 1600.0;
/// A gap wider than this (in ems) after a letter's own width is a space.
const WORD_GAP: f64 = 0.25;

fn code(c: &str) -> String {
    format!("scenes:{c}")
}

fn load(path: &str) -> Result<Pdf, String> {
    if !is_pdf(Path::new(path)) {
        return Err(code("pdf"));
    }
    let size = std::fs::metadata(path).map_err(|_| code("pdf"))?.len();
    if size > MAX_BYTES {
        return Err(code("pdfBig"));
    }
    let data = std::fs::read(path).map_err(|_| code("pdf"))?;
    let pdf = Pdf::new(data).map_err(|_| code("pdf"))?;
    if pdf.pages().len() > MAX_FILE_PAGES {
        return Err(code("pdfBig"));
    }
    Ok(pdf)
}

/// Runs `f`, turning a crash inside the PDF reader (a broken file) into the
/// usual "this PDF can't be read" message.
fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(code("pdf")))
}

/// One letter (or a few) as drawn: where it starts and ends along the line
/// (in the page's own units, y down), how big it is, and what it says.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    /// Where the letter's own width ends.
    pub end: f64,
    pub text: String,
}

/// Collects the text a page draws, in the order it is drawn.
#[derive(Default)]
struct TextGrab {
    pieces: Vec<Piece>,
}

impl<'a> Device<'a> for TextGrab {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for g in run.glyphs() {
            let Some(u) = g.as_unicode() else { continue };
            let text = match u {
                hayro::hayro_interpret::hayro_cmap::BfString::Char(c) => c.to_string(),
                hayro::hayro_interpret::hayro_cmap::BfString::String(s) => s,
            };
            let t = props.transform * g.transform();
            let [a, b, c, d, x, y] = t.as_coeffs();
            // Glyphs are drawn in units of 1000 to the em: this is the font size on the page.
            let size = ((a * d - b * c).abs().sqrt() * 1000.0).max(0.01);
            let advance = match &**g {
                Glyph::Outline(o) => o.advance_width(),
                Glyph::Type3(t3) => t3.advance_width(),
            }
            .filter(|w| w.is_finite() && *w > 0.0)
            .map_or(500.0, f64::from);
            let end = (t * Point::new(advance, 0.0)).x;
            self.pieces.push(Piece { x, y, size, end: end.max(x), text });
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// Letters written right to left (Hebrew, Arabic and its presentation
/// forms); digits are not, even Arabic ones.
fn is_rtl(c: char) -> bool {
    !c.is_numeric() && matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

/// Whether a piece of text is right to left (Some(true)), left to right
/// (Some(false)) or neither (spaces, punctuation).
fn direction(text: &str) -> Option<bool> {
    text.chars().find_map(|c| {
        if is_rtl(c) {
            Some(true)
        } else if c.is_alphanumeric() {
            Some(false)
        } else {
            None
        }
    })
}

/// One line's words in reading order. Pieces are put in order along the
/// line; a gap wider than a quarter of the letter size after a letter's own
/// width is a space. A line mostly in Arabic is read right to left, with
/// numbers and Latin words in it kept left to right.
fn line_text(mut line: Vec<Piece>) -> String {
    line.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut tokens: Vec<String> = Vec::new();
    let mut prev: Option<&Piece> = None;
    for p in &line {
        if let Some(q) = prev {
            if p.x - q.end > WORD_GAP * q.size.max(p.size) && !tokens.last().is_some_and(|t| t.trim().is_empty()) && !p.text.trim().is_empty() {
                tokens.push(" ".into());
            }
        }
        tokens.push(p.text.clone());
        prev = Some(p);
    }
    let rtl = tokens.iter().flat_map(|t| t.chars()).filter(|c| is_rtl(*c)).count();
    let ltr = tokens.iter().flat_map(|t| t.chars()).filter(|c| c.is_alphanumeric() && !is_rtl(*c)).count();
    if rtl <= ltr {
        return tokens.concat();
    }
    // Runs of the same direction, left to right as seen; a space or mark
    // goes with left-to-right text only between two left-to-right pieces.
    let dirs: Vec<Option<bool>> = tokens.iter().map(|t| direction(t)).collect();
    let mut runs: Vec<(bool, Vec<String>)> = Vec::new();
    for (i, t) in tokens.into_iter().enumerate() {
        let is_rtl_run = match dirs[i] {
            Some(d) => d,
            None => {
                let before = dirs[..i].iter().rev().find_map(|d| *d);
                let after = dirs[i + 1..].iter().find_map(|d| *d);
                !(before == Some(false) && after == Some(false))
            }
        };
        match runs.last_mut() {
            Some((d, run)) if *d == is_rtl_run => run.push(t),
            _ => runs.push((is_rtl_run, vec![t])),
        }
    }
    runs.reverse();
    runs.into_iter()
        .map(|(rtl, mut run)| {
            if rtl {
                run.reverse();
            }
            run.concat()
        })
        .collect()
}

/// The words of a page from its pieces: a new line where the text jumps up
/// or down; lines are joined into sentences, and a line that ends a
/// paragraph (a big gap below) ends with a line break. Letters are
/// normalised (Arabic presentation forms become plain letters).
pub fn page_words(pieces: &[Piece]) -> String {
    let mut lines: Vec<(f64, f64, Vec<Piece>)> = Vec::new();
    for p in pieces {
        let text: String = p.text.replace('\u{0}', "").nfkc().collect();
        if text.is_empty() {
            continue;
        }
        let p = Piece { text, ..p.clone() };
        match lines.last_mut() {
            Some((y, size, line)) if (p.y - *y).abs() <= size.max(p.size) * 0.5 => {
                *size = size.max(p.size);
                line.push(p);
            }
            _ => lines.push((p.y, p.size, vec![p])),
        }
    }
    let mut out = String::new();
    let mut last: Option<(f64, f64)> = None;
    for (y, size, line) in lines {
        let text = line_text(line);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            continue;
        }
        if let Some((ly, ls)) = last {
            out.push(if (y - ly).abs() > ls.max(size) * 1.6 { '\n' } else { ' ' });
        }
        out.push_str(&text);
        last = Some((y, size));
    }
    out
}

/// A PDF's pages and the words on each.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDoc {
    pub pages: usize,
    /// Each page's words (empty when the page is only a picture).
    pub texts: Vec<String>,
    /// Each page's shape: width over height.
    pub shapes: Vec<f32>,
}

/// A page's size when it can be drawn: none for a page with no width or
/// height.
fn page_size(w: f32, h: f32) -> Option<(f32, f32)> {
    (w.is_finite() && h.is_finite() && w >= 1.0 && h >= 1.0).then_some((w, h))
}

/// Reads a PDF: how many pages, the words on each and their shapes.
pub fn read(path: &str) -> Result<PdfDoc, String> {
    guarded(|| {
        let pdf = load(path)?;
        let cache = InterpreterCache::new();
        let mut texts = Vec::new();
        let mut shapes = Vec::new();
        for page in pdf.pages().iter() {
            let (w, h) = page.render_dimensions();
            let Some((w, h)) = page_size(w, h) else {
                texts.push(String::new());
                shapes.push(1.0);
                continue;
            };
            shapes.push(w / h);
            let mut grab = TextGrab::default();
            let mut ctx = Context::new(
                page.initial_transform(true).to_kurbo(),
                Rect::new(0.0, 0.0, w as f64, h as f64),
                &cache,
                page.xref(),
                InterpreterSettings::default(),
            );
            interpret_page(page, &mut ctx, &mut grab);
            texts.push(page_words(&grab.pieces));
        }
        if texts.is_empty() {
            return Err(code("pdfEmpty"));
        }
        Ok(PdfDoc { pages: texts.len(), texts, shapes })
    })
}

/// Pages `pages` (counted from 1, at most `MAX_PAGES`) drawn on white, the
/// longer side `LONG_SIDE`, handed to `each` one at a time so only one page
/// is held in memory.
pub fn draw_each(path: &str, pages: &[usize], mut each: impl FnMut(usize, RgbaFrame) -> Result<(), String>) -> Result<(), String> {
    guarded(|| {
        let pdf = load(path)?;
        let all = pdf.pages();
        let cache = RenderCache::new();
        for &n in pages.iter().take(MAX_PAGES) {
            let page = all.get(n.wrapping_sub(1)).ok_or_else(|| code("pdfPage"))?;
            let (w, h) = page.render_dimensions();
            let (w, h) = page_size(w, h).ok_or_else(|| code("pdfPage"))?;
            let scale = (LONG_SIDE / w.max(h)).min(8.0);
            if w * scale < 1.0 || h * scale < 1.0 {
                return Err(code("pdfPage"));
            }
            let pixmap = hayro::render(
                page,
                &cache,
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
            );
            let (pw, ph) = (pixmap.width() as u32, pixmap.height() as u32);
            if pw == 0 || ph == 0 {
                return Err(code("pdfPage"));
            }
            let data = pixmap.take_rgba8(hayro::vello_cpu::peniko::ImageAlphaType::Alpha);
            each(n, RgbaFrame { width: pw, height: ph, data, time: Time::ZERO })?;
        }
        Ok(())
    })
}

/// Pages drawn, all kept (for the tests).
#[cfg(test)]
pub fn draw(path: &str, pages: &[usize]) -> Result<Vec<RgbaFrame>, String> {
    let mut out = Vec::new();
    draw_each(path, pages, |_, f| {
        out.push(f);
        Ok(())
    })?;
    Ok(out)
}

/// Reads a PDF on this computer: its pages, their words and shapes.
#[tauri::command(async)]
pub fn pdf_read(path: String) -> Result<PdfDoc, String> {
    read(&path)
}

/// Draws the pages asked for (counted from 1, at most `MAX_PAGES`) as
/// pictures, saving each as it is drawn; gives their paths.
#[tauri::command(async)]
pub fn pdf_pages(app: AppHandle, path: String, pages: Vec<usize>) -> Result<Vec<String>, String> {
    let dir = crate::basics::made_dir(&app, "stills")?;
    let stamp = crate::basics::stamp().to_string();
    let mut out = Vec::new();
    draw_each(&path, &pages, |n, frame| {
        let file = dir.join(format!("page-{stamp}-{n}.png"));
        let png = qassa_engine::export_png(&frame).map_err(|e| e.to_string())?;
        std::fs::write(&file, png).map_err(|e| e.to_string())?;
        out.push(file.display().to_string());
        Ok(())
    })?;
    Ok(out)
}

/// A small PDF written by hand (for the tests): one page per text.
#[cfg(test)]
pub fn tiny_pdf(texts: &[&str]) -> Vec<u8> {
    pdf_with_box(texts, "0 0 612 792")
}

/// A small PDF whose pages are `mediabox` big (for the tests).
#[cfg(test)]
pub fn pdf_with_box(texts: &[&str], mediabox: &str) -> Vec<u8> {
    let mut objects: Vec<String> =
        vec!["<< /Type /Catalog /Pages 2 0 R >>".into(), String::new(), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into()];
    let mut kids = Vec::new();
    for t in texts {
        let stream = format!("BT /F1 24 Tf 72 700 Td ({t}) Tj ET");
        objects.push(format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()));
        let content = objects.len();
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [{mediabox}] /Resources << /Font << /F1 3 0 R >> >> /Contents {content} 0 R >>"));
        kids.push(format!("{} 0 R", objects.len()));
    }
    objects[1] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), kids.len());
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

/// Whether a file looks like a PDF (by its first bytes).
pub fn is_pdf(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 5];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"%PDF-"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(x: f64, y: f64, text: &str) -> Piece {
        Piece { x, y, size: 10.0, end: x + 6.0 * text.chars().count() as f64, text: text.into() }
    }

    #[test]
    fn words_are_joined_into_lines_and_paragraphs() {
        let pieces = [piece(0.0, 0.0, "H"), piece(6.0, 0.0, "i"), piece(30.0, 0.0, "there"), piece(0.0, 12.0, "next"), piece(0.0, 60.0, "Para")];
        assert_eq!(page_words(&pieces), "Hi there next\nPara");
        assert_eq!(page_words(&[]), "");
    }

    /// Arabic as many PDFs write it: letters in their joined (presentation)
    /// forms, placed left to right as seen, a number among them.
    #[test]
    fn arabic_is_read_right_to_left_in_plain_letters() {
        // "أهلا بكم 2026" seen on the page: 2026 on the left, then بكم, then أهلا on the right.
        let mut seen: Vec<(&str, f64)> = Vec::new();
        let mut x = 0.0;
        for (text, w) in [("2", 5.0), ("0", 5.0), ("2", 5.0), ("6", 5.0)] {
            seen.push((text, x));
            x += w;
        }
        x += 4.0; // a space: wider than a quarter of the letter size
                  // بكم as seen: م (final) ك (medial) ب (initial), left to right.
        for text in ["\u{FEE2}", "\u{FEDC}", "\u{FE91}"] {
            seen.push((text, x));
            x += 5.0;
        }
        x += 4.0;
        // أهلا as seen: لا (one ligature) ه (medial) أ, left to right.
        for text in ["\u{FEFC}", "\u{FEEC}", "\u{FE83}"] {
            seen.push((text, x));
            x += 5.0;
        }
        let pieces: Vec<Piece> = seen.iter().map(|(t, x)| Piece { x: *x, y: 0.0, size: 10.0, end: x + 5.0, text: (*t).into() }).collect();
        assert_eq!(page_words(&pieces), "أهلا بكم 2026");
        // Drawn in reading order (right to left on the page) it reads the same.
        let mut backwards = pieces.clone();
        backwards.reverse();
        assert_eq!(page_words(&backwards), "أهلا بكم 2026");
        // Letters closer than a quarter of their size are one word, wider is a space.
        let tight = [Piece { x: 0.0, y: 0.0, size: 10.0, end: 5.0, text: "a".into() }, Piece { x: 7.0, y: 0.0, size: 10.0, end: 12.0, text: "b".into() }];
        assert_eq!(page_words(&tight), "ab");
        let apart = [tight[0].clone(), Piece { x: 8.0, ..tight[1].clone() }];
        assert_eq!(page_words(&apart), "a b");
    }

    #[test]
    fn a_broken_or_huge_pdf_is_refused_with_a_message() {
        let dir = std::env::temp_dir().join(format!("qassa-pdf-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let broken = dir.join("broken.pdf");
        std::fs::write(&broken, b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 9 0 R >>\n%% cut off").unwrap();
        let r = read(broken.to_str().unwrap());
        assert!(r.is_err_and(|e| e.starts_with("scenes:pdf")));
        assert!(draw(broken.to_str().unwrap(), &[1]).is_err());
        // Bigger than the limit (a sparse file: nothing is really written).
        let big = dir.join("big.pdf");
        let f = std::fs::File::create(&big).unwrap();
        use std::io::Write;
        (&f).write_all(b"%PDF-1.4\n").unwrap();
        f.set_len(MAX_BYTES + 1).unwrap();
        assert_eq!(read(big.to_str().unwrap()).unwrap_err(), "scenes:pdfBig");
        // Too many pages.
        let many = dir.join("many.pdf");
        std::fs::write(&many, tiny_pdf(&vec!["x"; MAX_FILE_PAGES + 1])).unwrap();
        assert_eq!(read(many.to_str().unwrap()).unwrap_err(), "scenes:pdfBig");
        // A page with no size never gives a picture with no pixels.
        assert_eq!(page_size(0.0, 792.0), None);
        assert_eq!(page_size(612.0, f32::NAN), None);
        let flat = dir.join("flat.pdf");
        std::fs::write(&flat, pdf_with_box(&["Hidden"], "0 0 0 0")).unwrap();
        if let Ok(doc) = read(flat.to_str().unwrap()) {
            assert_eq!(doc.pages, 1);
            if let Ok(frames) = draw(flat.to_str().unwrap(), &[1]) {
                assert!(frames.iter().all(|f| f.width > 0 && f.height > 0));
            }
        }
        // Only the first 60 pages are ever drawn.
        let long = dir.join("long.pdf");
        std::fs::write(&long, tiny_pdf(&vec!["p"; MAX_PAGES + 5])).unwrap();
        let wanted: Vec<usize> = (1..=MAX_PAGES + 5).collect();
        let mut drawn = 0;
        draw_each(long.to_str().unwrap(), &wanted, |_, f| {
            assert!(f.width > 0 && f.height > 0);
            drawn += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(drawn, MAX_PAGES);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_pdf_is_read_and_drawn_on_this_computer() {
        let dir = std::env::temp_dir().join(format!("qassa-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("slides.pdf");
        std::fs::write(&file, tiny_pdf(&["First slide", "Second slide"])).unwrap();
        assert!(is_pdf(&file));
        let doc = read(file.to_str().unwrap()).unwrap();
        assert_eq!(doc.pages, 2);
        assert_eq!(doc.texts, vec!["First slide", "Second slide"]);
        assert!((doc.shapes[0] - 612.0 / 792.0).abs() < 0.01);
        let frames = draw(file.to_str().unwrap(), &[2]).unwrap();
        assert_eq!(frames.len(), 1);
        assert!((1598..=1600).contains(&frames[0].height), "{}", frames[0].height);
        // White paper with dark words somewhere on it.
        assert_eq!(&frames[0].data[..4], &[255, 255, 255, 255]);
        assert!(frames[0].data.as_chunks::<4>().0.iter().any(|p| p[0] < 80));
        assert!(draw(file.to_str().unwrap(), &[3]).is_err(), "no page 3");
        assert!(read("/no/such.pdf").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
