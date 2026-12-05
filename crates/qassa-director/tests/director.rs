use qassa_director::*;
use qassa_timeline::{Time, TimedWord};
use std::path::PathBuf;

fn s(x: f64) -> Time {
    Time::from_seconds(x)
}

/// Words spoken at 2.5 a second, each line followed by `gap` seconds of quiet.
fn speak(lines: &[(&str, f64)]) -> Vec<TimedWord> {
    let mut t = 0.0;
    let mut out = Vec::new();
    for (line, gap) in lines {
        for w in line.split_whitespace() {
            out.push(TimedWord { text: w.into(), start: s(t), end: s(t + 0.35), asset: "v".into(), index: out.len() });
            t += 0.4;
        }
        t += gap;
    }
    out
}

const FILLER: &str = "and then we went to the shop and looked around for a while before going home again";

fn talk() -> Vec<TimedWord> {
    let mut lines: Vec<(&str, f64)> = Vec::new();
    for _ in 0..6 {
        lines.push((FILLER, 0.8)); // 18 words: 7.2 s, no punctuation, then a pause
    }
    lines.push(("Why do most people never finish their first video?", 0.3));
    lines.push(("The biggest mistake is waiting for the perfect camera.", 0.3));
    lines.push(("I filmed my first 100 videos on an old phone.", 0.3));
    lines.push(("Nobody cared about the picture, they cared about the story.", 0.3));
    lines.push(("So start today with what you have.", 0.3));
    lines.push(("That is the whole secret.", 1.0));
    for _ in 0..6 {
        lines.push((FILLER, 0.8));
    }
    speak(&lines)
}

#[test]
fn words_become_sentences_at_punctuation_and_pauses() {
    let words = speak(&[("Hello there.", 0.1), ("how are", 0.9), ("you doing؟", 0.0)]);
    let ss = sentences(&words);
    let texts: Vec<&str> = ss.iter().map(|x| x.text.as_str()).collect();
    assert_eq!(texts, vec!["Hello there.", "how are", "you doing؟"]);
    assert!(ss[2].is_question() && ss[0].ends_cleanly() && !ss[1].ends_cleanly());
    assert_eq!(ss[0].words, 2);
    // Very long runs without punctuation are split so moments can end inside them.
    let long = speak(&[(&FILLER.repeat(4), 0.0)]);
    assert!(sentences(&long).iter().all(|x| (x.end - x.start) <= s(20.5)));
}

#[test]
fn quick_picks_find_the_strong_part_and_never_overlap() {
    let ss = sentences(&talk());
    let len = ShortLength::default();
    let picks = quick_moments(&ss, len, 3);
    assert!(!picks.is_empty() && picks.len() <= 3);
    let best = &picks[0];
    assert!(best.hook.starts_with("Why do most people"), "{best:?}");
    assert!(best.duration() >= len.min && best.duration() <= len.max);
    assert!(best.score > picks.last().unwrap().score || picks.len() == 1);
    for (i, a) in picks.iter().enumerate() {
        for b in &picks[i + 1..] {
            assert!(a.end <= b.start || b.end <= a.start, "{a:?} overlaps {b:?}");
        }
    }
    assert!(best.hook.split_whitespace().count() <= 13);
    assert!(!best.title.is_empty() && best.title.split_whitespace().count() <= 8);
    // Plain talk with no strong lines still gives several picks of a good length.
    let plain: Vec<(&str, f64)> = (0..10).map(|_| ("word word word word word word word word word word word word word word word word word", 1.0)).collect();
    let picks = quick_moments(&sentences(&speak(&plain)), len, 5);
    assert!(picks.len() >= 2, "{picks:?}");
    // Too little speech: nothing to suggest.
    assert!(quick_moments(&sentences(&speak(&[("Hi.", 0.0)])), len, 3).is_empty());
}

#[test]
fn prompt_lists_numbered_sentences_and_asks_in_the_videos_language() {
    let ss = sentences(&talk());
    let p = prompt(&ss[2..5], 2, "ar", 3, ShortLength::default());
    assert!(p.contains("\n2 [0:"), "{p}");
    assert!(p.contains("\n4 ["));
    assert!(!p.contains("\n5 ["));
    assert!(p.contains("in Arabic"));
    assert!(p.contains("between 20 and 60 seconds"));
    assert!(p.contains("/no_think") && p.ends_with("<think>\n\n</think>\n\n"));
    let g = grammar(3);
    assert!(g.starts_with("root ::=") && g.contains("{0,2}"));
}

