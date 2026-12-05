//! Reading SRT and WebVTT files into captions.

use qassa_timeline::*;

const SRT: &str =
    "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Hello</i> there\r\n\r\n2\r\n00:00:03,000 --> 00:00:05,000\r\n{\\an8}- مرحبا بكم\r\nفي قصة\r\n\r\n";

const VTT: &str = "WEBVTT\n\nNOTE made by hand\n\nSTYLE\n::cue { color: yellow }\n\nintro\n00:01.000 --> 00:02.000 align:start position:10%\nFirst <b>line</b>\n\n00:00:04.250 --> 00:00:06.000\nSecond\n";

#[test]
fn srt_cues_drop_tags_and_join_lines() {
    let cues = parse_subtitles(SRT).unwrap();
    assert_eq!(cues.len(), 2);
    assert_eq!(cues[0].text, "Hello there");
    assert_eq!(cues[0].start, Time::from_seconds(1.0));
    assert_eq!(cues[0].end, Time::from_seconds(2.5));
    assert_eq!(cues[1].text, "مرحبا بكم في قصة");
}

#[test]
fn vtt_without_hours_and_with_settings() {
    let cues = parse_subtitles(VTT).unwrap();
    assert_eq!(cues.len(), 2);
    assert_eq!(cues[0].text, "First line");
    assert_eq!(cues[1].start, Time::from_seconds(4.25));
}

#[test]
fn a_file_without_cues_is_refused() {
    assert!(parse_subtitles("just some text\n\nmore").is_err());
}

#[test]
fn words_share_each_cue_and_stay_in_order() {
    let tr = transcript_from_cues(&parse_subtitles(SRT).unwrap());
    assert_eq!(tr.language, "ar");
    assert_eq!(tr.words.len(), 6);
    tr.validate().unwrap();
    assert_eq!(tr.words[0].start, Time::from_seconds(1.0));
    assert_eq!(tr.words[1].end, Time::from_seconds(2.5));
    assert!(tr.words[0].end <= tr.words[1].start);
    assert_eq!(tr.words[2].text, "مرحبا");
}

#[test]
fn saved_subtitles_read_back() {
    let tr = transcript_from_cues(&parse_subtitles(VTT).unwrap());
    // Too few words to tell.
    assert_eq!(tr.language, "und");
    let text: Vec<String> = tr.words.iter().map(|w| w.text.clone()).collect();
    assert_eq!(text, ["First", "line", "Second"]);
}

#[test]
fn old_encodings_are_read() {
    // "مرحبا" in Windows Arabic (1256).
    let arabic = [0xE3, 0xD1, 0xCD, 0xC8, 0xC7];
    assert_eq!(decode_subtitle_bytes(&arabic), "مرحبا");
    // "café" in Windows Latin (1252).
    assert_eq!(decode_subtitle_bytes(b"caf\xe9"), "café");
    // UTF-16 with a mark.
    let utf16: Vec<u8> = [0xFFFEu16.swap_bytes()].into_iter().chain("Hi".encode_utf16()).flat_map(|u| u.to_le_bytes()).collect();
    assert_eq!(decode_subtitle_bytes(&utf16), "Hi");
    assert_eq!(decode_subtitle_bytes("نعم".as_bytes()), "نعم");
}

#[test]
fn blank_lines_with_spaces_still_separate_cues() {
    let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n  \n2\n00:00:03,000 --> 00:00:04,000\nWorld\n";
    let cues = parse_subtitles(srt).unwrap();
    assert_eq!(cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Hello", "World"]);
}

#[test]
fn languages_are_guessed_or_left_unknown() {
    assert_eq!(guess_language("What is the plan and what do you think of it"), "en");
    assert_eq!(guess_language("Je ne sais pas, est-ce que vous venez à la fête"), "fr");
    assert_eq!(guess_language("Bu çok güzel bir gün ve ben mutluyum"), "tr");
    assert_eq!(guess_language("مرحبا بكم في قصة"), "ar");
    assert_eq!(guess_language("سلام، چطوری؟ خیلی خوبم"), "fa");
    assert_eq!(guess_language("یہ بہت اچھا ہے"), "ur");
    assert_eq!(guess_language("Okay"), "und");
}
