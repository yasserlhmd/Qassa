//! Draws captions onto frames. Used by the preview and the export alike, so
//! what people see while editing is exactly what ends up in the video.
//!
//! Text is shaped with cosmic-text (Arabic joining, right-to-left and mixed
//! lines) in the bundled Cairo font, so it looks the same on every computer,
//! or in a font the project picked and the person downloaded.

use cosmic_text::{fontdb, Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};
use qassa_media::RgbaFrame;
use qassa_timeline::{is_key_word, CaptionAnimation, CaptionLook, CaptionPage, CaptionPlace, CaptionStyle, Corner, Time, Title, TitleLook, TICKS_PER_SECOND};

/// Cairo ExtraBold, SIL Open Font License 1.1 (see assets/fonts/Cairo-OFL.txt).
pub(crate) static FONT: &[u8] = include_bytes!("../assets/fonts/Cairo-ExtraBold.ttf");
const FAMILY: &str = "Cairo";

const WHITE: [u8; 3] = [255, 255, 255];
const YELLOW: [u8; 3] = [255, 222, 46];
const ORANGE: [u8; 3] = [255, 122, 69];
const INK: [u8; 3] = [12, 12, 14];
/// The colour of words that take up room but are not drawn yet.
const HIDDEN: [u8; 3] = [1, 2, 3];

pub struct CaptionPainter {
    fonts: FontSystem,
    cache: SwashCache,
    /// The downloaded fonts' generation the font system was made with.
    generation: u64,
    /// The family the project picked (None: Cairo).
    font: Option<String>,
}

impl Default for CaptionPainter {
    fn default() -> Self {
        Self::new()
    }
}

/// How one look is drawn.
struct Look {
    text: [u8; 3],
    active: [u8; 3],
    /// Outline thickness as a share of the font size.
    outline: f32,
    /// Dark rounded box behind each line, with this opacity.
    boxed: Option<u8>,
}

fn look(l: CaptionLook) -> Look {
    match l {
        CaptionLook::Pop => Look { text: WHITE, active: YELLOW, outline: 0.11, boxed: None },
        CaptionLook::Yellow => Look { text: YELLOW, active: WHITE, outline: 0.09, boxed: None },
        CaptionLook::Boxed => Look { text: WHITE, active: ORANGE, outline: 0.0, boxed: Some(170) },
    }
}

impl CaptionPainter {
    pub fn new() -> CaptionPainter {
        let generation = crate::fonts::generation();
        CaptionPainter { fonts: font_system(), cache: SwashCache::new(), generation, font: None }
    }

    /// The family words are drawn in from now on (None: Cairo). A family
    /// that is not there (not downloaded yet) falls back to Cairo.
    pub fn set_font(&mut self, family: Option<&str>) {
        self.font = family.map(str::to_string);
    }

    /// The family actually drawn with: the picked one if it is there, else Cairo.
    pub fn family(&mut self) -> String {
        if crate::fonts::generation() != self.generation {
            // A font was downloaded: load them all again.
            self.generation = crate::fonts::generation();
            self.fonts = font_system();
            self.cache = SwashCache::new();
        }
        self.font.as_deref().and_then(|f| crate::fonts::find_family(self.fonts.db(), f)).unwrap_or_else(|| FAMILY.to_string())
    }

    /// Draws `page` onto `frame` as it should look at time `t`. `accent`
    /// (from the brand kit) lights up the spoken word instead of the look's own colour.
    pub fn paint(&mut self, frame: &mut RgbaFrame, page: &CaptionPage, t: Time, style: &CaptionStyle) {
        self.paint_with_accent(frame, page, t, style, None);
    }

