use qassa_speech::*;
use qassa_timeline::{Time, Word};
use sha1::{Digest, Sha1};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;

fn cs(x: i64) -> Time {
    from_centis(x)
}

#[test]
fn word_pieces_are_joined_and_noise_dropped() {
    let pieces = vec![
        Word::new(" [Music]", cs(0), cs(50)),
        Word::new(" مرح", cs(100), cs(130)),
        Word::new("با", cs(130), cs(160)),
        Word::new(" world", cs(170), cs(200)),
        Word::new(" ", cs(200), cs(210)),
        Word::new(" (laughs)", cs(210), cs(250)),
    ];
    assert_eq!(tidy(pieces), vec![Word::new("مرحبا", cs(100), cs(160)), Word::new("world", cs(170), cs(200))]);
}

/// 1 s of silence, then 2 s of tone.
fn speechlike() -> PathBuf {
    let path = std::env::temp_dir().join("qassa-speech-test.m4a");
    if !path.exists() {
        // Made under another name, then moved: tests running at once never read half a file.
        let tmp = path.with_file_name(format!("part-{}-{:?}-{}", std::process::id(), std::thread::current().id(), path.file_name().unwrap().to_string_lossy()));
        assert!(Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=1", "-f", "lavfi", "-i"])
            .arg("sine=frequency=300:duration=2:sample_rate=48000")
            .args(["-filter_complex", "[0][1]concat=n=2:v=0:a=1", "-c:a", "aac"])
            .arg(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::rename(&tmp, &path).unwrap();
    }
    path
}

#[test]
fn a_file_becomes_timed_words() {
    let pcm = load_pcm(speechlike()).unwrap();
    assert!((pcm.len() as f64 / SAMPLE_RATE as f64 - 3.0).abs() < 0.1, "{} samples", pcm.len());
    let mut seen = Vec::new();
    let t = transcribe_file(speechlike(), &mut FakeTranscriber, Some("ar"), &mut |p| {
        seen.push(p);
        true
    })
    .unwrap();
    assert_eq!(t.language, "ar");
    // Only the 2 s of tone are "heard": four half-second words from 1 s on.
    assert_eq!(t.words.len(), 4, "{:?}", t.words);
    assert_eq!(t.words[0].text, "word1");
    assert!(t.words[0].start >= Time::from_seconds(0.95));
    assert_eq!(seen.last(), Some(&1.0));
    // Cancelling stops it.
    let r = transcribe_file(speechlike(), &mut FakeTranscriber, None, &mut |p| p < 0.3);
    assert!(matches!(r, Err(SpeechError::Cancelled)));
}

/// A transcriber that fails if it is ever asked to listen.
struct NeverCalled;
impl Transcriber for NeverCalled {
    fn transcribe(&mut self, _: &[f32], _: Option<&str>, _: &mut dyn FnMut(f32) -> bool) -> SpeechResult<(String, Vec<Word>)> {
        Err(SpeechError::Model("a silent file was sent to the model".into()))
    }
}

#[test]
fn a_silent_sound_track_has_no_words_and_no_error() {
    // B-roll and photos made into videos often carry digital silence.
    let path = std::env::temp_dir().join(format!("qassa-silent-{}.m4a", std::process::id()));
    assert!(Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=2", "-c:a", "aac"])
        .arg(&path)
        .status()
        .unwrap()
        .success());
    let t = transcribe_file(&path, &mut NeverCalled, Some("ar"), &mut |_| true).unwrap();
    assert!(t.words.is_empty());
    assert_eq!(t.language, "ar");
    let _ = std::fs::remove_file(&path);
}

/// Serves `data` (honouring Range) for `requests` requests.
fn serve(data: Vec<u8>, requests: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/model.bin", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().take(requests) {
            let mut stream = stream.unwrap();
            let mut from = 0usize;
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some(r) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                    from = r.trim().trim_end_matches('-').parse().unwrap();
                }
            }
            let body = &data[from..];
            let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(body);
        }
    });
    url
}

fn model_for(data: &[u8]) -> SpeechModel {
    let sha: String = Sha1::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    SpeechModel { file: "test-model.bin", url: "", bytes: data.len() as u64, sha1: Box::leak(sha.into_boxed_str()) }
}

#[test]
fn download_resumes_and_checks_the_model() {
    let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let model = model_for(&data);
    let dir = std::env::temp_dir().join(format!("qassa-models-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let url = serve(data.clone(), 2);
    // Stop half way...
    let r = download_model(&model, &url, &dir, &mut |done, _| done < 150_000);
    assert!(matches!(r, Err(DownloadError::Cancelled)));
    assert!(!model.is_ready_in(&dir));
    // ...and carry on from there.
    let mut first = None;
    let path = download_model(&model, &url, &dir, &mut |done, total| {
        first.get_or_insert(done);
        assert_eq!(total, data.len() as u64);
        true
    })
    .unwrap();
    assert!(first.unwrap() > 150_000, "should resume, started at {first:?}");
    assert_eq!(std::fs::read(&path).unwrap(), data);
    assert!(model.is_ready_in(&dir));
    // Already there: no network needed.
    download_model(&model, "http://127.0.0.1:9/never", &dir, &mut |_, _| true).unwrap();

    // A damaged file is thrown away.
    let wrong = SpeechModel { file: "other.bin", sha1: "0000000000000000000000000000000000000000", ..model.clone() };
    let url = serve(data, 1);
    assert!(matches!(download_model(&wrong, &url, &dir, &mut |_, _| true), Err(DownloadError::Damaged)));
    assert!(!dir.join("other.bin.part").exists() && !dir.join("other.bin").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn filler_prompts_only_for_known_languages() {
    use qassa_speech::filler_prompt;
    assert!(filler_prompt(Some("en")).unwrap().contains("Umm"));
    assert!(filler_prompt(Some("ar")).unwrap().contains("امم"));
    assert_eq!(filler_prompt(None), None);
    assert_eq!(filler_prompt(Some("fr")), None);
}

#[test]
fn word_notes_join_the_prompt_after_the_hesitations() {
    use qassa_speech::initial_prompt;
    assert_eq!(initial_prompt(None, "  "), None);
    assert_eq!(initial_prompt(None, "Qassa, Al Ain").as_deref(), Some("Qassa, Al Ain"));
    let en = initial_prompt(Some("en"), "Qassa").unwrap();
    assert!(en.starts_with("Umm") && en.ends_with(" Qassa"));
    assert_eq!(initial_prompt(Some("ar"), ""), Some(qassa_speech::filler_prompt(Some("ar")).unwrap().to_owned()));
    assert!(initial_prompt(None, &"x".repeat(500)).unwrap().chars().count() <= 220);
}
