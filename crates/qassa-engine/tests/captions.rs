//! Animated captions: words by word, popping in, key words in colour.
use qassa_engine::CaptionPainter;
use qassa_media::RgbaFrame;
use qassa_timeline::{CaptionAnimation, CaptionPage, CaptionStyle, Time, TimedWord};

fn s(x: f64) -> Time {
    Time::from_seconds(x)
}

fn page(words: &[&str]) -> CaptionPage {
    let words: Vec<TimedWord> = words
        .iter()
        .enumerate()
        .map(|(i, w)| TimedWord { text: (*w).into(), start: s(i as f64), end: s(i as f64 + 0.9), asset: "a".into(), index: i })
        .collect();
    CaptionPage { start: s(0.0), end: s(words.len() as f64), words }
}

fn frame() -> RgbaFrame {
    RgbaFrame { width: 360, height: 640, data: [40u8, 60, 90, 255].repeat(360 * 640), time: Time::ZERO }
}

/// Pixels that are clearly text-coloured (bright), not background or outline.
fn ink(f: &RgbaFrame) -> usize {
    f.data.chunks(4).filter(|p| p[0] > 200 || p[1] > 200).count()
}

fn coloured(f: &RgbaFrame, c: [u8; 3]) -> usize {
    f.data.chunks(4).filter(|p| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() < 8)).count()
}

fn drawn(p: &CaptionPage, t: f64, style: &CaptionStyle) -> RgbaFrame {
    let mut f = frame();
    CaptionPainter::new().paint_with_accent(&mut f, p, s(t), style, None);
    f
}

#[test]
fn word_by_word_shows_only_what_was_said_in_both_directions() {
    for words in [&["we", "spent", "three", "days"][..], &["قضينا", "ثلاثة", "أيام", "هناك"][..]] {
        let p = page(words);
        let karaoke = CaptionStyle { animation: CaptionAnimation::Words, ..CaptionStyle::default() };
        let (early, later, all) = (ink(&drawn(&p, 0.5, &karaoke)), ink(&drawn(&p, 2.5, &karaoke)), ink(&drawn(&p, 3.5, &karaoke)));
        assert!(early > 0 && early < later && later < all, "{words:?}: {early} {later} {all}");
        // Once everything is said it looks like the plain caption.
        let plain = ink(&drawn(&p, 3.5, &CaptionStyle::default()));
        assert!((all as i64 - plain as i64).abs() < plain as i64 / 50, "{all} vs {plain}");
    }
}

#[test]
fn a_caption_pops_in() {
    let p = page(&["hello", "there"]);
    let pop = CaptionStyle { animation: CaptionAnimation::Pop, ..CaptionStyle::default() };
    let start = ink(&drawn(&p, 0.03, &pop));
    let settled = ink(&drawn(&p, 0.6, &pop));
    assert!(start < settled, "{start} {settled}");
    assert_eq!(settled, ink(&drawn(&p, 0.6, &CaptionStyle::default())));
}

#[test]
fn key_words_keep_their_colour() {
    let p = page(&["we", "spent", "300", "riyals"]);
    let orange = [255, 122, 69];
    // At 0.5 s "we" is spoken (yellow); "300" is not, so it is orange only with key words on.
    assert_eq!(coloured(&drawn(&p, 0.5, &CaptionStyle::default()), orange), 0);
    let keyed = CaptionStyle { keywords: true, ..CaptionStyle::default() };
    assert!(coloured(&drawn(&p, 0.5, &keyed), orange) > 50);
}