    /// Returns the top of the drawn text (for an emoji above it), if any was drawn.
    pub fn paint_with_accent(&mut self, frame: &mut RgbaFrame, page: &CaptionPage, t: Time, style: &CaptionStyle, accent: Option<[u8; 3]>) -> Option<f32> {
        let (fw, fh) = (frame.width as f32, frame.height as f32);
        if page.words.is_empty() || fw < 8.0 || fh < 8.0 {
            return None;
        }
        let mut lk = look(style.look);
        if let (Some(a), CaptionLook::Pop | CaptionLook::Boxed) = (accent, style.look) {
            lk.active = a;
        }
        // Key words keep a colour of their own: the brand accent, else one
        // that stands out from both the text and the spoken word.
        let key = accent.filter(|a| *a != lk.active).unwrap_or(match style.look {
            CaptionLook::Yellow => WHITE,
            CaptionLook::Pop => ORANGE,
            CaptionLook::Boxed => YELLOW,
        });
        let active = page.active_word(t);
        let mut spans: Vec<Span> = Vec::new();
        for (i, w) in page.words.iter().enumerate() {
            // Karaoke: words not said yet keep their place but are not drawn,
            // so the line never jumps (in either reading direction).
            let shown = style.animation != CaptionAnimation::Words || w.start <= t || i == 0;
            let a = if shown { 255 } else { 0 };
            if i > 0 {
                spans.push((" ", lk.text, a));
            }
            let colour = if Some(i) == active {
                lk.active
            } else if style.keywords && is_key_word(&w.text) {
                key
            } else {
                lk.text
            };
            spans.push((w.text.as_str(), colour, a));
        }
        // Bottom captions sit above the buttons social apps draw over the
        // lower part of a vertical video.
        let center_y = match style.place {
            CaptionPlace::Top => fh * 0.2,
            CaptionPlace::Middle => fh * 0.5,
            CaptionPlace::Bottom if fh > fw => fh * 0.7,
            CaptionPlace::Bottom => fh * 0.84,
        };
        let (scale, alpha) = match style.animation {
            CaptionAnimation::Pop => pop_in(seconds(t - page.start)),
            _ => (1.0, 1.0),
        };
        self.block(
            frame,
            &Block {
                spans,
                font_px: (fw.min(fh) * 0.075 * style.size * scale).max(6.0),
                wrap_w: fw * 0.86,
                x: XPos::Center,
                center_y,
                outline: lk.outline,
                boxed: lk.boxed.map(|a| (INK, a)),
                alpha,
            },
        )
    }

