//! The post kit: what goes under a video when it is posted. Chapters
//! (YouTube reads "0:00 Title" lines from the description), a description
//! and a few hashtags, worked out from what was said.
//!
//! The simple rules answer at once: chapters are the story outline's parts,
//! the description is the opening plus the sentences that carry the most
//! repeated words, and hashtags are those words. The language model, when
//! there, writes better titles and a real summary; its chapter titles are
//! laid on the outline's times, so the times always match the video.

use crate::llm::{language_name, ThinkError, Thinker};
use crate::moments::Sentence;
use crate::outline::Part;
use qassa_timeline::Time;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub at: Time,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostKit {
    /// A title for the post.
    pub title: String,
    pub description: String,
    /// Empty when the video is too short for chapters (YouTube wants at
    /// least three, each 10 seconds or longer, the first at 0:00).
    pub chapters: Vec<Chapter>,
    /// Without the "#".
    pub hashtags: Vec<String>,
    /// "rules" or "ai".
    pub by: String,
}

impl PostKit {
    /// Everything as one text to paste under the video.
    pub fn full_text(&self) -> String {
        let mut out = self.description.trim().to_owned();
        if !self.chapters.is_empty() {
            out.push_str("\n\n");
            out.push_str(&self.chapter_lines());
        }
        if !self.hashtags.is_empty() {
            out.push_str("\n\n");
            out.push_str(&self.hashtag_line());
        }
        out
    }

    /// "0:00 Title" lines, the form YouTube turns into chapters.
    pub fn chapter_lines(&self) -> String {
        self.chapters.iter().map(|c| format!("{} {}", stamp(c.at), c.title)).collect::<Vec<_>>().join("\n")
    }

    pub fn hashtag_line(&self) -> String {
        self.hashtags.iter().map(|h| format!("#{h}")).collect::<Vec<_>>().join(" ")
    }
}

/// "0:00", "1:05", "1:02:03".
pub fn stamp(t: Time) -> String {
    let s = t.as_seconds().max(0.0).floor() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

const STOP_EN: &[&str] = &[
    "the", "a", "an", "and", "or", "but", "so", "to", "of", "in", "on", "at", "for", "with", "from", "by", "about", "as", "into", "is", "are", "was", "were",
    "be", "been", "being", "it", "its", "this", "that", "these", "those", "i", "you", "he", "she", "we", "they", "me", "my", "your", "our", "their", "him",
    "her", "them", "us", "do", "does", "did", "have", "has", "had", "will", "would", "can", "could", "should", "just", "really", "very", "not", "no", "yes",
    "if", "then", "than", "there", "here", "what", "which", "who", "when", "where", "why", "how", "all", "some", "any", "more", "most", "one", "two", "get",
    "got", "go", "going", "gonna", "like", "know", "think", "want", "okay", "ok", "um", "uh", "right", "also", "now", "out", "up", "down", "too", "much",
    "many", "way", "thing", "things", "lot", "let", "lets", "let's", "i'm", "it's", "that's", "don't", "you're", "we're", "they're", "can't", "today", "video",
    "guys", "people", "time", "make", "see", "say", "said", "well", "actually", "even",
];

const STOP_AR: &[&str] = &[
    "في",
    "من",
    "على",
    "الى",
    "إلى",
    "عن",
    "مع",
    "هذا",
    "هذه",
    "ذلك",
    "تلك",
    "هو",
    "هي",
    "هم",
    "انا",
    "أنا",
    "انت",
    "أنت",
    "نحن",
    "كان",
    "كانت",
    "يكون",
    "ان",
    "أن",
    "إن",
    "لا",
    "لم",
    "لن",
    "ما",
    "ماذا",
    "متى",
    "اين",
    "أين",
    "كيف",
    "لماذا",
    "هل",
    "او",
    "أو",
    "ثم",
    "لكن",
    "بس",
    "يعني",
    "كل",
    "بعض",
    "اي",
    "أي",
    "قد",
    "لقد",
    "عند",
    "الذي",
    "التي",
    "الذين",
    "و",
    "يا",
    "اللي",
    "هاد",
    "هذي",
    "شي",
    "شيء",
    "كمان",
    "ايضا",
    "أيضا",
    "جدا",
    "جداً",
    "اليوم",
    "فيديو",
    "الفيديو",
    "حاجة",
    "عشان",
    "علشان",
    "لان",
    "لأن",
    "مثل",
    "زي",
    "كذا",
    "هنا",
    "هناك",
    "ليش",
    "شو",
    "إيش",
    "ايش",
    "تمام",
    "طيب",
    "يلا",
    "خلاص",
    "وين",
    "فيه",
    "فيها",
    "منه",
    "منها",
    "له",
    "لها",
    "لهم",
    "بين",
    "حتى",
    "اذا",
    "إذا",
    "لو",
    "عشانك",
];

/// A word as counted: lower case, no punctuation. Arabic "والخبز",
/// "بالخبز" and "للخبز" all count as "الخبز".
fn token(w: &str) -> String {
    let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'').to_lowercase();
    let chars: Vec<char> = w.chars().collect();
    if chars.len() > 4 && ['و', 'ب', 'ف', 'ك'].contains(&chars[0]) && chars[1] == 'ا' && chars[2] == 'ل' {
        return chars[1..].iter().collect();
    }
    if chars.len() > 3 && chars[0] == 'ل' && chars[1] == 'ل' {
        return "ال".chars().chain(chars[2..].iter().copied()).collect();
    }
    w
}