#[test]
fn model_answers_are_checked_against_the_transcript() {
    let ss = sentences(&talk());
    let len = ShortLength::default();
    let q = ss.iter().position(|x| x.text.starts_with("Why do")).unwrap();
    let reply = format!(
        r#"{{"moments":[
            {{"start":{q},"end":{e},"title":"ابدأ اليوم","hook":"لماذا لا يكمل الناس فيديوهم الأول؟","why":"سؤال قوي"}},
            {{"start":{q1},"end":{e1},"title":"overlaps","hook":"x","why":"x"}},
            {{"start":999,"end":1000,"title":"nowhere","hook":"x","why":"x"}},
            {{"start":{after},"end":{last},"title":"far too long","hook":"","why":""}}
        ]}}"#,
        e = q + 5,
        q1 = q + 1,
        e1 = q + 3,
        after = q + 6,
        last = ss.len() - 1
    );
    let got = parse_reply(&reply, &ss, len);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0].title, "ابدأ اليوم");
    assert_eq!(got[0].start, ss[q].start);
    assert!(got[0].score > got[1].score);
    // The too-long one was shortened to fit, and given a hook from its first line.
    assert!(got[1].duration() <= len.max && got[1].duration() >= len.min);
    assert!(got[1].hook.starts_with("and then"));
    assert!(parse_reply("I could not find anything", &ss, len).is_empty());
    assert!(parse_reply("{\"moments\": 3}", &ss, len).is_empty());
}

fn script(name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("qassa-director-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\ncat > /dev/null\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn thinker_talks_to_the_helper_program() {
    let ss = sentences(&talk());
    let q = ss.iter().position(|x| x.text.starts_with("Why do")).unwrap();
    let answer = format!(r#"{{"moments":[{{"start":{q},"end":{},"title":"T","hook":"H","why":"W"}}]}}"#, q + 5);
    let ok = script("ok.sh", &format!("echo '{{\"progress\":0.5}}'\necho '{}'", serde_json::json!({ "text": answer })));
    let thinker = Thinker::new(ok, "/models/m.gguf".into());
    let mut seen = Vec::new();
    let found = thinker
        .find(&ss, "en", ShortLength::default(), 3, &mut |p| {
            seen.push(p);
            true
        })
        .unwrap();
    assert_eq!(found[0].title, "T");
    assert_eq!(found.len(), 3, "the simple rules fill in the rest: {found:?}");
    assert!(found[1].score < found[0].score);
    assert!(!seen.is_empty() && seen.iter().all(|p| (0.0..=1.0).contains(p)));

    // Cancelling stops the helper.
    let slow = script("slow.sh", "echo '{\"progress\":0.1}'\nsleep 30\necho '{\"text\":\"late\"}'");
    let t = Thinker::new(slow, "m".into());
    let started = std::time::Instant::now();
    assert!(matches!(t.run("p", "g", &mut |_| false), Err(ThinkError::Cancelled)));
    assert!(started.elapsed().as_secs() < 10);

    // Errors from the helper, or a helper that dies, come back as errors.
    let bad = script("bad.sh", "echo '{\"error\":\"out of memory\"}'\nexit 1");
    let e = Thinker::new(bad.clone(), "m".into()).run("p", "g", &mut |_| true).unwrap_err();
    assert!(e.to_string().contains("out of memory"));
    let dead = script("dead.sh", "exit 3");
    assert!(Thinker::new(dead.clone(), "m".into()).run("p", "g", &mut |_| true).is_err());
    assert!(Thinker::new("/no/such/helper".into(), "m".into()).run("p", "g", &mut |_| true).is_err());

    // The graphics-card helper goes first and says which card it uses.
    let gpu = script("gpu.sh", "echo '{\"device\":\"Test GPU\"}'\necho '{\"text\":\"from gpu\"}'");
    let t = Thinker::new(dead.clone(), "m".into()).with_gpu(Some(gpu));
    assert_eq!(t.run("p", "g", &mut |_| true).unwrap(), "from gpu");
    assert_eq!(t.device().as_deref(), Some("Test GPU"));
    // When it cannot run (no driver, too little memory), the processor takes over, for good.
    let ok2 = script("ok2.sh", "echo '{\"device\":null}'\necho '{\"text\":\"from cpu\"}'");
    let t = Thinker::new(ok2, "m".into()).with_gpu(Some("/no/such/gpu-helper".into()));
    assert_eq!(t.run("p", "g", &mut |_| true).unwrap(), "from cpu");
    assert!(t.gpu_failed() && t.device().is_none());
    let t = Thinker::new(script("ok3.sh", "echo '{\"text\":\"cpu\"}'"), "m".into()).with_gpu(Some(bad));
    assert_eq!(t.run("p", "g", &mut |_| true).unwrap(), "cpu");
}

#[cfg(unix)]
#[test]
fn a_raw_request_sends_no_grammar_and_its_own_sampling() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("qassa-director-raw-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let seen = dir.join("request.json");
    let path = dir.join("echo.sh");
    std::fs::write(&path, format!("#!/bin/sh\ncat > '{}'\necho '{{\"text\":\"<|speech_1|>\"}}'\n", seen.display())).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let t = Thinker::new(path, "voice.gguf".into());
    let extra = serde_json::json!({ "special": true, "stop": "<|END|>", "sampling": { "temperature": 0.7, "topK": 40, "topP": 0.9, "repeatPenalty": 1.1 } });
    assert_eq!(t.run_raw("say it", 300, &extra, &mut |_| true).unwrap(), "<|speech_1|>");
    let sent: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&seen).unwrap()).unwrap();
    assert!(sent["grammar"].is_null());
    assert_eq!(sent["maxTokens"], 300);
    assert_eq!(sent["context"], 4096);
    assert_eq!(sent["special"], true);
    assert_eq!(sent["sampling"]["topK"], 40);
    assert_eq!(sent["prompt"], "say it");
}