    /// Draws a title as it should look at time `t`: it comes on with its
    /// motion (fade, pop, slide or typed out) and fades out at the end.
    /// Numbers and strong words in a hook or a note take the accent colour.
    /// `captions_at` is where captions sit, so the title keeps clear of them.
    pub fn paint_title(&mut self, frame: &mut RgbaFrame, title: &Title, t: Time, captions_at: Option<CaptionPlace>, accent: Option<[u8; 3]>) {
        let (fw, fh) = (frame.width as f32, frame.height as f32);
        if fw < 8.0 || fh < 8.0 || !title.shows_at(t) {
            return;
        }
        let since = (t - title.start).as_seconds() as f32;
        let left = (title.end() - t).as_seconds() as f32;
        let m = fw.min(fh);
        let accent = accent.unwrap_or(ORANGE);
        let on = title_motion(title.motion, since, title.start > Time::ZERO);
        let alpha = on.alpha * (left / 0.25).clamp(0.0, 1.0);
        let (colour, font_px, center_y, outline, boxed) = match title.look {
            TitleLook::Hook => {
                let y = if captions_at == Some(CaptionPlace::Top) { 0.42 } else { 0.22 };
                (WHITE, m * 0.085, fh * y, 0.12, None)
            }
            TitleLook::Banner => {
                let y = if captions_at == Some(CaptionPlace::Middle) { 0.3 } else { 0.5 };
                (readable_on(accent), m * 0.07, fh * y, 0.0, Some((accent, 235)))
            }
            TitleLook::Note => {
                let y = if captions_at == Some(CaptionPlace::Top) { 0.36 } else { 0.12 };
                (WHITE, m * 0.05, fh * y, 0.0, Some((INK, 170)))
            }
            TitleLook::Card => {
                let y = if captions_at == Some(CaptionPlace::Middle) { 0.3 } else { 0.45 };
                (WHITE, m * card_scale(&title.text), fh * y, 0.05, None)
            }
        };
        // Word by word, each with its trailing space, so colours and typing
        // work per word while the line keeps its layout.
        let words = split_words(&title.text);
        let shown = match title.motion {
            qassa_timeline::TitleMotion::Type => {
                let per = (title.duration.as_seconds() as f32 * 0.5 / words.len().max(1) as f32).min(0.12);
                1 + (since / per) as usize
            }
            _ => words.len(),
        };
        let spans: Vec<Span> = words
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let key = title.look != TitleLook::Banner && is_key_word(w.trim());
                (*w, if key { accent } else { colour }, if i < shown { 255 } else { 0 })
            })
            .collect();
        // Pinned: the words ride on the thing they follow.
        let (x, center_y, wrap_w) = match &title.pin {
            Some(pin) => {
                let (px, py) = pin.at(t);
                (XPos::Mid(px * fw), py * fh, fw * 0.6)
            }
            None => (XPos::Center, center_y, fw * 0.84),
        };
        let center_y = center_y + on.rise * m;
        self.block(frame, &Block { spans, font_px: font_px * on.scale, wrap_w, x, center_y, outline, boxed, alpha });
    }

    /// Draws the brand handle in a corner, beside a logo `logo_w` wide.
    /// Returns nothing to draw when the handle is empty.
    pub fn paint_handle(&mut self, frame: &mut RgbaFrame, handle: &str, corner: Corner, logo: Option<(u32, u32)>) {
        let (fw, fh) = (frame.width as f32, frame.height as f32);
        let (lx, ly, lw, lh) = mark_box(fw, fh, corner, logo);
        if handle.trim().is_empty() || fw < 8.0 {
            return;
        }
        let m = fw.min(fh);
        let gap = m * 0.015;
        let right = matches!(corner, Corner::TopRight | Corner::BottomRight);
        let x = match (right, lw > 0.0) {
            (true, true) => XPos::Right(lx - gap),
            (true, false) => XPos::Right(lx + lw),
            (false, true) => XPos::Left(lx + lw + gap),
            (false, false) => XPos::Left(lx),
        };
        let center_y = if lh > 0.0 { ly + lh / 2.0 } else { ly + m * 0.03 };
        let spans = vec![(handle, WHITE, 255)];
        // The handle is part of the brand mark: always Cairo.
        let picked = self.font.take();
        self.block(frame, &Block { spans, font_px: m * 0.036, wrap_w: fw * 0.5, x, center_y, outline: 0.14, boxed: None, alpha: 0.95 });
        self.font = picked;
    }

    /// Big cover words on the top or bottom of a cover, over a shade so they
    /// read on any picture. Numbers and strong words take the accent colour.
    /// `avoid` is a band (top and bottom y) the words keep clear of: the brand mark.
    pub fn paint_cover(&mut self, frame: &mut RgbaFrame, text: &str, top: bool, accent: Option<[u8; 3]>, avoid: Option<(f32, f32)>) {
        let text = text.trim();
        if text.is_empty() || frame.width < 8 || frame.height < 8 {
            return;
        }
        crate::cover::shade(frame, top);
        let (fw, fh) = (frame.width as f32, frame.height as f32);
        let accent = accent.unwrap_or(ORANGE);
        let words = split_words(text);
        // Fewer words, bigger letters.
        let scale = match words.len() {
            0..=3 => 0.15,
            4..=6 => 0.12,
            _ => 0.095,
        };
        let spans: Vec<Span> = words.iter().map(|w| (*w, if qassa_timeline::is_key_word(w.trim()) { accent } else { WHITE }, 255)).collect();
        let font_px = fw.min(fh) * scale;
        let mut center_y = if top { fh * 0.2 } else { fh * 0.78 };
        if let Some((a, b)) = avoid {
            // Two lines' room between the words' middle and the mark.
            let room = font_px * 1.4;
            if top && center_y - room < b && center_y + room > a {
                center_y = b + room;
            } else if !top && center_y + room > a && center_y - room < b {
                center_y = a - room;
            }
        }
        self.block(frame, &Block { spans, font_px, wrap_w: fw * 0.9, x: XPos::Center, center_y, outline: 0.1, boxed: None, alpha: 1.0 });
    }

    /// Lays out and draws one block of text. The ink is centred on
    /// `center_y`; horizontally it is centred or pinned by its left or right edge.
    fn block(&mut self, frame: &mut RgbaFrame, b: &Block) -> Option<f32> {
        let (fw, fh) = (frame.width as f32, frame.height as f32);
        let font_px = b.font_px.max(6.0);
        let line_h = font_px * 1.3;
        let family = self.family();
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(font_px, line_h));
        buffer.set_wrap(Wrap::Word);
        buffer.set_size(Some(b.wrap_w), None);
        // Bold words: the heaviest weight near ExtraBold the family has.
        let base = Attrs::new().family(Family::Name(&family)).weight(Weight::EXTRA_BOLD);
        let rgb = |c: [u8; 3]| Color::rgb(c[0], c[1], c[2]);
        // Hidden words (alpha 0) are shaped but not drawn: they get a colour the
        // drawing below recognises and skips, so the line keeps its layout.
        let spans: Vec<(&str, Attrs)> = b.spans.iter().map(|(t, c, a)| (*t, base.clone().color(rgb(if *a == 0 { HIDDEN } else { *c })))).collect();
        let align = match b.x {
            XPos::Center | XPos::Mid(_) => Align::Center,
            XPos::Left(_) => Align::Left,
            XPos::Right(_) => Align::Right,
        };
        let first = b.spans.first().map(|s| s.1).unwrap_or(WHITE);
        buffer.set_rich_text(spans, &base, Shaping::Advanced, Some(align));
        buffer.shape_until_scroll(&mut self.fonts, false);

        // Where each line's ink is, for the box and the overall size.
        let mut lines: Vec<(f32, f32, f32, f32)> = Vec::new(); // x0, x1, top, height
        for run in buffer.layout_runs() {
            let x0 = run.glyphs.iter().map(|g| g.x).fold(f32::MAX, f32::min);
            let x1 = run.glyphs.iter().map(|g| g.x + g.w).fold(f32::MIN, f32::max);
            if x0 < x1 {
                lines.push((x0, x1, run.line_top, run.line_height));
            }
        }
        if lines.is_empty() {
            return None;
        }
        let text_h = lines.iter().map(|l| l.2 + l.3).fold(0.0, f32::max);
        let ink_x0 = lines.iter().map(|l| l.0).fold(f32::MAX, f32::min);
        let ink_x1 = lines.iter().map(|l| l.1).fold(f32::MIN, f32::max);

        // Draw the text into its own layer first: it is outlined as a whole.
        let pad = (font_px * 0.4).ceil();
        let lw = (b.wrap_w + 2.0 * pad).ceil() as usize;
        let lh = (text_h + 2.0 * pad).ceil() as usize;
        let mut fill = vec![[0u8; 4]; lw * lh];
        buffer.draw(&mut self.fonts, &mut self.cache, rgb(first), |x, y, w, h, c| {
            for yy in y..y + h as i32 {
                for xx in x..x + w as i32 {
                    let (px, py) = (xx + pad as i32, yy + pad as i32);
                    if px < 0 || py < 0 || px as usize >= lw || py as usize >= lh {
                        continue;
                    }
                    if [c.r(), c.g(), c.b()] == HIDDEN {
                        continue;
                    }
                    over(&mut fill[py as usize * lw + px as usize], [c.r(), c.g(), c.b()], c.a());
                }
            }
        });

        let ox = match b.x {
            XPos::Center => (fw - b.wrap_w) / 2.0 - pad,
            XPos::Mid(x) => x - b.wrap_w / 2.0 - pad,
            XPos::Left(x) => x - ink_x0 - pad,
            XPos::Right(x) => x - ink_x1 - pad,
        }
        .round() as i64;
        let oy = (b.center_y - text_h / 2.0 - pad).round().clamp(0.0, (fh - lh as f32).max(0.0)) as i64;
        let fade = |a: u8| (a as f32 * b.alpha) as u8;

        if let Some((color, alpha)) = b.boxed {
            let r = font_px * 0.25;
            for &(x0, x1, top, height) in &lines {
                let rect = (x0 + pad - r * 1.2, top + pad + height * 0.08, x1 + pad + r * 1.2, top + pad + height * 0.98);
                for py in rect.1.floor() as i64..rect.3.ceil() as i64 {
                    for px in rect.0.floor() as i64..rect.2.ceil() as i64 {
                        let cov = rounded_rect_coverage(px as f32 + 0.5, py as f32 + 0.5, rect, r);
                        if cov > 0.0 {
                            put(frame, ox + px, oy + py, color, fade((cov * alpha as f32) as u8));
                        }
                    }
                }
            }
        }
        if b.outline > 0.0 {
            let mask: Vec<u8> = fill.iter().map(|p| p[3]).collect();
            let r = (font_px * b.outline).round().max(1.0) as usize;
            let grown = dilate(&mask, lw, lh, r);
            for (i, &a) in grown.iter().enumerate() {
                if a > 0 {
                    put(frame, ox + (i % lw) as i64, oy + (i / lw) as i64, INK, fade(a));
                }
            }
        }
        for (i, p) in fill.iter().enumerate() {
            if p[3] > 0 {
                put(frame, ox + (i % lw) as i64, oy + (i / lw) as i64, [p[0], p[1], p[2]], fade(p[3]));
            }
        }
        Some(oy as f32 + pad + lines[0].2)
    }
}

