//! Reading product photos with a model that sees (Qwen3-VL): what the
//! product is and the words printed on it. Used by the ad maker; every fact
//! it gives is marked "from the photo" and is used only once the person
//! confirms it.

use serde::{Deserialize, Serialize};

/// What the model saw in the photos.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PhotoFacts {
    /// What the product is, in a few words ("a stainless steel water bottle").
    pub what: String,
    /// Words printed on the product or its pack, as written.
    pub words: String,
}

/// The request for `count` photos, in Qwen's chat format with thinking off.
/// Each photo is a `<__media__>` mark that the helper fills with the picture.
pub fn photo_prompt(count: usize, arabic: bool) -> String {
    let marks = "<__media__>\n".repeat(count.max(1));
    let lang = if arabic { "Arabic" } else { "English" };
    format!(
        "<|im_start|>user\n{marks}These are photos of one product someone wants to sell. Say only what you can see, never guess prices, results or claims.\n\
Answer with JSON only: {{\"what\":\"\",\"words\":\"\"}} where \"what\" is what the product is in at most 8 words, \
\"words\" is the text printed on the product or pack exactly as written (empty if none). Write what in {lang}. /no_think<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n"
    )
}

/// GBNF grammar for the answer, so it is always valid JSON with short fields.
pub fn photo_grammar() -> String {
    r#"root ::= "{" ws "\"what\":" ws str "," ws "\"words\":" ws str ws "}"
str ::= "\"" char{0,200} "\""
char ::= [^"\\\x00-\x1F] | "\\" ["\\/nt]
ws ::= [ \n]{0,3}
"#
    .to_owned()
}

/// Reads the model's answer; anything unreadable gives empty facts.
pub fn parse_photo(reply: &str) -> PhotoFacts {
    let json = reply.find('{').and_then(|a| reply.rfind('}').map(|b| &reply[a..=b])).unwrap_or("");
    let mut f: PhotoFacts = serde_json::from_str(json).unwrap_or_default();
    for s in [&mut f.what, &mut f.words] {
        *s = s.trim().to_owned();
    }
    f
}

/// `QASSA_FAKE_SEE=1` (tests): a fixed description instead of the model.
/// Debug builds only: the app people install always reads the photo.
pub fn fake_see() -> Option<PhotoFacts> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var_os("QASSA_FAKE_SEE").filter(|v| v == "1").map(|_| PhotoFacts { what: "a stainless steel water bottle".into(), words: "KEEP COLD 24H".into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_read_and_tidied() {
        // Older answers with more fields still read.
        let f = parse_photo("ok {\"what\":\" a bottle \",\"words\":\"KEEP COLD\",\"colours\":\"blue\",\"setting\":\"table\"} done");
        assert_eq!(f.what, "a bottle");
        assert_eq!(f.words, "KEEP COLD");
        assert_eq!(parse_photo("nonsense"), PhotoFacts::default());
    }

    #[test]
    fn one_mark_per_photo() {
        assert_eq!(photo_prompt(3, false).matches("<__media__>").count(), 3);
        assert!(photo_prompt(1, true).contains("Arabic"));
        assert!(photo_grammar().starts_with("root ::="));
        assert!(!photo_prompt(1, false).contains("colours") && !photo_grammar().contains("colours"));
    }
}