#[test]
fn model_file_is_known() {
    assert!(QWEN3_4B.url.ends_with(QWEN3_4B.file));
    assert_eq!(QWEN3_4B.sha256.len(), 64);
    let dir = std::env::temp_dir().join("qassa-director-none");
    assert!(!QWEN3_4B.is_ready_in(&dir));
}

/// The real helper and a real (tiny, random) model: set QASSA_THINK_HELPER
/// and QASSA_THINK_MODEL. The words are nonsense but the grammar must hold.
#[test]
fn real_helper_answers_in_the_grammar() {
    let (Some(helper), Some(model)) = (std::env::var_os("QASSA_THINK_HELPER"), std::env::var_os("QASSA_THINK_MODEL")) else {
        eprintln!("skipped: QASSA_THINK_HELPER / QASSA_THINK_MODEL not set");
        return;
    };
    let ss = sentences(&talk());
    let thinker = Thinker::new(helper.into(), model.into());
    let text = thinker.run(&prompt(&ss, 0, "ar", 3, ShortLength::default()), &grammar(3), &mut |_| true).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    let moments = v["moments"].as_array().unwrap();
    assert!(moments.len() <= 3);
    for m in moments {
        assert!(m["start"].is_u64() && m["end"].is_u64() && m["title"].is_string() && m["hook"].is_string());
    }
    // And the whole path, whatever the nonsense model picks.
    let found = thinker.find(&ss, "ar", ShortLength::default(), 3, &mut |_| true).unwrap();
    assert_eq!(found.len(), 3);
}

#[test]
fn every_pick_says_honestly_what_speaks_for_and_against_it() {
    let len = ShortLength::default();
    // A strong part: opens with a question, ends on a full stop, steady talk.
    let good = speak(&[
        ("Why do most people never finish their first video?", 0.3),
        ("The biggest mistake is waiting for the perfect camera.", 0.3),
        ("I filmed my first 100 videos on an old phone.", 0.3),
        ("Nobody cared about the picture, they cared about the story.", 0.3),
        ("So start today with what you have and keep going every single week.", 0.3),
        ("That is the whole secret and it works for everyone who tries it.", 0.3),
        ("Try it this week and tell me how it went for you.", 0.0),
    ]);
    let ss = sentences(&good);
    let mut m = Moment {
        start: ss[0].start,
        end: ss.last().unwrap().end,
        title: "t".into(),
        hook: "h".into(),
        why: String::new(),
        score: 1.0,
        by: PickedBy::Ai,
        sure: Sure::Low,
        signals: vec![],
    };
    assess(&mut m, &ss, len);
    assert!(m.signals.contains(&Signal::OpensWithQuestion), "{:?}", m.signals);
    assert!(m.signals.contains(&Signal::EndsCleanly));
    assert!(m.signals.iter().all(|s| s.is_good()), "{:?}", m.signals);
    assert_eq!(m.sure, Sure::High, "{:?}", m.signals);

    // A weak part: flat opening, a long silence inside, stops mid-sentence.
    let weak = speak(&[(FILLER, 0.8), (FILLER, 2.5), (FILLER, 0.0)]);
    let ss = sentences(&weak);
    let mut w = Moment { start: ss[0].start, end: ss.last().unwrap().end, ..m.clone() };
    assess(&mut w, &ss, len);
    for bad in [Signal::FlatOpening, Signal::LongPause, Signal::EndsMidThought] {
        assert!(w.signals.contains(&bad), "{bad:?} missing from {:?}", w.signals);
    }
    assert_eq!(w.sure, Sure::Low);

    // Quick picks are labelled as the rules' picks and assessed too.
    let picks = quick_moments(&sentences(&talk()), len, 2);
    assert!(picks.iter().all(|p| p.by == PickedBy::Rules && !p.signals.is_empty()));
}