/// Cairo and every downloaded font, shaping as for Arabic.
fn font_system() -> FontSystem {
    let mut db = fontdb::Database::new();
    db.load_font_data(FONT.to_vec());
    crate::fonts::load_into(&mut db);
    FontSystem::new_with_locale_and_db("ar".into(), db)
}

/// Text, its colour and its opacity.
type Span<'a> = (&'a str, [u8; 3], u8);

fn seconds(t: Time) -> f32 {
    t.0 as f32 / TICKS_PER_SECOND as f32
}

/// A caption popping in: a quick grow with a small overshoot, and a fade.
pub fn pop_in(since: f32) -> (f32, f32) {
    const POP: f32 = 0.22;
    if since >= POP {
        return (1.0, 1.0);
    }
    let p = (since / POP).max(0.0) - 1.0;
    let c = 1.7f32;
    let grow = 1.0 + (c + 1.0) * p * p * p + c * p * p;
    (0.6 + 0.4 * grow, (since / 0.08).clamp(0.0, 1.0))
}

/// How far into its entrance a title is: size, opacity and how far below
/// its place it still is (a share of the frame's short side).
pub struct Entrance {
    pub scale: f32,
    pub alpha: f32,
    pub rise: f32,
}

/// Letter size of a card's words, as a part of the frame's short side: fewer
/// words, bigger letters, and the longest word still fits on one line.
fn card_scale(text: &str) -> f32 {
    let by_count = match text.split_whitespace().count() {
        0..=3 => 0.135,
        4..=6 => 0.115,
        7..=12 => 0.09,
        _ => 0.068,
    };
    let longest = text.split_whitespace().map(|w| w.chars().count()).max().unwrap_or(1).max(1);
    f32::min(by_count, 0.84 / (longest as f32 * 0.56)).max(0.045)
}

