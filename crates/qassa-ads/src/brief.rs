//! The Ad brief and the question picker.
//!
//! Qassa asks at most five questions, as tap chips with a typed "other",
//! and only for what is still missing. "Have you used it yourself?" is
//! always asked until it is answered, because it decides which formats are
//! honest to offer.

use crate::card::ProductCard;
use crate::text::{find_price, parse_amount};
use crate::Lang;
use serde::{Deserialize, Serialize};

pub const MAX_QUESTIONS: usize = 5;

/// Whose product it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Owner {
    /// "It's my product": the user sells it.
    #[default]
    Mine,
    /// "I'm making it for a brand": paid UGC, needs the paid tag.
    Brand,
}

/// Where the ad will run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Placement {
    TikTok,
    Reels,
    Feed,
    Shorts,
}

impl Placement {
    pub const ALL: [Placement; 4] = [Placement::TikTok, Placement::Reels, Placement::Feed, Placement::Shorts];

    /// The name people know.
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Placement::TikTok => lang.pick("تيك توك", "TikTok"),
            Placement::Reels => lang.pick("ريلز إنستقرام وفيسبوك", "Instagram and Facebook Reels"),
            Placement::Feed => lang.pick("منشور فيسبوك وإنستقرام", "Facebook and Instagram Feed"),
            Placement::Shorts => lang.pick("يوتيوب شورتس", "YouTube Shorts"),
        }
    }

    /// The best length range in seconds, from the platforms' own advice.
    pub fn best_seconds(self) -> (f32, f32) {
        match self {
            Placement::TikTok => (9.0, 15.0),
            Placement::Reels | Placement::Feed => (15.0, 30.0),
            Placement::Shorts => (5.0, 59.0),
        }
    }
}

/// The language and dialect of the script.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Dialect {
    #[default]
    Gulf,
    Msa,
    English,
}

impl Dialect {
    /// The language the script is written in.
    pub fn lang(self) -> Lang {
        match self {
            Dialect::Gulf | Dialect::Msa => Lang::Ar,
            Dialect::English => Lang::En,
        }
    }
}

/// Who appears on camera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Who {
    #[default]
    Me,
    /// A friend who agreed to appear.
    Friend,
    HandsOnly,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdBrief {
    /// Who buys it.
    pub audience: Option<String>,
    /// The main problem it solves.
    pub problem: Option<String>,
    /// What makes it different.
    pub difference: Option<String>,
    /// Any offer, such as "free delivery".
    pub offer: Option<String>,
    /// Has the person on camera used it? `None` until asked.
    pub used_it: Option<bool>,
    pub owner: Owner,
    pub placements: Vec<Placement>,
    pub dialect: Dialect,
    pub who_appears: Who,
    /// Questions already answered, even with "no" or "skip", so they are
    /// not asked again.
    #[serde(default)]
    pub answered: Vec<String>,
}

impl Default for AdBrief {
    fn default() -> Self {
        AdBrief {
            audience: None,
            problem: None,
            difference: None,
            offer: None,
            used_it: None,
            owner: Owner::Mine,
            placements: vec![Placement::TikTok, Placement::Reels],
            dialect: Dialect::Gulf,
            who_appears: Who::Me,
            answered: Vec::new(),
        }
    }
}

impl AdBrief {
    /// A fresh brief whose script language follows the app's language.
    pub fn for_lang(lang: Lang) -> AdBrief {
        AdBrief { dialect: if lang == Lang::En { Dialect::English } else { Dialect::Gulf }, ..AdBrief::default() }
    }

    /// The offer, when there is a real one.
    pub fn offer_text(&self) -> Option<&str> {
        self.offer.as_deref().map(str::trim).filter(|o| !o.is_empty())
    }

    fn was_answered(&self, id: &str) -> bool {
        self.answered.iter().any(|a| a == id)
    }
}

/// One question for the Questions step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    /// What to pass back to [`answer`]: "name", "usedIt", "audience",
    /// "problem", "difference", "offer" or "price".
    pub id: String,
    pub text: String,
    /// Tap answers, in the app's language.
    pub chips: Vec<String>,
    /// Show a typed "other" box.
    pub allow_other: bool,
}

