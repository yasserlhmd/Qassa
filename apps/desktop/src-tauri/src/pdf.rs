//! A PDF or slides to video: pages drawn to pictures on this computer
//! (hayro, a PDF renderer written in Rust: nothing is downloaded and the
//! file never leaves the computer), and each page's words read out of it,
//! for reading aloud. Slides saved as PDF work the same way.

use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask,
};
use hayro::kurbo::{BezPath, Rect};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use qassa_media::RgbaFrame;
use qassa_timeline::Time;
use serde::Serialize;
use std::path::Path;
use tauri::AppHandle;

/// The most pages one video takes.
pub const MAX_PAGES: usize = 60;
/// A page's longer side, in pixels, when drawn.
const LONG_SIDE: f32 = 1600.0;

fn code(c: &str) -> String {
    format!("scenes:{c}")
}

fn load(path: &str) -> Result<Pdf, String> {
    if !is_pdf(Path::new(path)) {
        return Err(code("pdf"));
    }
    let data = std::fs::read(path).map_err(|_| code("pdf"))?;
    Pdf::new(data).map_err(|_| code("pdf"))
}

/// One piece of text as drawn: where it starts (in the page's own units,
/// y down), how big it is, and what it says.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub x: f64,
    pub y: f64,
    pub size: f64,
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
            self.pieces.push(Piece { x, y, size, text });
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// The words of a page from its pieces: a new line where the text jumps up
/// or down, a space where it jumps along. Lines are joined into sentences;
/// a line that ends a paragraph (a big gap below) ends with a line break.
pub fn page_words(pieces: &[Piece]) -> String {
    let mut out = String::new();
    let mut last: Option<&Piece> = None;
    for p in pieces {
        let text = p.text.replace('\u{0}', "");
        if text.trim().is_empty() {
            if !out.ends_with([' ', '\n']) && !out.is_empty() {
                out.push(' ');
            }
            last = Some(p);
            continue;
        }
        if let Some(q) = last {
            let size = q.size.max(p.size);
            let dy = (p.y - q.y).abs();
            if dy > size * 1.6 {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            } else if (dy > size * 0.5 || (p.x - q.x).abs() > size * 1.4) && !out.ends_with([' ', '\n']) {
                out.push(' ');
            }
        }
        out.push_str(&text);
        last = Some(p);
    }
    out.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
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

/// Reads a PDF: how many pages, the words on each and their shapes.
pub fn read(path: &str) -> Result<PdfDoc, String> {
    let pdf = load(path)?;
    let cache = InterpreterCache::new();
    let mut texts = Vec::new();
    let mut shapes = Vec::new();
    for page in pdf.pages().iter() {
        let (w, h) = page.render_dimensions();
        shapes.push(if h > 0.0 { w / h } else { 1.0 });
        let mut grab = TextGrab::default();
        let mut ctx =
            Context::new(page.initial_transform(true).to_kurbo(), Rect::new(0.0, 0.0, w as f64, h as f64), &cache, page.xref(), InterpreterSettings::default());
        interpret_page(page, &mut ctx, &mut grab);
        texts.push(page_words(&grab.pieces));
    }
    if texts.is_empty() {
        return Err(code("pdfEmpty"));
    }
    Ok(PdfDoc { pages: texts.len(), texts, shapes })
}

/// Pages `pages` (counted from 1) drawn on white, the longer side `LONG_SIDE`.
pub fn draw(path: &str, pages: &[usize]) -> Result<Vec<RgbaFrame>, String> {
    let pdf = load(path)?;
    let all = pdf.pages();
    let cache = RenderCache::new();
    let mut out = Vec::new();
    for &n in pages.iter().take(MAX_PAGES) {
        let page = all.get(n.wrapping_sub(1)).ok_or_else(|| code("pdfPage"))?;
        let (w, h) = page.render_dimensions();
        let scale = (LONG_SIDE / w.max(h).max(1.0)).min(8.0);
        let pixmap = hayro::render(
            page,
            &cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
        );
        let (pw, ph) = (pixmap.width() as u32, pixmap.height() as u32);
        let data = pixmap.take_rgba8(hayro::vello_cpu::peniko::ImageAlphaType::Alpha);
        out.push(RgbaFrame { width: pw, height: ph, data, time: Time::ZERO });
    }
    Ok(out)
}

/// Reads a PDF on this computer: its pages, their words and shapes.
#[tauri::command(async)]
pub fn pdf_read(path: String) -> Result<PdfDoc, String> {
    read(&path)
}

/// Draws the pages asked for (counted from 1) as pictures; gives their paths.
#[tauri::command(async)]
pub fn pdf_pages(app: AppHandle, path: String, pages: Vec<usize>) -> Result<Vec<String>, String> {
    let dir = crate::basics::made_dir(&app, "stills")?;
    let stamp = crate::basics::stamp().to_string();
    draw(&path, &pages)?
        .iter()
        .zip(&pages)
        .map(|(frame, n)| {
            let file = dir.join(format!("page-{stamp}-{n}.png"));
            let png = qassa_engine::export_png(frame).map_err(|e| e.to_string())?;
            std::fs::write(&file, png).map_err(|e| e.to_string())?;
            Ok(file.display().to_string())
        })
        .collect()
}

/// A small PDF written by hand (for the tests): one page per text.
#[cfg(test)]
pub fn tiny_pdf(texts: &[&str]) -> Vec<u8> {
    let mut objects: Vec<String> =
        vec!["<< /Type /Catalog /Pages 2 0 R >>".into(), String::new(), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into()];
    let mut kids = Vec::new();
    for t in texts {
        let stream = format!("BT /F1 24 Tf 72 700 Td ({t}) Tj ET");
        objects.push(format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()));
        let content = objects.len();
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {content} 0 R >>"));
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
        Piece { x, y, size: 10.0, text: text.into() }
    }

    #[test]
    fn words_are_joined_into_lines_and_paragraphs() {
        let pieces = [piece(0.0, 0.0, "H"), piece(6.0, 0.0, "i"), piece(30.0, 0.0, "there"), piece(0.0, 12.0, "next"), piece(0.0, 60.0, "Para")];
        assert_eq!(page_words(&pieces), "Hi there next\nPara");
        assert_eq!(page_words(&[]), "");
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