#[test]
fn the_outline_splits_a_talk_into_touching_parts_at_pauses() {
    let words = talk();
    let ss = sentences(&words);
    let end = words.last().unwrap().end + s(2.0);
    let parts = outline(&ss, end);
    assert!(parts.len() >= 3, "{} parts", parts.len());
    assert_eq!(parts[0].start, Time::ZERO);
    assert_eq!(parts.last().unwrap().end, end);
    for w in parts.windows(2) {
        assert_eq!(w[0].end, w[1].start, "parts touch");
        // A boundary never falls inside a word.
        assert!(!words.iter().any(|x| x.start < w[0].end && w[0].end < x.end));
    }
    assert_eq!(parts.iter().map(|p| p.words).sum::<usize>(), words.len());
    assert!(parts.iter().all(|p| !p.title.is_empty() && p.title.split_whitespace().count() <= 7));
    // A short clip is one part.
    let short = speak(&[("Hello there, welcome back.", 0.3), ("Today is a good day.", 0.0)]);
    assert_eq!(outline(&sentences(&short), s(5.0)).len(), 1);
}

/// A stand-in AI service on this computer: answers every chat request with
/// `content`, and passes the request it got back through the channel.
fn fake_service(status: u16, content: String) -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(2) {
            let mut stream = stream.unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 8192];
            // Read headers, then the body by Content-Length.
            loop {
                let n = stream.read(&mut buf).unwrap();
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req).to_string();
                if let Some(h) = text.find("\r\n\r\n") {
                    let len = text
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if req.len() >= h + 4 + len {
                        break;
                    }
                }
            }
            tx.send(String::from_utf8_lossy(&req).to_string()).ok();
            let body = if status == 200 {
                serde_json::json!({"choices":[{"index":0,"message":{"role":"assistant","content":content}}]}).to_string()
            } else {
                r#"{"error":{"message":"Incorrect API key provided"}}"#.to_owned()
            };
            let head = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body.as_bytes()).unwrap();
        }
    });
    (format!("http://{addr}/v1"), rx)
}

#[test]
fn your_own_key_sends_only_the_words_and_its_answer_is_checked_the_same_way() {
    let ss = sentences(&talk());
    let q = ss.iter().position(|x| x.text.starts_with("Why do")).unwrap();
    let answer = format!(
        r#"{{"moments":[{{"start":{q},"end":{e},"title":"Start today","hook":"Why most people never finish","why":"A strong question"}},{{"start":999,"end":1000,"title":"x","hook":"x","why":"x"}}]}}"#,
        e = q + 5
    );
    let (url, got) = fake_service(200, answer);
    let thinker = Thinker::remote(Remote { base_url: url, key: "sk-test".into(), model: "some-model".into() });
    let found = thinker.find(&ss, "en", ShortLength::default(), 2, &mut |_| true).unwrap();
    assert_eq!(found[0].title, "Start today");
    assert_eq!(found[0].start, ss[q].start);
    assert!(found.iter().all(|m| m.title != "x"), "made-up sentence numbers are dropped");
    let req = got.recv().unwrap();
    assert!(req.starts_with("POST /v1/chat/completions"));
    assert!(req.contains("Bearer sk-test") && req.contains("\"model\":\"some-model\""));
    assert!(req.contains("Why do most people never finish"), "the transcript is sent");
    assert!(!req.contains("<|im_start|>"), "plain chat messages, not the built-in model's format");
}

#[test]
fn a_refused_key_is_said_plainly() {
    let (url, _got) = fake_service(401, String::new());
    let r = Remote { base_url: url, key: "bad".into(), model: "m".into() };
    let err = r.check().unwrap_err().to_string();
    assert!(err.contains("the key was refused") && err.contains("Incorrect API key"), "{err}");
}