fn is_stop(w: &str) -> bool {
    w.chars().count() < 3 || w.chars().all(|c| c.is_ascii_digit()) || STOP_EN.contains(&w) || STOP_AR.contains(&w)
}

/// The content words said most, most first (ties: first said first).
fn top_words(sentences: &[Sentence], n: usize) -> Vec<String> {
    let mut count: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut order = 0;
    for s in sentences {
        for w in s.text.split_whitespace().map(token) {
            if is_stop(&w) {
                continue;
            }
            order += 1;
            let e = count.entry(w).or_insert((0, order));
            e.0 += 1;
        }
    }
    let mut v: Vec<(String, usize, usize)> = count.into_iter().filter(|(_, (c, _))| *c >= 2).map(|(w, (c, o))| (w, c, o)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
    v.into_iter().take(n).map(|(w, _, _)| w).collect()
}

/// A hashtag from a word or phrase: letters and digits only, words joined
/// (CamelCase for Latin letters).
pub fn hashtag(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split(|c: char| c.is_whitespace() || c == '_' || c == '-')
        .map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect();
    let tag: String = words
        .iter()
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) if f.is_ascii_alphabetic() => f.to_uppercase().collect::<String>() + c.as_str(),
                Some(f) => f.to_string() + c.as_str(),
                None => String::new(),
            }
        })
        .collect();
    (tag.chars().count() >= 2 && tag.chars().count() <= 40).then_some(tag)
}

fn tidy_title(text: &str, max_words: usize) -> String {
    let t = text.trim().trim_matches('"').trim_end_matches(['.', ',', '،', ';', ':', '…']).trim();
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.len() <= max_words {
        t.to_owned()
    } else {
        format!("{}…", words[..max_words].join(" ").trim_end_matches([',', '،']))
    }
}

/// Chapters from the outline, when YouTube would accept them.
fn chapters_from(parts: &[Part]) -> Vec<Chapter> {
    let ok = parts.len() >= 3 && parts.iter().all(|p| (p.end - p.start).as_seconds() >= 10.0);
    if !ok {
        return Vec::new();
    }
    parts.iter().enumerate().map(|(i, p)| Chapter { at: if i == 0 { Time::ZERO } else { p.start }, title: tidy_title(&p.title, 7) }).collect()
}

/// The post kit by the simple rules. `hook` is the video's hook title, if any.
pub fn quick_kit(sentences: &[Sentence], parts: &[Part], hook: Option<&str>) -> PostKit {
    let words = top_words(sentences, 8);
    let first = sentences.first().map(|s| s.text.trim().to_owned()).unwrap_or_default();
    let title = hook.map(|h| tidy_title(h, 10)).filter(|h| !h.is_empty()).unwrap_or_else(|| tidy_title(&first, 9));
    // The opening, then the two sentences that carry the most repeated words.
    let mut scored: Vec<(usize, usize)> = sentences
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, s)| s.words >= 6)
        .map(|(i, s)| (i, s.text.split_whitespace().map(token).filter(|w| words.contains(w)).count()))
        .filter(|(_, n)| *n > 0)
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut picked: Vec<usize> = scored.into_iter().take(2).map(|(i, _)| i).collect();
    picked.sort();
    let mut description = first.clone();
    for i in picked {
        description.push(' ');
        description.push_str(sentences[i].text.trim());
    }
    PostKit {
        title,
        description: description.trim().to_owned(),
        chapters: chapters_from(parts),
        hashtags: words.iter().filter_map(|w| hashtag(w)).take(5).collect(),
        by: "rules".into(),
    }
}

