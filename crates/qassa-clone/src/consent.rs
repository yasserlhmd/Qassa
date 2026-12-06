//! Consent before a voice is copied: the person reads a sentence that says
//! what will happen, ending with a random code shown on screen. The speech
//! model must hear the code (and most of the sentence) in their reading,
//! so a recording made earlier, or someone else's file, can't pass.

use qassa_speech::align::{closeness, normalize};

/// How many digits the code has.
pub const CODE_DIGITS: usize = 4;

/// Of the sentence's words (the code aside), at least this share must be heard.
pub const SENTENCE_SHARE: f32 = 0.5;

/// A code of [`CODE_DIGITS`] digits from `seed` (pass something that changes
/// every time, such as the clock in nanoseconds). Never four of one digit,
/// and never a run like 1234, so it can't be guessed or read by habit.
pub fn new_code(seed: u64) -> String {
    let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
    loop {
        // splitmix64
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let code = format!("{:04}", z % 10_000);
        let d: Vec<u8> = code.bytes().collect();
        let same = d.iter().all(|c| *c == d[0]);
        let run = d.windows(2).all(|w| w[1] == w[0] + 1) || d.windows(2).all(|w| w[0] == w[1] + 1);
        if !same && !run {
            return code;
        }
    }
}

/// The code with spaces, as it is shown and read: "4 7 1 9".
pub fn spaced(code: &str) -> String {
    code.chars().map(String::from).collect::<Vec<_>>().join(" ")
}

/// The sentence to read. `speaker` is the person whose voice it is; `owner`
/// is set when it is someone else's voice for the app's owner to use.
pub fn sentence(lang: &str, speaker: &str, owner: Option<&str>, code: &str) -> String {
    let speaker = speaker.trim();
    let code = spaced(code);
    match (lang, owner.map(str::trim).filter(|o| !o.is_empty())) {
        ("ar", None) => format!("أنا {speaker}، وأوافق أن يصنع قصّة نسخة من صوتي على هذا الجهاز. رمزي هو {code}."),
        ("ar", Some(o)) => format!("أنا {speaker}، وأوافق أن يستخدم {o} نسخة من صوتي في قصّة. رمزي هو {code}."),
        (_, None) => format!("I am {speaker}, and I agree that Qassa makes a copy of my voice on this computer. My code is {code}."),
        (_, Some(o)) => format!("I am {speaker}, and I agree that {o} may use a copy of my voice in Qassa. My code is {code}."),
    }
}

/// The digit a spoken number word stands for, in English or Arabic (with
/// the spellings people and Whisper use), if it is one.
fn digit_word(word: &str) -> Option<char> {
    let w = normalize(word);
    let en = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    if let Some(i) = en.iter().position(|d| *d == w) {
        return Some(char::from(b'0' + i as u8));
    }
    if w == "oh" {
        return Some('0');
    }
    // Folded as normalize folds them: ta marbuta as ha, hamzas on alef bare.
    let ar: [&[&str]; 10] = [
        &["صفر"],
        &["واحد", "واحده", "وحده"],
        &["اثنين", "اثنان", "ثنين", "اتنين", "اثنتين"],
        &["ثلاثه", "ثلاث", "ثلاثة", "تلاته", "تلاتة"],
        &["اربعه", "اربع"],
        &["خمسه", "خمس"],
        &["سته", "ست"],
        &["سبعه", "سبع"],
        &["ثمانيه", "ثمان", "ثمنيه", "تمانيه", "ثماني"],
        &["تسعه", "تسع"],
    ];
    let find = |w: &str| ar.iter().position(|forms| forms.contains(&w)).map(|i| char::from(b'0' + i as u8));
    // "and four" is one word in Arabic: وأربعة.
    find(&w).or_else(|| w.strip_prefix('و').filter(|r| r.chars().count() >= 3).and_then(find))
}

/// Every digit heard in `text`, in order: written digits (Western or
/// Arabic-Indic) and number words, so "4, 7, 1, 9", "4719", "four seven one
/// nine" and "أربعة سبعة واحد تسعة" all give "4719".
pub fn digits_heard(text: &str) -> String {
    let mut out = String::new();
    for raw in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '،' | '-' | '؟' | '?' | '!' | ':' | ';')) {
        if raw.is_empty() {
            continue;
        }
        let folded = normalize(raw);
        if !folded.is_empty() && folded.chars().all(|c| c.is_ascii_digit()) {
            out.push_str(&folded);
        } else if let Some(d) = digit_word(raw) {
            out.push(d);
        }
    }
    out
}

