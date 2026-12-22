//! The points of a video, suggested from its subject alone: "3 tips for
//! better sleep" becomes three short tips. Only a language model can do
//! this; without one the person is asked for their points instead. The
//! person always reads the script before the video is made.

use crate::llm::{ThinkError, Thinker};
use serde::Deserialize;

/// The most points a script takes.
pub const MOST: usize = 5;

/// How many points a subject asks for: the number in it, else three.
pub fn wanted(topic: &str) -> usize {
    let digits: String = topic
        .chars()
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            c => c,
        })
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    match digits.parse::<usize>() {
        Ok(n) if (2..=MOST).contains(&n) => n,
        _ => 3,
    }
}

/// The system and user messages for a language model.
pub fn messages(topic: &str, arabic: bool) -> (String, String) {
    let lang = if arabic { "simple Arabic" } else { "simple English" };
    let system = format!(
        "You help a video creator plan a short video. Give the points to say, in {lang}.\n\
         Each point is one short spoken sentence of at most 14 words: concrete, useful and true.\n\
         Only widely known facts. No numbers, names, prices, statistics or medical promises you are not certain of.\n\
         No greetings, no hashtags, no emoji, no numbering.\n\
         Answer with JSON only: {{\"points\": [\"...\"]}}."
    );
    (system, format!("Subject: {topic}\nNumber of points: {}", wanted(topic)))
}

fn prompt(topic: &str, arabic: bool) -> String {
    let (system, user) = messages(topic, arabic);
    format!("<|im_start|>system\n{system}<|im_end|>\n<|im_start|>user\n{user} /no_think<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n")
}

fn grammar() -> String {
    "root ::= \"{\" ws \"\\\"points\\\"\" ws \":\" ws \"[\" ws str (ws \",\" ws str)* ws \"]\" ws \"}\"\n\
     str ::= \"\\\"\" ([^\"\\\\\\n] | \"\\\\\" [\"\\\\/nt])* \"\\\"\"\n\
     ws ::= [ \\t\\n]*\n"
        .into()
}

/// The points in a model's answer: short lines, no numbering, none twice.
pub fn parse_points(reply: &str, topic: &str) -> Vec<String> {
    #[derive(Deserialize)]
    struct Raw {
        points: Vec<String>,
    }
    let (Some(a), Some(b)) = (reply.find('{'), reply.rfind('}')) else { return Vec::new() };
    let Some(raw) = reply.get(a..=b).and_then(|t| serde_json::from_str::<Raw>(t).ok()) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for p in raw.points {
        let p = p.trim().trim_start_matches(|c: char| c.is_numeric() || matches!(c, '-' | '•' | '*' | '.' | ')' | ' ')).trim_end_matches(['.', '،', ',']);
        // A placeholder or a whole paragraph is no point.
        if p.is_empty() || p.contains(['[', '\n']) || p.split_whitespace().count() > 24 || out.iter().any(|o| o == p) {
            continue;
        }
        out.push(p.to_owned());
    }
    out.truncate(wanted(topic));
    out
}

impl Thinker {
    /// Points for a video about `topic`. `progress` returns false to stop.
    pub fn points(&self, topic: &str, arabic: bool, progress: &mut dyn FnMut(f32) -> bool) -> Result<Vec<String>, ThinkError> {
        let text = match self.service() {
            Some(r) => {
                let (system, user) = messages(topic, arabic);
                r.ask(&system, &user, 400)?
            }
            None => self.run_tokens(&prompt(topic, arabic), &grammar(), 400, progress)?,
        };
        Ok(parse_points(&text, topic))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subject_says_how_many() {
        assert_eq!(wanted("3 tips for better sleep"), 3);
        assert_eq!(wanted("٤ نصائح لنوم أفضل"), 4);
        assert_eq!(wanted("coffee"), 3);
        assert_eq!(wanted("100 ways to save"), 3);
    }

    #[test]
    fn a_reply_becomes_clean_points() {
        let reply = r#"Sure! {"points": ["1. Go to bed at the same time.", "Keep the room dark", "Keep the room dark", "[your point]", "Stop screens early"]}"#;
        assert_eq!(parse_points(reply, "3 tips"), ["Go to bed at the same time", "Keep the room dark", "Stop screens early"]);
        assert!(parse_points("no", "x").is_empty());
        assert!(messages("النوم", true).0.contains("Arabic"));
    }
}