/// The transcript as the model reads it, numbered parts and all, cut to
/// about `max_words` so it fits.
pub fn messages(sentences: &[Sentence], parts: &[Part], language: &str, max_words: usize) -> (String, String) {
    let lang = language_name(language);
    let system = format!(
        "You write the text that goes under a video when it is posted on YouTube, TikTok or Instagram, in {lang} (the video's language). \
         From the transcript write: a catchy title (at most 10 words), a description of 2 to 3 short sentences that makes people want to watch \
         (no hashtags, no emojis, no links), one short title for each numbered part (at most 6 words), and 5 hashtags without the # sign. \
         Use only what is said. Answer with JSON only: {{\"title\": \"...\", \"description\": \"...\", \"chapters\": [\"...\"], \"hashtags\": [\"...\"]}} \
         with exactly {} chapters.",
        parts.len()
    );
    let mut user = String::new();
    let mut used = 0;
    for (i, p) in parts.iter().enumerate() {
        user.push_str(&format!("Part {}:\n", i + 1));
        for s in sentences.iter().filter(|s| s.start >= p.start && s.start < p.end) {
            if used + s.words > max_words {
                break;
            }
            used += s.words;
            user.push_str(s.text.trim());
            user.push(' ');
        }
        user.push('\n');
    }
    (system, user)
}

pub fn prompt(sentences: &[Sentence], parts: &[Part], language: &str) -> String {
    let (system, user) = messages(sentences, parts, language, 2500);
    format!("<|im_start|>system\n{system}<|im_end|>\n<|im_start|>user\n{user} /no_think<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n")
}