/// What a consent agrees to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// A copy of the speaker's voice.
    Voice,
    /// The speaker's lips moved in videos.
    Lips,
}

/// The words a consent must be heard to contain, whatever else was missed:
/// the speaker's name, the name of who may use it (when that is someone
/// else), and the words that say what they agree to. Each entry is a group
/// of ways to say one thing (any one heard is enough); a name of several
/// words needs all of them.
pub fn must_hear(lang: &str, speaker: &str, owner: Option<&str>, what: Use) -> Vec<Vec<String>> {
    let words = |ws: &[&str]| ws.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let mut out = vec![vec![speaker.trim().to_owned()]];
    if let Some(o) = owner.map(str::trim).filter(|o| !o.is_empty()) {
        out.push(vec![o.to_owned()]);
    }
    // The spellings Whisper writes as well as the sentence's own.
    let keys: &[&[&str]] = match (lang, what) {
        ("ar", Use::Voice) => &[&["أوافق", "موافق"], &["صوتي", "صوت"], &["نسخة", "نسخه"]],
        ("ar", Use::Lips) => &[&["أوافق", "موافق"], &["شفايفي", "شفايف", "شفاهي", "شفتي", "شفاه"], &["يحرّك", "يحرك", "تحريك"]],
        (_, Use::Voice) => &[&["agree", "agreed"], &["voice"], &["copy"]],
        (_, Use::Lips) => &[&["agree", "agreed"], &["lips", "lip"], &["move", "moves"]],
    };
    out.extend(keys.iter().map(|k| words(k)));
    out
}

/// What the check found.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    /// The code was heard, in order.
    pub code: bool,
    /// Share of the sentence's words (the code aside) that were heard, 0..1.
    pub share: f32,
    /// Of the words that must be heard, the first of each group missed.
    pub missing: Vec<String>,
}

impl Heard {
    pub fn ok(&self) -> bool {
        self.code && self.share >= SENTENCE_SHARE && self.missing.is_empty()
    }
}