/// At most five questions, only for facts still missing, always including
/// "have you used it yourself?" while that is unknown.
pub fn questions(card: &ProductCard, brief: &AdBrief, lang: Lang) -> Vec<Question> {
    let open = |id: &str| !brief.was_answered(id);
    let mut out = Vec::new();
    // A name only guessed from a photo still counts as missing.
    if !card.name.as_ref().is_some_and(|n| n.usable()) && open("name") {
        out.push(ask(lang, "name", "ما اسم المنتج؟", "What is the product called?", &[], true));
    }
    if brief.used_it.is_none() {
        out.push(ask(lang, "usedIt", "استخدمت المنتج بنفسك؟", "Have you used it yourself?", &[YES, NO], false));
    }
    if brief.audience.is_none() && open("audience") {
        let chips: &[(&str, &str)] = &[
            ("الأمهات", "busy mums"),
            ("الطلاب", "students"),
            ("الموظفين", "office workers"),
            ("اللي يدورون هدية", "gift shoppers"),
            ("الرياضيين", "gym goers"),
        ];
        out.push(ask(lang, "audience", "مين أكثر ناس يشترونه؟", "Who buys it most?", chips, true));
    }
    if brief.problem.is_none() && open("problem") {
        let chips: &[(&str, &str)] = &[("ضيق الوقت", "no time"), ("الفوضى", "clutter"), ("الأسعار الغالية", "high prices"), ("الجودة الضعيفة", "poor quality")];
        out.push(ask(lang, "problem", "وش المشكلة اللي يحلها؟", "What problem does it solve?", chips, true));
    }
    let page_benefits = card.usable_benefits().count();
    if brief.difference.is_none() && page_benefits < 2 && open("difference") {
        let mut chips: Vec<String> = card.usable_benefits().take(2).map(|b| crate::text::cut(&b.text, 40)).collect();
        for (ar, en) in [("سعر أفضل", "better price"), ("جودة أعلى", "better quality"), ("صناعة محلية", "made locally"), ("توصيل سريع", "fast delivery")]
        {
            chips.push(lang.pick(ar, en).to_owned());
        }
        out.push(Question {
            id: "difference".into(), text: lang.pick("وش اللي يميزه عن غيره؟", "What makes it different?").into(), chips, allow_other: true
        });
    }
    if brief.offer.is_none() && open("offer") {
        let chips: &[(&str, &str)] =
            &[NO_OFFER, ("توصيل مجاني", "free delivery"), ("خصم على أول طلب", "a discount on the first order"), ("هدية مع الطلب", "a free gift with orders")];
        out.push(ask(lang, "offer", "فيه عرض حالياً؟", "Is there an offer right now?", chips, true));
    }
    if card.price.is_none() && open("price") {
        out.push(ask(lang, "price", "كم سعره؟", "How much does it cost?", &[], true));
    }
    out.truncate(MAX_QUESTIONS);
    out
}

const YES: (&str, &str) = ("إيه، استخدمته", "Yes, I have");
const NO: (&str, &str) = ("لا، بعد ما استخدمته", "Not yet");
const NO_OFFER: (&str, &str) = ("ما فيه عرض", "No offer");

fn ask(lang: Lang, id: &str, ar: &str, en: &str, chips: &[(&str, &str)], allow_other: bool) -> Question {
    Question { id: id.into(), text: lang.pick(ar, en).into(), chips: chips.iter().map(|(a, e)| lang.pick(a, e).to_owned()).collect(), allow_other }
}

fn is_one_of(value: &str, words: &[&str]) -> bool {
    let v = value.trim().to_lowercase();
    words.iter().any(|w| v == w.to_lowercase())
}