/// A title's entrance at `since` seconds. A title on the very first frame
/// (the thumbnail apps show) is readable from that frame: it moves, but
/// never starts hidden.
pub fn title_motion(motion: qassa_timeline::TitleMotion, since: f32, after_start: bool) -> Entrance {
    use qassa_timeline::TitleMotion::*;
    let ease = |d: f32| {
        let p = (since / d).clamp(0.0, 1.0);
        1.0 - (1.0 - p).powi(3)
    };
    let shown = |d: f32| if after_start { (since / d).clamp(0.0, 1.0) } else { 1.0 };
    match motion {
        Fade => Entrance { scale: 1.0, alpha: shown(0.25), rise: 0.0 },
        Pop => {
            // Slower than a caption's pop: a title is bigger and read first.
            let (scale, _) = pop_in(since * 0.22 / 0.35);
            let a = (since / 0.12).clamp(0.0, 1.0);
            let scale = if after_start { scale } else { scale.max(0.85) };
            Entrance { scale, alpha: if after_start { a } else { 1.0 }, rise: 0.0 }
        }
        Slide => Entrance { scale: 1.0, alpha: shown(0.2), rise: 0.06 * (1.0 - ease(0.35)) },
        Type => Entrance { scale: 1.0, alpha: 1.0, rise: 0.0 },
    }
}

