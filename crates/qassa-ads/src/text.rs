//! Small text helpers shared by the page reader, the planner and the check:
//! Arabic digits, prices, language guessing and tidying page text.

use crate::card::Price;
use crate::Lang;
use regex::Regex;
use std::sync::LazyLock;

/// Arabic letters (and the presentation forms some shops still use).
pub(crate) fn is_arabic(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{08A0}'..='\u{08FF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// Arabic when Arabic letters outnumber Latin ones.
pub(crate) fn detect_lang(text: &str) -> Lang {
    let arabic = text.chars().filter(|c| is_arabic(*c) && c.is_alphabetic()).count();
    let latin = text.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if arabic > 0 && arabic * 2 >= latin {
        Lang::Ar
    } else {
        Lang::En
    }
}

/// Turns Arabic-Indic and Persian digits into 0-9, and the Arabic decimal
/// and thousands marks into "." and ",".
pub(crate) fn normalize_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            '\u{066B}' => '.',
            '\u{066C}' => ',',
            _ => c,
        })
        .collect()
}

/// For matching words in the Ad check: lower case, Western digits, no
/// Arabic short vowels or stretching, one form of alef, ya and ta marbuta,
/// and straight apostrophes.
pub(crate) fn fold(text: &str) -> String {
    normalize_digits(text)
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\u{064B}'..='\u{0652}' | '\u{0670}' | '\u{0640}'))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            '’' | '‘' | 'ʼ' => '\'',
            _ => c,
        })
        .collect()
}

/// Reads "1,299.00", "149", "24,99" or "1.299" as a number.
pub(crate) fn parse_amount(raw: &str) -> Option<f64> {
    let s = normalize_digits(raw.trim()).trim_matches(|c: char| c == '.' || c == ',').replace([' ', '\u{a0}'], "");
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let cleaned = match (s.rfind('.'), s.rfind(',')) {
        (Some(d), Some(c)) if d > c => s.replace(',', ""),
        (Some(_), Some(_)) => s.replace('.', "").replace(',', "."),
        (None, Some(c)) => {
            let after = s.len() - c - 1;
            if after == 3 {
                s.replace(',', "")
            } else {
                s.replace(',', ".")
            }
        }
        (Some(_), None) if s.matches('.').count() > 1 => s.replace('.', ""),
        _ => s,
    };
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

const SYMBOLS: &str = r"ر\.?\s?س\.?|ريال(?:\s?سعودي)?|SAR|SR\b|د\.?\s?إ\.?|درهم(?:\s?إماراتي)?|AED|د\.?\s?ك\.?|دينار(?:\s?كويتي)?|KWD|KD\b|ر\.?\s?ق\.?|QAR|د\.?\s?ب\.?|BHD|ر\.?\s?ع\.?|OMR|US\$|USD|\$|EUR|€|GBP|£";

static CURRENCY_AFTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)(\d[\d,.]*)\s*({SYMBOLS})")).unwrap());
static CURRENCY_BEFORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)({SYMBOLS})\s*(\d[\d,.]*)")).unwrap());

/// The ISO code for a currency word or symbol as written on a page.
pub(crate) fn currency_code(symbol: &str) -> String {
    let s: String = symbol.chars().filter(|c| !c.is_whitespace() && *c != '.').collect::<String>().to_uppercase();
    let code = match s.as_str() {
        "رس" | "ريال" | "ريالسعودي" | "SAR" | "SR" => "SAR",
        "دإ" | "درهم" | "درهمإماراتي" | "AED" => "AED",
        "دك" | "دينار" | "ديناركويتي" | "KWD" | "KD" => "KWD",
        "رق" | "QAR" => "QAR",
        "دب" | "BHD" => "BHD",
        "رع" | "OMR" => "OMR",
        "$" | "US$" | "USD" => "USD",
        "€" | "EUR" => "EUR",
        "£" | "GBP" => "GBP",
        other => return other.to_owned(),
    };
    code.to_owned()
}