/// Stores an answer: a chip's text or what the user typed. Also takes the
/// settings the wizard shows with defaults: "owner" (mine, brand),
/// "dialect" (gulf, msa, english), "who" (me, friend, handsOnly) and
/// "placements" (comma separated: tikTok, reels, feed, shorts).
pub fn answer(brief: &mut AdBrief, card: &mut ProductCard, id: &str, value: &str) {
    let value = value.trim();
    let text = (!value.is_empty()).then(|| value.to_owned());
    match id {
        "name" => card.set_name(value),
        "usedIt" => {
            if is_one_of(value, &[YES.0, YES.1, "yes", "true", "نعم", "إيه", "ايه", "اي", "أيوه"]) {
                brief.used_it = Some(true);
            } else if is_one_of(value, &[NO.0, NO.1, "no", "false", "لا", "not yet", "بعد"]) {
                brief.used_it = Some(false);
            }
        }
        "audience" => brief.audience = text,
        "problem" => brief.problem = text,
        "difference" => brief.difference = text,
        "offer" => brief.offer = if is_one_of(value, &[NO_OFFER.0, NO_OFFER.1, "none", "no", "لا"]) { None } else { text },
        "price" => {
            if let Some(p) = find_price(value) {
                card.set_price(p.amount, &p.currency);
            } else if let Some(amount) = parse_amount(value) {
                // A bare number: the card's own currency, else the shop's
                // (from its page), else none at all rather than a guess.
                let currency =
                    card.price.as_ref().map(|p| p.currency.clone()).filter(|c| !c.is_empty()).unwrap_or_else(|| card.currency_hint.trim().to_owned());
                card.set_price(amount, &currency);
            } else {
                return;
            }
        }
        "owner" => brief.owner = if is_one_of(value, &["brand", "Brand"]) { Owner::Brand } else { Owner::Mine },
        "dialect" => {
            brief.dialect = match value.to_lowercase().as_str() {
                "msa" => Dialect::Msa,
                "english" | "en" => Dialect::English,
                _ => Dialect::Gulf,
            }
        }
        "who" | "whoAppears" => {
            brief.who_appears = match value.to_lowercase().as_str() {
                "friend" => Who::Friend,
                "handsonly" | "hands" => Who::HandsOnly,
                _ => Who::Me,
            }
        }
        "placements" => {
            let picked: Vec<Placement> = value
                .split(',')
                .filter_map(|p| match p.trim().to_lowercase().as_str() {
                    "tiktok" => Some(Placement::TikTok),
                    "reels" => Some(Placement::Reels),
                    "feed" => Some(Placement::Feed),
                    "shorts" => Some(Placement::Shorts),
                    _ => None,
                })
                .collect();
            if !picked.is_empty() {
                brief.placements = picked;
            }
        }
        _ => return,
    }
    if !brief.answered.iter().any(|a| a == id) {
        brief.answered.push(id.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{Fact, Price};

    fn ids(qs: &[Question]) -> Vec<&str> {
        qs.iter().map(|q| q.id.as_str()).collect()
    }

    #[test]
    fn empty_card_gets_five_questions_with_used_it() {
        let qs = questions(&ProductCard::default(), &AdBrief::default(), Lang::En);
        assert_eq!(qs.len(), MAX_QUESTIONS);
        assert_eq!(ids(&qs), vec!["name", "usedIt", "audience", "problem", "difference"]);
        assert!(qs.iter().all(|q| !q.text.is_empty()));
    }

    #[test]
    fn asks_only_what_is_missing() {
        let mut card = ProductCard {
            name: Some(Fact::page("Hydro Bottle")),
            price: Some(Price::new(25.0, "USD".into())),
            benefits: vec![Fact::page("Cold for 24 hours"), Fact::page("Leak-proof")],
            ..ProductCard::default()
        };
        let mut brief = AdBrief { audience: Some("students".into()), ..AdBrief::default() };
        let qs = questions(&card, &brief, Lang::Ar);
        assert_eq!(ids(&qs), vec!["usedIt", "problem", "offer"]);
        assert_eq!(qs[0].text, "استخدمت المنتج بنفسك؟");
        assert_eq!(qs[0].chips.len(), 2);

        answer(&mut brief, &mut card, "usedIt", &qs[0].chips[1]);
        assert_eq!(brief.used_it, Some(false));
        answer(&mut brief, &mut card, "offer", "ما فيه عرض");
        assert_eq!(brief.offer, None);
        answer(&mut brief, &mut card, "problem", "warm water");
        assert!(questions(&card, &brief, Lang::Ar).is_empty());
    }

    #[test]
    fn used_it_is_always_asked_while_unknown() {
        let mut card = ProductCard::default();
        let mut brief = AdBrief::default();
        for (id, v) in [
            ("name", "Mug"),
            ("audience", "students"),
            ("problem", "cold coffee"),
            ("difference", "keeps heat"),
            ("offer", "free delivery"),
            ("price", "45 SAR"),
        ] {
            answer(&mut brief, &mut card, id, v);
        }
        assert_eq!(ids(&questions(&card, &brief, Lang::En)), vec!["usedIt"]);
        assert_eq!(card.price.as_ref().unwrap().currency, "SAR");
        assert_eq!(card.price.as_ref().unwrap().source, crate::card::Source::User);
        answer(&mut brief, &mut card, "usedIt", "Yes, I have");
        assert_eq!(brief.used_it, Some(true));
        assert!(questions(&card, &brief, Lang::En).is_empty());
    }

    #[test]
    fn a_typed_number_takes_the_shops_currency_or_none() {
        let mut brief = AdBrief::default();
        // An Arabic card from nowhere in particular: no Saudi riyal guess.
        let mut card = ProductCard { language: Lang::Ar, ..ProductCard::default() };
        answer(&mut brief, &mut card, "price", "١٤٩");
        assert_eq!(card.price.as_ref().map(|p| (p.amount, p.currency.as_str())), Some((149.0, "")));
        // The page said the shop is in Kuwait.
        let mut card = ProductCard { language: Lang::Ar, currency_hint: "KWD".into(), ..ProductCard::default() };
        answer(&mut brief, &mut card, "price", "12.5");
        assert_eq!(card.price.as_ref().map(|p| (p.amount, p.currency.as_str())), Some((12.5, "KWD")));
        // Words that aren't a price change nothing.
        let before = card.clone();
        answer(&mut brief, &mut card, "price", "cheap");
        assert_eq!(card, before);
    }

    #[test]
    fn settings_answers() {
        let mut card = ProductCard::default();
        let mut brief = AdBrief::default();
        answer(&mut brief, &mut card, "owner", "brand");
        answer(&mut brief, &mut card, "dialect", "msa");
        answer(&mut brief, &mut card, "who", "handsOnly");
        answer(&mut brief, &mut card, "placements", "tikTok, shorts");
        assert_eq!(brief.owner, Owner::Brand);
        assert_eq!(brief.dialect, Dialect::Msa);
        assert_eq!(brief.who_appears, Who::HandsOnly);
        assert_eq!(brief.placements, vec![Placement::TikTok, Placement::Shorts]);
        let json = serde_json::to_string(&brief).unwrap();
        assert!(json.contains("\"usedIt\":null") && json.contains("\"tikTok\"") && json.contains("\"whoAppears\":\"handsOnly\""), "{json}");
    }
}