/// "a  b c" as ["a  ", "b ", "c"]: each word with the spaces after it.
fn split_words(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_space = false;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            in_space = true;
        } else if in_space {
            out.push(&text[start..i]);
            start = i;
            in_space = false;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Draws the progress bar: a thin track across the top or bottom edge,
/// filled in the accent colour up to `done` (0 to 1). Right to left when
/// the video's words are Arabic, so it fills the way the reader reads.
pub fn paint_progress(frame: &mut RgbaFrame, done: f32, top: bool, colour: [u8; 3], rtl: bool) {
    let (w, h) = (frame.width as usize, frame.height as usize);
    if w < 8 || h < 8 {
        return;
    }
    let thick = ((w.min(h) as f32 * 0.012).round() as usize).max(2);
    let rows = if top { 0..thick } else { h - thick..h };
    let filled = (done.clamp(0.0, 1.0) * w as f32).round() as usize;
    for y in rows {
        for x in 0..w {
            let on = if rtl { x >= w - filled } else { x < filled };
            let (c, a) = if on { (colour, 1.0) } else { ([255, 255, 255], 0.28) };
            let i = (y * w + x) * 4;
            for k in 0..3 {
                let v = frame.data[i + k] as f32;
                frame.data[i + k] = (v + (c[k] as f32 - v) * a).round() as u8;
            }
        }
    }
}

/// Where a block of text goes across the frame.
enum XPos {
    Center,
    /// The ink is centred on this x.
    Mid(f32),
    /// The ink starts at this x.
    Left(f32),
    /// The ink ends at this x.
    Right(f32),
}

struct Block<'a> {
    spans: Vec<Span<'a>>,
    font_px: f32,
    wrap_w: f32,
    x: XPos,
    center_y: f32,
    /// Outline thickness as a share of the font size; 0 for none.
    outline: f32,
    /// A rounded box behind each line: colour and opacity.
    boxed: Option<([u8; 3], u8)>,
    /// 0..1, for fading in and out.
    alpha: f32,
}

/// White or near-black, whichever reads better on `bg`.
fn readable_on(bg: [u8; 3]) -> [u8; 3] {
    let l = 0.2126 * bg[0] as f32 + 0.7152 * bg[1] as f32 + 0.0722 * bg[2] as f32;
    if l > 165.0 {
        INK
    } else {
        WHITE
    }
}

/// The brand mark's logo box (x, y, w, h) in a frame `fw` x `fh`; w and h
/// are 0 without a logo. Vertical videos keep the bottom corners clear of
/// the captions and buttons social apps draw there.
pub fn mark_box(fw: f32, fh: f32, corner: Corner, logo: Option<(u32, u32)>) -> (f32, f32, f32, f32) {
    let m = fw.min(fh);
    let margin = m * 0.045;
    let (w, h) = logo.map(|(w, h)| (w as f32, h as f32)).unwrap_or((0.0, 0.0));
    let bottom = if fh > fw { fh * 0.17 } else { margin };
    let x = match corner {
        Corner::TopLeft | Corner::BottomLeft => margin,
        Corner::TopRight | Corner::BottomRight => fw - margin - w,
    };
    let y = match corner {
        Corner::TopLeft | Corner::TopRight => margin,
        Corner::BottomLeft | Corner::BottomRight => fh - bottom - h.max(m * 0.06),
    };
    (x, y, w, h)
}

