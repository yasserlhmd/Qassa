//! Asking the language model: the prompt, a grammar that keeps its answer
//! to the JSON we read, checking the answer, and running the helper program.

use crate::moments::{assess, quick_moments, Moment, PickedBy, Sentence, ShortLength, Sure};
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ThinkError {
    #[error("could not download the AI model: {0}")]
    Network(String),
    #[error("could not save the AI model: {0}")]
    Disk(#[from] std::io::Error),
    #[error("the downloaded AI model was damaged; please try again")]
    Damaged,
    #[error("the AI model failed: {0}")]
    Model(String),
    #[error("cancelled")]
    Cancelled,
    /// The same model file is already being downloaded (by another job).
    #[error("this AI model is already downloading; wait for it to finish")]
    Busy,
}

/// Transcripts longer than this many words are read in parts, so each part
/// fits the model's memory comfortably on an ordinary laptop.
pub const CHUNK_WORDS: usize = 3000;

pub(crate) fn language_name(code: &str) -> &str {
    match code {
        "ar" => "Arabic",
        "en" => "English",
        "fr" => "French",
        "es" => "Spanish",
        "de" => "German",
        "tr" => "Turkish",
        "ur" => "Urdu",
        "fa" => "Persian",
        "id" => "Indonesian",
        "hi" => "Hindi",
        // Imported subtitles in a language Qassa could not tell.
        "und" => "the language they are written in",
        other => other,
    }
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The request for sentences `first..first+part.len()` of the transcript,
/// as (system, user) messages.
pub fn messages(part: &[Sentence], first: usize, language: &str, count: usize, len: ShortLength) -> (String, String) {
    let lang = language_name(language);
    let (min, max) = (len.min.as_seconds().round() as u32, len.max.as_seconds().round() as u32);
    let mut lines = String::new();
    for (i, s) in part.iter().enumerate() {
        lines.push_str(&format!("{} [{}] {}\n", first + i, clock(s.start.as_seconds()), s.text));
    }
    let end = part.last().map_or(0.0, |s| s.end.as_seconds());
    let system = "You are the editor of a successful social media channel. You find the moments in a long video that will make people stop scrolling and watch a short (Reels, TikTok, YouTube Shorts) to the end.".to_owned();
    let user = format!(
        "Here is the transcript of a video, one numbered sentence per line with its start time (minutes:seconds). The last sentence ends at {}.\n\n\
{lines}\n\
Pick up to {count} moments that would each work as a short on their own. A good moment:\n\
- starts with a line that grabs attention (a question, a surprising claim, a strong opinion, a number);\n\
- makes sense without the rest of the video and ends on a finished thought;\n\
- lasts between {min} and {max} seconds (start time of the sentence after the last one, minus start time of the first).\n\
Moments must not overlap. Best moment first.\n\n\
For each moment give: \"start\" and \"end\" (the numbers of its first and last sentence), a \"title\" of at most 7 words, a \"hook\" of at most 12 words to show on screen in the first seconds, and \"why\" in one short sentence. Write title, hook and why in {lang}, the language of the video.\n\
Answer with JSON only, in the form {{\"moments\":[{{\"start\":0,\"end\":0,\"title\":\"\",\"hook\":\"\",\"why\":\"\"}}]}}.",
        clock(end)
    );
    (system, user)
}

/// The same request in Qwen's chat format, with thinking turned off (it
/// isn't needed and would triple the wait).
pub fn prompt(part: &[Sentence], first: usize, language: &str, count: usize, len: ShortLength) -> String {
    let (system, user) = messages(part, first, language, count, len);
    format!("<|im_start|>system\n{system}<|im_end|>\n<|im_start|>user\n{user} /no_think<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n")
}

/// GBNF grammar for the answer: `{"moments":[{start,end,title,hook,why}…]}`
/// with at most `count` moments and short strings.
pub fn grammar(count: usize) -> String {
    let more = count.saturating_sub(1);
    format!(
        r#"root ::= "{{" ws "\"moments\":" ws "[" ws ( moment ( "," ws moment ){{0,{more}}} )? ws "]" ws "}}"
moment ::= "{{" ws "\"start\":" ws num "," ws "\"end\":" ws num "," ws "\"title\":" ws str "," ws "\"hook\":" ws str "," ws "\"why\":" ws str ws "}}"
num ::= [0-9]{{1,5}}
str ::= "\"" char{{1,160}} "\""
char ::= [^"\\\x00-\x1F] | "\\" ["\\/nt]
ws ::= [ \n]{{0,3}}
"#
    )
}

#[derive(Deserialize)]
struct Reply {
    moments: Vec<Pick>,
}

#[derive(Deserialize)]
struct Pick {
    start: usize,
    end: usize,
    #[serde(default)]
    title: String,
    #[serde(default)]
    hook: String,
    #[serde(default)]
    why: String,
}

fn tidy(text: &str, max_words: usize) -> String {
    let t = text.trim().trim_matches('"').trim();
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.len() <= max_words {
        t.to_owned()
    } else {
        format!("{}…", words[..max_words].join(" "))
    }
}

/// Reads the model's answer, keeping only moments that hold up against the
/// transcript: real sentence numbers, the right length (nudged by whole
/// sentences if it is a little off) and no overlaps. Best first.
pub fn parse_reply(text: &str, all: &[Sentence], len: ShortLength) -> Vec<Moment> {
    let json = match (text.find('{'), text.rfind('}')) {
        (Some(a), Some(b)) if b > a => &text[a..=b],
        _ => return Vec::new(),
    };
    let Ok(reply) = serde_json::from_str::<Reply>(json) else { return Vec::new() };
    let n = reply.moments.len().max(1) as f32;
    let mut out: Vec<(usize, usize, Moment)> = Vec::new();
    for (rank, p) in reply.moments.into_iter().enumerate() {
        let (a, mut b) = (p.start.min(p.end), p.start.max(p.end));
        if a >= all.len() {
            continue;
        }
        b = b.min(all.len() - 1);
        let dur = |a: usize, b: usize| all[b].end - all[a].start;
        while dur(a, b) > len.max && b > a {
            b -= 1;
        }
        while dur(a, b) < len.min && b + 1 < all.len() && dur(a, b + 1) <= len.max {
            b += 1;
        }
        let d = dur(a, b);
        if d > len.max || d.as_seconds() < len.min.as_seconds() * 0.75 {
            continue;
        }
        if out.iter().any(|&(x, y, _)| a <= y && x <= b) {
            continue;
        }
        let hook = if p.hook.trim().is_empty() { tidy(&all[a].text, 12) } else { tidy(&p.hook, 14) };
        let title = if p.title.trim().is_empty() { tidy(&all[a].text, 7) } else { tidy(&p.title, 9) };
        out.push((
            a,
            b,
            Moment {
                start: all[a].start,
                end: all[b].end,
                title,
                hook,
                why: tidy(&p.why, 30),
                // The model's own ranking, above anything the simple rules find.
                score: 1.0 - 0.4 * rank as f32 / n,
                by: PickedBy::Ai,
                sure: Sure::Medium,
                signals: Vec::new(),
            },
        ));
    }
    out.into_iter()
        .map(|(_, _, mut m)| {
            assess(&mut m, all, len);
            m
        })
        .collect()
}

/// Runs the language model through the `qassa-think` helper program.
pub struct Thinker {
    /// The helper program (processor only).
    pub helper: PathBuf,
    /// The model file.
    pub model: PathBuf,
    /// A helper built for graphics cards (Vulkan, Metal or CUDA). Tried first; if it fails
    /// to start or to run, the plain helper takes over for the rest.
    pub gpu: Option<PathBuf>,
    gpu_failed: Cell<bool>,
    device: RefCell<Option<String>>,
    /// The person's own AI service, used instead of the helper.
    remote: Option<crate::remote::Remote>,
}

impl Thinker {
    pub fn new(helper: PathBuf, model: PathBuf) -> Thinker {
        Thinker { helper, model, gpu: None, gpu_failed: Cell::new(false), device: RefCell::new(None), remote: None }
    }

    /// Asks the person's own AI service instead of the built-in model.
    pub fn remote(remote: crate::remote::Remote) -> Thinker {
        Thinker { remote: Some(remote), ..Thinker::new(PathBuf::new(), PathBuf::new()) }
    }

    pub fn with_gpu(mut self, gpu: Option<PathBuf>) -> Thinker {
        self.gpu = gpu;
        self
    }

    /// The graphics card the model ran on last, if any.
    pub fn device(&self) -> Option<String> {
        self.device.borrow().clone()
    }

    /// True once the graphics-card helper failed and the processor took over.
    pub fn gpu_failed(&self) -> bool {
        self.gpu_failed.get()
    }

    /// Up to `count` moments, best first. Long transcripts are read in
    /// parts. If the model finds fewer than asked, the simple rules fill in.
    /// `progress` gets 0..1 and returns false to cancel.
    pub fn find(
        &self,
        all: &[Sentence],
        language: &str,
        len: ShortLength,
        count: usize,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<Vec<Moment>, ThinkError> {
        let parts = split(all, CHUNK_WORDS);
        let words: usize = all.iter().map(|s| s.words).sum::<usize>().max(1);
        let mut found: Vec<Moment> = Vec::new();
        let mut done = 0usize;
        for (first, part) in parts {
            let part_words: usize = part.iter().map(|s| s.words).sum();
            // More moments from longer parts, at least two from each.
            let ask = ((count as f32 * part_words as f32 / words as f32).ceil() as usize + 1).clamp(2, count.max(2));
            let text = match &self.remote {
                Some(r) => {
                    if !progress(done as f32 / words as f32) {
                        return Err(ThinkError::Cancelled);
                    }
                    let (system, user) = messages(part, first, language, ask, len);
                    r.ask(&system, &user, 1500)?
                }
                None => {
                    self.run(&prompt(part, first, language, ask, len), &grammar(ask), &mut |p| progress((done as f32 + p * part_words as f32) / words as f32))?
                }
            };
            for m in parse_reply(&text, all, len) {
                if !found.iter().any(|f| m.start < f.end && f.start < m.end) {
                    found.push(m);
                }
            }
            done += part_words;
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        found.truncate(count);
        if found.len() < count {
            for mut m in quick_moments(all, len, count * 2) {
                if found.len() >= count {
                    break;
                }
                if !found.iter().any(|f| m.start < f.end && f.start < m.end) {
                    m.score *= 0.5;
                    found.push(m);
                }
            }
        }
        Ok(found)
    }

    /// Turns a chat request into editor steps (see [`crate::chat`]).
    pub fn plan(&self, request: &str, progress: &mut dyn FnMut(f32) -> bool) -> Result<crate::chat::Plan, ThinkError> {
        let text = match &self.remote {
            Some(r) => {
                let (system, user) = crate::chat::messages(request);
                r.ask(&system, &user, 600)?
            }
            None => self.run(&crate::chat::prompt(request), &crate::chat::grammar(), progress)?,
        };
        Ok(crate::chat::parse_plan(&text))
    }

    /// Debug mode: which parts of the video a described problem is in (see [`crate::diagnose`]).
    pub fn diagnose(&self, symptom: &str, progress: &mut dyn FnMut(f32) -> bool) -> Result<crate::diagnose::Topics, ThinkError> {
        let text = match &self.remote {
            Some(r) => {
                let (system, user) = crate::diagnose::messages(symptom);
                r.ask(&system, &user, 100)?
            }
            None => self.run_tokens(&crate::diagnose::prompt(symptom), &crate::diagnose::grammar(), 100, progress)?,
        };
        Ok(crate::diagnose::parse_topics(&text))
    }

    /// The person's own AI service, if this thinker uses one.
    pub(crate) fn service(&self) -> Option<&crate::remote::Remote> {
        self.remote.as_ref()
    }

    /// One request to the helper; returns the model's text.
    pub fn run(&self, prompt: &str, grammar: &str, progress: &mut dyn FnMut(f32) -> bool) -> Result<String, ThinkError> {
        self.run_tokens(prompt, grammar, 1200, progress)
    }

    /// [`Thinker::run`] with room for a longer answer.
    pub fn run_tokens(&self, prompt: &str, grammar: &str, max_tokens: u32, progress: &mut dyn FnMut(f32) -> bool) -> Result<String, ThinkError> {
        if let Some(gpu) = self.gpu.as_ref().filter(|_| !self.gpu_failed.get()) {
            match self.run_with(gpu, prompt, grammar, max_tokens, progress) {
                Err(ThinkError::Model(_)) => {
                    // No graphics driver, too little video memory, a driver
                    // crash: the processor can always do it, only slower.
                    self.gpu_failed.set(true);
                    *self.device.borrow_mut() = None;
                }
                other => return other,
            }
        }
        let helper = self.helper.clone();
        self.run_with(&helper, prompt, grammar, max_tokens, progress)
    }

    /// What a model that sees finds in product photos. `self.model` is the
    /// language part; `projector` its vision file. Graphics card first, like
    /// [`Thinker::run_tokens`].
    pub fn see(&self, projector: &Path, photos: &[PathBuf], arabic: bool, progress: &mut dyn FnMut(f32) -> bool) -> Result<crate::see::PhotoFacts, ThinkError> {
        if let Some(f) = crate::see::fake_see() {
            return Ok(f);
        }
        let extra = serde_json::json!({ "images": photos, "projector": projector });
        let prompt = crate::see::photo_prompt(photos.len(), arabic);
        let grammar = crate::see::photo_grammar();
        if let Some(gpu) = self.gpu.as_ref().filter(|_| !self.gpu_failed.get()) {
            match self.run_with_extra(gpu, &prompt, &grammar, 400, &extra, progress) {
                Err(ThinkError::Model(_)) => {
                    self.gpu_failed.set(true);
                    *self.device.borrow_mut() = None;
                }
                other => return other.map(|t| crate::see::parse_photo(&t)),
            }
        }
        let helper = self.helper.clone();
        self.run_with_extra(&helper, &prompt, &grammar, 400, &extra, progress).map(|t| crate::see::parse_photo(&t))
    }

    /// One request with no grammar and `extra` fields for the helper
    /// (sampling, `special`, `stop`: see `qassa-think`), graphics card first
    /// like [`Thinker::run_tokens`]. For models that write something other
    /// than JSON, such as a voice model's speech codes.
    pub fn run_raw(&self, prompt: &str, max_tokens: u32, extra: &serde_json::Value, progress: &mut dyn FnMut(f32) -> bool) -> Result<String, ThinkError> {
        let mut extra = extra.clone();
        if let Some(e) = extra.as_object_mut() {
            e.insert("grammar".into(), serde_json::Value::Null);
            e.entry("context").or_insert(serde_json::json!(4096));
        }
        if let Some(gpu) = self.gpu.as_ref().filter(|_| !self.gpu_failed.get()) {
            match self.run_with_extra(gpu, prompt, "", max_tokens, &extra, progress) {
                Err(ThinkError::Model(_)) => {
                    self.gpu_failed.set(true);
                    *self.device.borrow_mut() = None;
                }
                other => return other,
            }
        }
        let helper = self.helper.clone();
        self.run_with_extra(&helper, prompt, "", max_tokens, &extra, progress)
    }

    fn run_with(&self, helper: &Path, prompt: &str, grammar: &str, max_tokens: u32, progress: &mut dyn FnMut(f32) -> bool) -> Result<String, ThinkError> {
        self.run_with_extra(helper, prompt, grammar, max_tokens, &serde_json::json!({}), progress)
    }

    fn run_with_extra(
        &self,
        helper: &Path,
        prompt: &str,
        grammar: &str,
        max_tokens: u32,
        extra: &serde_json::Value,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<String, ThinkError> {
        let mut request = serde_json::json!({
            "model": self.model,
            "prompt": prompt,
            "grammar": grammar,
            "maxTokens": max_tokens,
            "context": 16384,
        });
        if let (Some(r), Some(e)) = (request.as_object_mut(), extra.as_object()) {
            r.extend(e.clone());
        }
        let mut child = Command::new(helper)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| ThinkError::Model(format!("could not start {}: {e}", helper.display())))?;
        {
            let mut stdin = child.stdin.take().expect("stdin is piped");
            stdin.write_all(request.to_string().as_bytes())?;
        }
        let stdout = child.stdout.take().expect("stdout is piped");
        let mut answer: Option<Result<String, ThinkError>> = None;
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            if let Some(d) = v.get("device") {
                *self.device.borrow_mut() = d.as_str().map(str::to_owned);
            } else if let Some(p) = v.get("progress").and_then(|p| p.as_f64()) {
                if !progress(p as f32) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ThinkError::Cancelled);
                }
            } else if let Some(t) = v.get("text").and_then(|t| t.as_str()) {
                answer = Some(Ok(t.to_owned()));
            } else if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
                answer = Some(Err(ThinkError::Model(e.to_owned())));
            }
        }
        let status = child.wait()?;
        match answer {
            Some(a) => a,
            None => Err(ThinkError::Model(format!("the helper stopped unexpectedly ({status})"))),
        }
    }
}

/// Splits sentences into parts of about `max_words` words, as (index of
/// the first sentence, sentences).
fn split(all: &[Sentence], max_words: usize) -> Vec<(usize, &[Sentence])> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut words = 0;
    for (i, s) in all.iter().enumerate() {
        if words > 0 && words + s.words > max_words {
            out.push((start, &all[start..i]));
            start = i;
            words = 0;
        }
        words += s.words;
    }
    if start < all.len() {
        out.push((start, &all[start..]));
    }
    out
}
