use sard_director::*;
use sard_timeline::{Time, TimedWord};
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
    let dir = std::env::temp_dir().join(format!("sard-director-test-{}", std::process::id()));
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
    let ok = script(
        "ok.sh",
        &format!("echo '{{\"progress\":0.5}}'\necho '{}'", serde_json::json!({ "text": answer })),
    );
    let thinker = Thinker { helper: ok, model: "/models/m.gguf".into() };
    let mut seen = Vec::new();
    let found = thinker.find(&ss, "en", ShortLength::default(), 3, &mut |p| {
        seen.push(p);
        true
    }).unwrap();
    assert_eq!(found[0].title, "T");
    assert_eq!(found.len(), 3, "the simple rules fill in the rest: {found:?}");
    assert!(found[1].score < found[0].score);
    assert!(!seen.is_empty() && seen.iter().all(|p| (0.0..=1.0).contains(p)));

    // Cancelling stops the helper.
    let slow = script("slow.sh", "echo '{\"progress\":0.1}'\nsleep 30\necho '{\"text\":\"late\"}'");
    let t = Thinker { helper: slow, model: "m".into() };
    let started = std::time::Instant::now();
    assert!(matches!(t.run("p", "g", &mut |_| false), Err(ThinkError::Cancelled)));
    assert!(started.elapsed().as_secs() < 10);

    // Errors from the helper, or a helper that dies, come back as errors.
    let bad = script("bad.sh", "echo '{\"error\":\"out of memory\"}'\nexit 1");
    let e = Thinker { helper: bad, model: "m".into() }.run("p", "g", &mut |_| true).unwrap_err();
    assert!(e.to_string().contains("out of memory"));
    let dead = script("dead.sh", "exit 3");
    assert!(Thinker { helper: dead, model: "m".into() }.run("p", "g", &mut |_| true).is_err());
    assert!(Thinker { helper: "/no/such/helper".into(), model: "m".into() }.run("p", "g", &mut |_| true).is_err());
}

#[test]
fn model_file_is_known() {
    assert!(QWEN3_4B.url.ends_with(QWEN3_4B.file));
    assert_eq!(QWEN3_4B.sha256.len(), 64);
    let dir = std::env::temp_dir().join("sard-director-none");
    assert!(!QWEN3_4B.is_ready_in(&dir));
}

/// The real helper and a real (tiny, random) model: set SARD_THINK_HELPER
/// and SARD_THINK_MODEL. The words are nonsense but the grammar must hold.
#[test]
fn real_helper_answers_in_the_grammar() {
    let (Some(helper), Some(model)) = (std::env::var_os("SARD_THINK_HELPER"), std::env::var_os("SARD_THINK_MODEL")) else {
        eprintln!("skipped: SARD_THINK_HELPER / SARD_THINK_MODEL not set");
        return;
    };
    let ss = sentences(&talk());
    let thinker = Thinker { helper: helper.into(), model: model.into() };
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