/// The first price written in a text, in Arabic or English: "149 ر.س",
/// "SAR 149", "$24.99", "٢٥٠ د.إ".
pub(crate) fn find_price(text: &str) -> Option<Price> {
    let text = normalize_digits(text);
    let after = CURRENCY_AFTER.captures(&text).map(|c| (c.get(0).unwrap().start(), c[1].to_owned(), c[2].to_owned()));
    let before = CURRENCY_BEFORE.captures(&text).map(|c| (c.get(0).unwrap().start(), c[2].to_owned(), c[1].to_owned()));
    let (_, amount, symbol) = match (after, before) {
        (Some(a), Some(b)) => {
            if a.0 <= b.0 {
                a
            } else {
                b
            }
        }
        (a, b) => a.or(b)?,
    };
    let amount = parse_amount(&amount)?;
    (amount > 0.0).then(|| Price { amount, currency: currency_code(&symbol) })
}

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());

/// Page text made tidy: no tags, common entities decoded, one space
/// between words.
pub(crate) fn clean(text: &str) -> String {
    let no_tags = TAG.replace_all(text, " ");
    let decoded = no_tags
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace('\u{a0}', " ");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// At most `max` characters, cut at a word when it can be.
pub(crate) fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let head: String = text.chars().take(max.saturating_sub(1)).collect();
    let at_word = match head.rfind(' ') {
        Some(i) if i > head.len() / 2 => &head[..i],
        _ => head.as_str(),
    };
    format!("{}…", at_word.trim_end_matches([' ', ',', '،', '.', '-']))
}

/// Every number written in a text, read as a value ("1,299" is 1299).
pub(crate) fn numbers(text: &str) -> Vec<(String, f64)> {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(?:[.,]\d+)*").unwrap());
    let text = normalize_digits(text);
    NUMBER.find_iter(&text).filter_map(|m| parse_amount(m.as_str()).map(|v| (m.as_str().to_owned(), v))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts() {
        assert_eq!(parse_amount("1,299.00"), Some(1299.0));
        assert_eq!(parse_amount("149"), Some(149.0));
        assert_eq!(parse_amount("24,99"), Some(24.99));
        assert_eq!(parse_amount("1.299"), Some(1.299));
        assert_eq!(parse_amount("١٤٩"), Some(149.0));
        assert_eq!(parse_amount("2.500.000"), Some(2_500_000.0));
        assert_eq!(parse_amount("abc"), None);
    }

    #[test]
    fn prices_in_both_languages() {
        let p = find_price("السعر: ١٤٩ ر.س").unwrap();
        assert_eq!((p.amount, p.currency.as_str()), (149.0, "SAR"));
        let p = find_price("Now only SAR 1,250 with free delivery").unwrap();
        assert_eq!((p.amount, p.currency.as_str()), (1250.0, "SAR"));
        let p = find_price("$24.99").unwrap();
        assert_eq!((p.amount, p.currency.as_str()), (24.99, "USD"));
        let p = find_price("٧٥ د.إ فقط").unwrap();
        assert_eq!((p.amount, p.currency.as_str()), (75.0, "AED"));
        let p = find_price("Price 12.500 KWD").unwrap();
        assert_eq!((p.amount, p.currency.as_str()), (12.5, "KWD"));
        let p = find_price("بـ 99 ريال").unwrap();
        assert_eq!((p.amount, p.currency.as_str()), (99.0, "SAR"));
        assert!(find_price("3 colours, 2 sizes").is_none());
    }

    #[test]
    fn language_and_folding() {
        assert_eq!(detect_lang("عطر العود الملكي"), Lang::Ar);
        assert_eq!(detect_lang("Royal oud perfume"), Lang::En);
        assert_eq!(fold("أستخدمه"), "استخدمه");
        assert_eq!(fold("I’ve"), "i've");
    }

    #[test]
    fn cutting() {
        assert_eq!(cut("short", 10), "short");
        let c = cut("one two three four five six", 15);
        assert!(c.chars().count() <= 15, "{c}");
        assert!(c.ends_with('…'));
    }
}