/// Checks a reading of `sentence` (with `code`) as heard by the speech
/// model: the code, most of the sentence, and every group in `must`
/// ([`must_hear`]).
pub fn check(heard: &str, sentence: &str, code: &str, must: &[Vec<String>]) -> Heard {
    let code_ok = digits_heard(heard).contains(code);
    let said: Vec<String> = heard.split_whitespace().map(normalize).filter(|w| !w.is_empty()).collect();
    let was_said = |w: &str| said.iter().any(|s| closeness(s, w) >= 70);
    let wanted: Vec<String> = sentence.split_whitespace().map(normalize).filter(|w| !w.is_empty() && !w.chars().all(|c| c.is_ascii_digit())).collect();
    let found = wanted.iter().filter(|w| was_said(w)).count();
    let missing = must
        .iter()
        .filter(|group| {
            !group.iter().any(|alt| {
                let parts: Vec<String> = alt.split_whitespace().map(normalize).filter(|w| !w.is_empty()).collect();
                !parts.is_empty() && parts.iter().all(|p| was_said(p))
            })
        })
        .filter_map(|group| group.first().cloned())
        .collect();
    Heard { code: code_ok, share: if wanted.is_empty() { 0.0 } else { found as f32 / wanted.len() as f32 }, missing }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_change_and_are_never_easy() {
        let codes: Vec<String> = (0..500).map(new_code).collect();
        assert!(codes.iter().all(|c| c.len() == 4 && c.chars().all(|d| d.is_ascii_digit())));
        assert!(!codes.iter().any(|c| c == "1111" || c == "1234" || c == "4321" || c == "0000"));
        let mut distinct = codes.clone();
        distinct.sort();
        distinct.dedup();
        assert!(distinct.len() > 400, "{}", distinct.len());
        assert_eq!(spaced("4719"), "4 7 1 9");
    }

    #[test]
    fn the_sentence_says_whose_voice_and_who_may_use_it() {
        let own = sentence("en", "Yaser", None, "4719");
        assert!(own.starts_with("I am Yaser,") && own.ends_with("4 7 1 9."));
        let other = sentence("en", "Mona", Some("Yaser"), "4719");
        assert!(other.contains("Mona") && other.contains("Yaser may use"));
        let ar = sentence("ar", "منى", Some("ياسر"), "4719");
        assert!(ar.contains("منى") && ar.contains("يستخدم ياسر") && ar.contains("4 7 1 9"));
        assert!(sentence("ar", "ياسر", Some("  "), "1").contains("يصنع قصّة"), "a blank owner is your own voice");
    }

    #[test]
    fn digits_are_heard_however_they_are_written() {
        assert_eq!(digits_heard("My code is 4, 7, 1, 9."), "4719");
        assert_eq!(digits_heard("my code is 4719"), "4719");
        assert_eq!(digits_heard("My code is four seven one nine"), "4719");
        assert_eq!(digits_heard("code oh two"), "02");
        assert_eq!(digits_heard("رمزي هو ٤٧١٩"), "4719");
        assert_eq!(digits_heard("رمزي هو أربعة سبعة واحد تسعة"), "4719");
        assert_eq!(digits_heard("رمزي أربعه، سبعة، وواحد وتسعة"), "4719");
        assert_eq!(digits_heard("ثلاث ثمانية صفر اثنين"), "3802");
        assert_eq!(digits_heard("وحدة"), "1");
        // Words that only start like a number are not numbers.
        assert_eq!(digits_heard("one's voice, sevens, وردة"), "");
    }

    #[test]
    fn the_code_and_most_of_the_sentence_must_be_heard() {
        let s = sentence("en", "Yaser", None, "4719");
        let must = must_hear("en", "Yaser", None, Use::Voice);
        assert!(check("I am Yasser and I agree that Qassa makes a copy of my voice on this computer my code is 4 7 1 9", &s, "4719", &must).ok());
        // Wrong code: refused.
        let wrong = check("I am Yaser and I agree that Qassa makes a copy of my voice on this computer my code is 4 7 1 8", &s, "4719", &must);
        assert!(!wrong.code && !wrong.ok());
        // Only the code, not the sentence: refused.
        let bare = check("4 7 1 9", &s, "4719", &must);
        assert!(bare.code && !bare.ok() && bare.share < 0.2);
        // Arabic, heard without tashkeel and with other alef forms.
        let ar = sentence("ar", "ياسر", None, "3802");
        let must_ar = must_hear("ar", "ياسر", None, Use::Voice);
        assert!(check("انا ياسر واوافق ان يصنع قصة نسخة من صوتي على هذا الجهاز رمزي هو ثلاثة ثمانية صفر اثنين", &ar, "3802", &must_ar).ok());
        assert!(!check("", &ar, "3802", &must_ar).ok());
    }

    #[test]
    fn another_persons_consent_must_name_both_people_and_what_they_agree_to() {
        let s = sentence("en", "Mona", Some("Yaser"), "4719");
        let must = must_hear("en", "Mona", Some("Yaser"), Use::Voice);
        let full = "I am Mona and I agree that Yaser may use a copy of my voice in Qassa my code is 4 7 1 9";
        assert!(check(full, &s, "4719", &must).ok());
        // Most of the words and the code, but not who may use it: refused.
        let no_owner = check("I am Mona and I agree that may use a copy of my voice in Qassa my code is 4 7 1 9", &s, "4719", &must);
        assert!(no_owner.code && no_owner.share >= SENTENCE_SHARE && !no_owner.ok());
        assert_eq!(no_owner.missing, vec!["Yaser"]);
        // Without saying they agree: refused.
        let no_agree = check("I am Mona and that Yaser may use a copy of my voice in Qassa my code is 4 7 1 9", &s, "4719", &must);
        assert_eq!(no_agree.missing, vec!["agree"]);
        // Without their own name: refused.
        assert!(!check("I am and I agree that Yaser may use a copy of my voice in Qassa my code is 4 7 1 9", &s, "4719", &must).ok());
        // A name of two words needs both.
        let two = must_hear("en", "Abu Bakr", None, Use::Voice);
        let s2 = sentence("en", "Abu Bakr", None, "4719");
        assert!(!check("I am Abu and I agree that Qassa makes a copy of my voice on this computer my code is 4 7 1 9", &s2, "4719", &two).ok());
        assert!(check("I am Abu Bakr and I agree that Qassa makes a copy of my voice on this computer my code is 4 7 1 9", &s2, "4719", &two).ok());
        // Arabic lips, with the spelling Whisper may write.
        let lips = must_hear("ar", "سارة", Some("ياسر"), Use::Lips);
        assert!(lips.iter().any(|g| g.contains(&"شفاهي".to_owned())));
        assert_eq!(lips[1], vec!["ياسر"]);
    }
}