/// GBNF: the four fields, exactly `parts` chapter titles and 3 to 6 hashtags.
pub fn grammar(parts: usize) -> String {
    let chapters = if parts == 0 { r#""[" ws "]""#.to_owned() } else { format!(r#""[" ws short ( "," ws short ){{{}}} ws "]""#, parts - 1) };
    format!(
        r#"root ::= "{{" ws "\"title\":" ws short "," ws "\"description\":" ws long "," ws "\"chapters\":" ws {chapters} "," ws "\"hashtags\":" ws "[" ws tag ( "," ws tag ){{2,5}} ws "]" ws "}}"
short ::= "\"" char{{1,90}} "\""
long ::= "\"" char{{1,600}} "\""
tag ::= "\"" [^"\\\x00-\x20#]{{2,30}} "\""
char ::= [^"\\\x00-\x1F] | "\\" ["\\/nt]
ws ::= [ \n]{{0,3}}
"#
    )
}

/// Reads the model's answer onto the rules' kit: its words, the outline's times.
pub fn parse_kit(text: &str, base: &PostKit, parts: &[Part]) -> Option<PostKit> {
    #[derive(Deserialize)]
    struct Reply {
        title: String,
        description: String,
        #[serde(default)]
        chapters: Vec<String>,
        #[serde(default)]
        hashtags: Vec<String>,
    }
    let json = match (text.find('{'), text.rfind('}')) {
        (Some(a), Some(b)) if b > a => &text[a..=b],
        _ => return None,
    };
    let r: Reply = serde_json::from_str(json).ok()?;
    if r.description.trim().is_empty() {
        return None;
    }
    let mut chapters = base.chapters.clone();
    if r.chapters.len() == parts.len() {
        for (c, t) in chapters.iter_mut().zip(&r.chapters) {
            if !t.trim().is_empty() {
                c.title = tidy_title(t, 8);
            }
        }
    }
    let hashtags: Vec<String> = r.hashtags.iter().filter_map(|h| hashtag(h.trim_start_matches('#'))).take(6).collect();
    Some(PostKit {
        title: if r.title.trim().is_empty() { base.title.clone() } else { tidy_title(&r.title, 12) },
        description: r.description.trim().to_owned(),
        chapters,
        hashtags: if hashtags.is_empty() { base.hashtags.clone() } else { hashtags },
        by: "ai".into(),
    })
}

impl Thinker {
    /// The post kit written by the language model (or the person's own AI
    /// service); the rules' kit when its answer can't be read.
    pub fn post_kit(
        &self,
        sentences: &[Sentence],
        parts: &[Part],
        language: &str,
        hook: Option<&str>,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<PostKit, ThinkError> {
        let base = quick_kit(sentences, parts, hook);
        let text = match self.service() {
            Some(r) => {
                let (system, user) = messages(sentences, parts, language, 6000);
                r.ask(&system, &user, 1500)?
            }
            None => self.run_tokens(&prompt(sentences, parts, language), &grammar(parts.len()), 1500, progress)?,
        };
        Ok(parse_kit(&text, &base, parts).unwrap_or(base))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sentence(text: &str, start: f64, end: f64) -> Sentence {
        Sentence {
            text: text.into(),
            start: Time::from_seconds(start),
            end: Time::from_seconds(end),
            words: text.split_whitespace().count(),
            spoken: Time::from_seconds(end - start),
        }
    }
    fn part(title: &str, start: f64, end: f64) -> Part {
        Part { start: Time::from_seconds(start), end: Time::from_seconds(end), title: title.into(), words: 10 }
    }

    fn talk() -> (Vec<Sentence>, Vec<Part>) {
        let s = vec![
            sentence("Today I will show you how to make sourdough bread at home.", 1.0, 5.0),
            sentence("Sourdough needs a starter, flour, water and salt, nothing else.", 6.0, 11.0),
            sentence("Feed the starter the night before so it is bubbly and strong.", 30.0, 35.0),
            sentence("Mix the flour and water first and let the dough rest an hour.", 60.0, 66.0),
            sentence("Bake the sourdough hot, with steam, for a crust that sings.", 95.0, 101.0),
        ];
        let p = vec![
            part("Today I will show you how…", 0.0, 28.0),
            part("Feed the starter the night before", 28.0, 58.0),
            part("Mix the flour and water first…", 58.0, 120.0),
        ];
        (s, p)
    }

    #[test]
    fn rules_make_chapters_a_description_and_hashtags() {
        let (s, p) = talk();
        let kit = quick_kit(&s, &p, Some("The easiest sourdough ever"));
        assert_eq!(kit.title, "The easiest sourdough ever");
        assert!(kit.description.starts_with("Today I will show you"));
        assert_eq!(kit.chapters.len(), 3);
        assert_eq!(kit.chapters[0].at, Time::ZERO);
        assert_eq!(kit.chapter_lines().lines().next(), Some("0:00 Today I will show you how"));
        assert_eq!(kit.hashtags.first().map(String::as_str), Some("Sourdough"));
        assert!(kit.hashtags.contains(&"Starter".to_owned()) && kit.hashtags.contains(&"Flour".to_owned()));
        let full = kit.full_text();
        assert!(full.contains("\n\n0:00 ") && full.ends_with(&kit.hashtag_line()));
    }

    #[test]
    fn short_videos_get_no_chapters() {
        let (s, p) = talk();
        assert!(quick_kit(&s, &p[..2], None).chapters.is_empty(), "YouTube needs three");
        let tiny = vec![part("a", 0.0, 5.0), part("b", 5.0, 30.0), part("c", 30.0, 60.0)];
        assert!(quick_kit(&s, &tiny, None).chapters.is_empty(), "each at least 10 s");
    }

    #[test]
    fn arabic_hashtags_and_stamps() {
        assert_eq!(hashtag("الخبز المنزلي"), Some("الخبزالمنزلي".into()));
        assert_eq!(hashtag("home baking"), Some("HomeBaking".into()));
        assert_eq!(hashtag("#"), None);
        assert_eq!(stamp(Time::from_seconds(65.4)), "1:05");
        assert_eq!(stamp(Time::from_seconds(3723.0)), "1:02:03");
        let s = vec![sentence("الخبز في البيت سهل جدا والخبز لذيذ", 0.0, 4.0), sentence("نحتاج طحين وماء والطحين الأبيض أفضل للخبز", 5.0, 9.0)];
        let kit = quick_kit(&s, &[], None);
        assert_eq!(kit.hashtags.first().map(String::as_str), Some("الخبز"));
    }

    #[test]
    fn the_model_writes_the_words_and_the_outline_keeps_the_times() {
        let (s, p) = talk();
        let base = quick_kit(&s, &p, None);
        let reply = r##"{"title":"Sourdough at home","description":"Real bread, four things, no stress.","chapters":["What you need","Wake the starter","Mix and bake"],"hashtags":["sourdough","#bread baking","x"]}"##;
        let kit = parse_kit(reply, &base, &p).unwrap();
        assert_eq!(kit.by, "ai");
        assert_eq!(kit.chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["What you need", "Wake the starter", "Mix and bake"]);
        assert_eq!(kit.chapters[1].at, p[1].start);
        assert_eq!(kit.hashtags, ["Sourdough", "BreadBaking"]);
        assert!(parse_kit("{}", &base, &p).is_none());
        assert!(grammar(3).contains("{2}"));
        let (system, user) = messages(&s, &p, "ar", 100);
        assert!(system.contains("Arabic") && system.contains("exactly 3 chapters"));
        assert!(user.starts_with("Part 1:\nToday"));
    }
}
