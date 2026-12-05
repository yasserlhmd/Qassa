//! Arabic on screen: Latin punctuation in Arabic words (",", "?", ";"
//! instead of "،", "؟", "؛"), a space before a mark, and lines that would be
//! laid out left to right because they begin with a Latin word.

/// The right-to-left mark: invisible, it makes a line start right to left.
pub const RLM: char = '\u{200F}';

pub fn is_arabic(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{08A0}'..='\u{08FF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
        && !matches!(c, '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}' | '\u{060C}' | '\u{061B}' | '\u{061F}')
}

pub fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '\u{00C0}'..='\u{024F}')
}

/// Mostly Arabic letters (and some at all).
pub fn mostly_arabic(text: &str) -> bool {
    let ar = text.chars().filter(|c| is_arabic(*c)).count();
    let la = text.chars().filter(|c| is_latin(*c)).count();
    ar > 0 && ar >= la
}

/// The first letter that sets a direction: Some(true) for right to left.
/// A right-to-left mark counts as right to left.
fn first_strong_rtl(text: &str) -> Option<bool> {
    text.chars().find_map(|c| match c {
        RLM => Some(true),
        '\u{200E}' => Some(false),
        c if is_arabic(c) => Some(true),
        c if is_latin(c) => Some(false),
        _ => None,
    })
}

/// Arabic punctuation in place of Latin, inside Arabic text. A mark between
/// two Latin letters or digits ("1,000", "Qassa?App") is left alone, as is
/// text that is not mostly Arabic. `context_arabic` says the text belongs
/// to Arabic (a single caption word such as "?" in an Arabic transcript).
pub fn fix_punctuation(text: &str, context_arabic: bool) -> String {
    if !(context_arabic || mostly_arabic(text)) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let latinish = |c: char| is_latin(c) || c.is_ascii_digit();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    for (i, &c) in chars.iter().enumerate() {
        let arabic_mark = match c {
            ',' => Some('،'),
            '?' => Some('؟'),
            ';' => Some('؛'),
            _ => None,
        };
        let Some(m) = arabic_mark else {
            out.push(c);
            continue;
        };
        let prev = chars[..i].iter().rev().find(|c| !c.is_whitespace()).copied();
        let next = chars[i + 1..].iter().find(|c| !c.is_whitespace()).copied();
        let between_latin = prev.is_some_and(latinish) && next.is_none_or(latinish) && !prev.is_some_and(is_arabic);
        let in_number = c == ',' && prev.is_some_and(|p| p.is_ascii_digit()) && next.is_some_and(|n| n.is_ascii_digit());
        out.push(if between_latin || in_number { c } else { m });
    }
    // No space before a mark ("كيف ؟" → "كيف؟").
    let mut tidy: Vec<char> = Vec::with_capacity(out.len());
    for c in out {
        if matches!(c, '،' | '؟' | '؛' | '!' | '.' | ':') {
            while tidy.last().is_some_and(|l| *l == ' ') && tidy.len() > 1 && !tidy[tidy.len() - 2].is_whitespace() {
                tidy.pop();
            }
        }
        tidy.push(c);
    }
    tidy.into_iter().collect()
}

/// Arabic text that would start left to right (its first letter is Latin),
/// so its words and marks land in the wrong order.
pub fn wrong_direction(text: &str) -> bool {
    mostly_arabic(text) && first_strong_rtl(text) == Some(false)
}

/// The first letter is Latin (no right-to-left mark before it).
pub fn starts_latin(text: &str) -> bool {
    first_strong_rtl(text) == Some(false)
}

/// The text set to start right to left.
pub fn fix_direction(text: &str) -> String {
    if wrong_direction(text) {
        format!("{RLM}{text}")
    } else {
        text.to_string()
    }
}

/// Both fixes, punctuation first.
pub fn fix_text(text: &str, context_arabic: bool) -> String {
    fix_direction(&fix_punctuation(text, context_arabic))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_marks_become_arabic_in_arabic_text() {
        assert_eq!(fix_punctuation("هل جربت هذا?", false), "هل جربت هذا؟");
        assert_eq!(fix_punctuation("أولاً, ثانياً; ثالثاً", false), "أولاً، ثانياً؛ ثالثاً");
        assert_eq!(fix_punctuation("كيف ؟", false), "كيف؟");
        assert_eq!(fix_punctuation("وصلنا !", false), "وصلنا!");
        // Numbers and Latin words inside keep their own marks.
        assert_eq!(fix_punctuation("السعر 1,500 ريال, فقط", false), "السعر 1,500 ريال، فقط");
        assert_eq!(fix_punctuation("جرب Qassa?App الآن", false), "جرب Qassa?App الآن");
        // A Latin word then an Arabic one: the mark sits in Arabic.
        assert_eq!(fix_punctuation("هل تعرف TikTok? جرب", false), "هل تعرف TikTok؟ جرب");
        // English is left alone.
        assert_eq!(fix_punctuation("Ready, set? Go;", false), "Ready, set? Go;");
        // A lone caption word in an Arabic transcript.
        assert_eq!(fix_punctuation("?", true), "؟");
        assert_eq!(fix_punctuation("صح?", true), "صح؟");
        // Already right: unchanged.
        let ok = "هل جربت هذا؟ نعم، جربته.";
        assert_eq!(fix_punctuation(ok, false), ok);
    }

    #[test]
    fn arabic_lines_that_start_with_a_latin_word() {
        assert!(wrong_direction("iPhone جديد وصل اليوم"));
        assert!(!wrong_direction("وصل iPhone جديد اليوم"));
        assert!(!wrong_direction("3 نصائح للتصوير"));
        assert!(!wrong_direction("New iPhone today"));
        let fixed = fix_direction("iPhone جديد وصل اليوم");
        assert!(fixed.starts_with(RLM));
        assert!(!wrong_direction(&fixed));
        assert_eq!(fix_direction(&fixed), fixed, "fixing twice changes nothing");
        assert_eq!(fix_text("iPhone جديد, صح?", false), format!("{RLM}iPhone جديد، صح؟"));
    }
}