/// How big the logo is drawn: it fits a square a little under a tenth of the frame.
pub fn logo_size(fw: u32, fh: u32) -> u32 {
    ((fw.min(fh) as f32) * 0.11).round().max(8.0) as u32
}

/// Blends `c` with coverage `a` over a straight-alpha pixel.
fn over(dst: &mut [u8; 4], c: [u8; 3], a: u8) {
    let sa = a as u32;
    let da = dst[3] as u32;
    let out_a = sa + da * (255 - sa) / 255;
    if out_a == 0 {
        return;
    }
    for i in 0..3 {
        dst[i] = ((c[i] as u32 * sa + dst[i] as u32 * da * (255 - sa) / 255) / out_a) as u8;
    }
    dst[3] = out_a as u8;
}

/// Blends a colour onto an opaque frame pixel; outside the frame is ignored.
pub(crate) fn put(frame: &mut RgbaFrame, x: i64, y: i64, c: [u8; 3], a: u8) {
    if x < 0 || y < 0 || x >= frame.width as i64 || y >= frame.height as i64 {
        return;
    }
    let i = ((y as usize) * frame.width as usize + x as usize) * 4;
    let a = a as u32;
    for k in 0..3 {
        frame.data[i + k] = ((c[k] as u32 * a + frame.data[i + k] as u32 * (255 - a)) / 255) as u8;
    }
}

/// Grows a coverage mask by `r` pixels (a rounded outline around the text).
fn dilate(mask: &[u8], w: usize, h: usize, r: usize) -> Vec<u8> {
    // Offsets inside a disc; rows are done with a running maximum per offset.
    let mut out = vec![0u8; mask.len()];
    let r2 = (r * r + r) as i64;
    for dy in -(r as i64)..=r as i64 {
        let half = ((r2 - dy * dy) as f64).sqrt().floor() as i64;
        // Row maximum over [x - half, x + half] for the source row y + dy.
        for y in 0..h as i64 {
            let sy = y + dy;
            if sy < 0 || sy >= h as i64 {
                continue;
            }
            let src = &mask[sy as usize * w..(sy as usize + 1) * w];
            let row_max = window_max(src, half as usize);
            let dst = &mut out[y as usize * w..(y as usize + 1) * w];
            for (d, m) in dst.iter_mut().zip(row_max) {
                *d = (*d).max(m);
            }
        }
    }
    out
}

/// Maximum of `src[i - r ..= i + r]` for every i, in linear time.
fn window_max(src: &[u8], r: usize) -> Vec<u8> {
    let n = src.len();
    if r == 0 || n == 0 {
        return src.to_vec();
    }
    // Van Herk / Gil-Werman: block-wise prefix and suffix maxima. Zero padding
    // keeps every window full-sized, which the method needs.
    let block = 2 * r + 1;
    let mut padded = vec![0u8; n + 2 * r];
    padded[r..r + n].copy_from_slice(src);
    let m = padded.len();
    let mut left = vec![0u8; m];
    let mut right = vec![0u8; m];
    for i in 0..m {
        left[i] = if i % block == 0 { padded[i] } else { left[i - 1].max(padded[i]) };
    }
    for i in (0..m).rev() {
        right[i] = if i == m - 1 || (i + 1) % block == 0 { padded[i] } else { right[i + 1].max(padded[i]) };
    }
    // Window for output i is padded[i ..= i + 2r].
    (0..n).map(|i| right[i].max(left[i + 2 * r])).collect()
}

