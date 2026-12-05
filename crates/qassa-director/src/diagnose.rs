//! Debug mode of "Ask Qassa": someone describes what is wrong ("the music
//! drowns my voice", "الترجمة ما تطلع") and Qassa decides which parts of the
//! video to investigate. Word rules answer at once in English and Arabic;
//! when they cannot place the problem, a language model (the built-in one or
//! the person's own service) may only answer with the same topic names.
//! The investigation itself runs in the app, on the project, and never
//! leaves the device: only the person's description is ever sent.

use serde::{Deserialize, Serialize};

/// Parts of a video a problem can be in, with words people use for them
/// (folded the same way as [`crate::chat`]) and a line for the model.
pub const TOPICS: &[(&str, &[&str], &str)] = &[
    (
        "sound",
        &[
            "sound",
            "audio",
            "voice",
            "loud",
            "quiet",
            "hear",
            "noise",
            "music",
            "volume",
            "echo",
            "mute",
            "silent",
            "صوت",
            "الصوت",
            "عالي",
            "واطي",
            "منخفض",
            "اسمع",
            "ضوضاء",
            "موسيق",
            "صدي",
            "مكتوم",
            "ما يطلع صوت",
        ],
        "sound, voice, music, volume, noise",
    ),
    (
        "captions",
        &["caption", "subtitle", "words on screen", "ترجم", "كابشن", "سبتايتل", "الكلام على الشاشه", "النص على"],
        "captions or subtitles: missing, wrong, off, out of sync",
    ),
    (
        "picture",
        &[
            "black",
            "dark",
            "colour",
            "color",
            "blurry",
            "picture",
            "image",
            "frame",
            "flicker",
            "background",
            "shaky",
            "اسود",
            "مظلم",
            "غامق",
            "لون",
            "الوان",
            "صوره",
            "مشوش",
            "ضباب",
            "خلفيه",
            "يهتز",
            "رمش",
        ],
        "the picture: black moments, dark, colours, blur, flicker",
    ),
    (
        "size",
        &[
            "cut off",
            "cropped",
            "bars",
            "vertical",
            "horizontal",
            "aspect",
            "size",
            "fit",
            "stretched",
            "tiktok",
            "reel",
            "مقصوص",
            "مقطوع",
            "حواف",
            "اطار",
            "طولي",
            "عرضي",
            "مقاس",
            "حجم",
            "ممطوط",
        ],
        "size and framing: black bars, cropped, wrong shape for the platform",
    ),
    (
        "timing",
        &[
            "slow",
            "fast",
            "jump",
            "skip",
            "pause",
            "long",
            "boring",
            "sync",
            "late",
            "early",
            "speed",
            "بطيء",
            "بطي",
            "سريع",
            "يقفز",
            "سكت",
            "طويل",
            "ممل",
            "متاخر",
            "متقدم",
            "سرعه",
        ],
        "timing and pace: too long, jumps, pauses, speed, out of sync",
    ),
    (
        "files",
        &["missing", "offline", "can't find", "not found", "red clip", "مفقود", "ناقص", "ما يلقى", "اختفى", "اختفي", "غير موجود"],
        "missing or moved files",
    ),
    (
        "export",
        &["export", "upload", "post", "instagram", "youtube", "file size", "render", "صدر", "تصدير", "رفع", "نشر", "انستقرام", "يوتيوب", "حجم الملف"],
        "exporting and posting: file, length or size limits for a platform",
    ),
];

/// Which parts of the video to look at, and who decided.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Topics {
    pub topics: Vec<String>,
    /// "rules", "ai", or "all" when nothing matched and everything is checked.
    pub by: String,
}

pub fn is_topic(name: &str) -> bool {
    TOPICS.iter().any(|(t, _, _)| *t == name)
}

fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{064B}'..='\u{065F}').contains(c) && *c != '\u{0640}')
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            c => c,
        })
        .collect()
}

/// What the word rules make of a description.
pub fn rules_topics(text: &str) -> Topics {
    let t = fold(text);
    let topics: Vec<String> = TOPICS.iter().filter(|(_, words, _)| words.iter().any(|w| t.contains(w))).map(|(name, _, _)| (*name).to_owned()).collect();
    Topics { topics, by: "rules".into() }
}

/// Every topic: what a broad check looks at when the description says too little.
pub fn all_topics() -> Topics {
    Topics { topics: TOPICS.iter().map(|(t, _, _)| (*t).to_owned()).collect(), by: "all".into() }
}

/// The system and user messages for a language model.
pub fn messages(symptom: &str) -> (String, String) {
    let mut list = String::new();
    for (name, _, what) in TOPICS {
        list.push_str(&format!("- {name}: {what}\n"));
    }
    let system = format!(
        "A video creator describes a problem with their video in the Qassa editor, in Arabic or English.\n\
         Choose which parts of the video to investigate, most likely first, from:\n{list}\
         Answer with JSON only: {{\"topics\": [\"name\"]}}. Use only these names; at most three."
    );
    (system, format!("Problem: {symptom}"))
}

/// The same request in the built-in model's chat format.
pub fn prompt(symptom: &str) -> String {
    let (system, user) = messages(symptom);
    format!("<|im_start|>system\n{system}<|im_end|>\n<|im_start|>user\n{user} /no_think<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n")
}

/// A grammar that only lets the model name our topics.
pub fn grammar() -> String {
    let names: Vec<String> = TOPICS.iter().map(|(t, _, _)| format!("\"\\\"{t}\\\"\"")).collect();
    format!(
        "root ::= \"{{\" ws \"\\\"topics\\\"\" ws \":\" ws \"[\" ws topic (ws \",\" ws topic)? (ws \",\" ws topic)? ws \"]\" ws \"}}\"\n\
         topic ::= {}\n\
         ws ::= [ \\t\\n]*\n",
        names.join(" | ")
    )
}

/// Reads a model's answer, keeping only known topics.
pub fn parse_topics(reply: &str) -> Topics {
    let text = reply.trim();
    let start = text.find('{').unwrap_or(0);
    let end = text.rfind('}').map(|e| e + 1).unwrap_or(text.len());
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        topics: Vec<String>,
    }
    let raw: Raw = serde_json::from_str(text.get(start..end).unwrap_or("")).unwrap_or(Raw { topics: vec![] });
    let mut topics: Vec<String> = Vec::new();
    for t in raw.topics.into_iter().filter(|t| is_topic(t)) {
        if !topics.contains(&t) {
            topics.push(t);
        }
    }
    topics.truncate(3);
    Topics { topics, by: "ai".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_arabic_descriptions() {
        assert_eq!(rules_topics("The music is too loud, I can't hear my voice").topics, ["sound"]);
        assert_eq!(rules_topics("captions don't show up").topics, ["captions"]);
        assert_eq!(rules_topics("الترجمة ما تطلع").topics, ["captions"]);
        assert_eq!(rules_topics("الصوت واطي في النهاية").topics, ["sound"]);
        assert_eq!(rules_topics("there are black bars on TikTok").topics, ["picture", "size"]);
        assert!(rules_topics("it feels off").topics.is_empty());
    }

    #[test]
    fn model_answers_are_checked() {
        let t = parse_topics("{\"topics\": [\"sound\", \"hack\", \"sound\", \"timing\"]}");
        assert_eq!(t.topics, ["sound", "timing"]);
        assert_eq!(t.by, "ai");
        assert!(parse_topics("no idea").topics.is_empty());
        assert!(grammar().contains("\\\"captions\\\""));
        assert_eq!(all_topics().topics.len(), TOPICS.len());
    }
}