/// Anti-aliased coverage of a point in a rounded rectangle (x0, y0, x1, y1).
fn rounded_rect_coverage(x: f32, y: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32) -> f32 {
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r;
    (0.5 - d).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::Id;

    #[test]
    fn window_max_matches_brute_force() {
        let src: Vec<u8> = (0..37u32).map(|i| ((i * 73) % 251) as u8).collect();
        for r in 0..6 {
            let fast = window_max(&src, r);
            for i in 0..src.len() {
                let lo = i.saturating_sub(r);
                let hi = (i + r).min(src.len() - 1);
                assert_eq!(fast[i], *src[lo..=hi].iter().max().unwrap(), "r={r} i={i}");
            }
        }
    }

    #[test]
    fn card_words_are_big_and_stay_inside_the_picture() {
        let edges = |text: &str| {
            let (w, h) = (270usize, 480usize);
            let mut frame = RgbaFrame { width: w as u32, height: h as u32, data: [40, 40, 60, 255].repeat(w * h), time: Time::ZERO };
            let title = Title {
                id: Id::new("t"),
                text: text.into(),
                start: Time::ZERO,
                duration: Time::from_seconds(4.0),
                look: TitleLook::Card,
                motion: Default::default(),
                pin: None,
            };
            CaptionPainter::new().paint_title(&mut frame, &title, Time::from_seconds(2.0), None, None);
            let inked: Vec<(usize, usize)> = (0..w * h).filter(|i| frame.data[i * 4..i * 4 + 3] != [40, 40, 60]).map(|i| (i % w, i / w)).collect();
            let xs = (inked.iter().map(|p| p.0).min().unwrap(), inked.iter().map(|p| p.0).max().unwrap());
            let ys = (inked.iter().map(|p| p.1).min().unwrap(), inked.iter().map(|p| p.1).max().unwrap());
            (xs, ys)
        };
        for text in [
            "Sleep",
            "3 tips for better sleep",
            "Internationalisation matters",
            "نصائح لنوم أفضل",
            "First: go to bed at the same time every night, even at the weekend",
        ] {
            let (xs, ys) = edges(text);
            assert!(xs.0 > 8 && xs.1 < 262, "{text}: {xs:?}");
            assert!(ys.0 > 60 && ys.1 < 380, "{text}: {ys:?}");
            assert!(ys.1 - ys.0 > 18, "{text}: big enough, {ys:?}");
        }
    }

    #[test]
    fn a_missing_font_falls_back_to_cairo() {
        let page = CaptionPage {
            start: Time::ZERO,
            end: Time::from_seconds(2.0),
            words: vec![qassa_timeline::TimedWord { text: "مرحبا".into(), start: Time::ZERO, end: Time::from_seconds(1.0), asset: "a".into(), index: 0 }],
        };
        let draw = |font: Option<&str>| {
            let mut p = CaptionPainter::new();
            p.set_font(font);
            let mut f = RgbaFrame { width: 160, height: 160, data: vec![40; 160 * 160 * 4], time: Time::ZERO };
            p.paint(&mut f, &page, Time::from_seconds(0.5), &CaptionStyle::default());
            (p.family(), f.data)
        };
        let (cairo, plain) = draw(None);
        assert_eq!(cairo, "Cairo");
        assert!(plain.iter().any(|&b| b != 40), "drew the caption");
        let (family, missing) = draw(Some("Not A Real Font"));
        assert_eq!(family, "Cairo");
        assert_eq!(missing, plain, "a font that is not there draws as Cairo");
        let (family, named) = draw(Some("cairo"));
        assert_eq!(family, "Cairo");
        assert_eq!(named, plain);
    }

    #[test]
    fn dilate_grows_a_dot_into_a_disc() {
        let mut m = vec![0u8; 11 * 11];
        m[5 * 11 + 5] = 255;
        let d = dilate(&m, 11, 11, 3);
        assert_eq!(d[5 * 11 + 8], 255); // 3 to the right
        assert_eq!(d[2 * 11 + 5], 255); // 3 up
        assert_eq!(d[2 * 11 + 2], 0); // corner is outside the disc
        assert_eq!(d[5 * 11 + 9], 0);
    }
}
