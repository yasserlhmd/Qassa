//! The Ad check. It runs while scripts are written and again before
//! export. Only real problems block (first-person results without use,
//! medical cure claims, a before and after without real use, a number that
//! isn't on the Product card, a made-up third-person story); everything
//! else is a warning the user can dismiss, each explained in a sentence.

use crate::brief::{AdBrief, Owner, Placement};
use crate::card::ProductCard;
use crate::plan::{Hook, HookFamily, Script};
use crate::text::{fold, numbers};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// TikTok cuts captions off after about 100 characters.
pub const TIKTOK_CAPTION_MAX: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bilingual {
    pub en: String,
    pub ar: String,
}

fn say(en: impl Into<String>, ar: impl Into<String>) -> Bilingual {
    Bilingual { en: en.into(), ar: ar.into() }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// "experience", "cureClaim", "unsupportedNumber", "superlative",
    /// "beforeAfter", "thirdPerson", "paidTag", "captionLength" or "length".
    pub code: String,
    /// True stops the export until it is fixed.
    pub blocks: bool,
    pub text: Bilingual,
    /// The script beat it is about (index into `script.beats`).
    pub beat: Option<usize>,
    /// The hook it is about, when it is in a hook.
    #[serde(default)]
    pub hook_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckContext {
    /// The caption to post with it, when written.
    pub caption: Option<String>,
    /// The visible "Ad / إعلان" tag is on.
    pub paid_tag: bool,
    /// The cut's length in seconds; 0 uses the script's length.
    pub length_s: f32,
    pub placements: Vec<Placement>,
}

static EXPERIENCE_EN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(i use|i'm using|im using|i've been using|ive been using|i have been using|been using (it|this)|i've used|ive used|i have used|i used (it|this|them)|then i used|i started using|since i started|changed my life|works for me|worked for me|my results?|i swear by|my (skin|hair|face) (is|looks|feels))\b",
    )
    .unwrap()
});
const EXPERIENCE_AR: &[&str] = &[
    "استخدمه",
    "استخدمته",
    "صار لي",
    "جربته من",
    "جربته لمده",
    "غير حياتي",
    "من يوم استخدمت",
    "من يوم جربت",
    "نتيجتي",
    "نتايجي",
    "استعمله",
    "استعملته",
    "بديت استخدم",
    "بدات استخدم",
    "فرق معي",
    "اشتغل معي",
];
static CURE_EN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(cure[sd]?|curing|heals?|healed|healing|treats? (acne|eczema|hair loss|diabetes|pain|disease))\b").unwrap());
const CURE_AR: &[&str] = &["يعالج", "تعالج", "يشفي", "تشفي", "علاج", "شفاء", "يداوي"];
static SUPERLATIVE_EN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\bbest\b|#1\b|\bnumber one\b|\bno\. ?1\b|\bguarantee[ds]?\b|100 ?%|\bthe only\b|\bnever fails\b|\bmiracle\b|\brisk[- ]free\b|\bget rich\b|\bmake money\b)").unwrap()
});
const SUPERLATIVE_AR: &[&str] = &["الافضل", "افضل", "احسن", "رقم 1", "رقم واحد", "مضمون", "ضمان", "معجزه", "100%", "100٪", "الوحيد"];
static FRIEND_EN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bmy (sister|brother|friend|friends|mum|mom|mother|dad|wife|husband|cousin)\b").unwrap());
const FRIEND_AR: &[&str] = &["اختي", "اخوي", "امي", "ابوي", "خويي", "ربعي", "صديقي", "صديقتي", "زوجتي", "زوجي", "بنت خالتي"];

/// Any of the phrases, anywhere (Arabic glues prefixes and suffixes on).
fn has_any(folded: &str, words: &[&str]) -> bool {
    words.iter().any(|w| folded.contains(&fold(w)))
}

/// Any of the words as a whole word, allowing a joined "و", "ف", "ب" or
/// "ل" in front; phrases with a space are matched anywhere.
fn has_word(folded: &str, words: &[&str]) -> bool {
    let tokens: Vec<&str> = folded.split(|c: char| !(c.is_alphanumeric() || c == '%' || c == '٪')).filter(|t| !t.is_empty()).collect();
    words.iter().map(|w| fold(w)).any(|w| {
        if w.contains(' ') {
            return folded.contains(&w);
        }
        tokens.iter().any(|t| *t == w || ["و", "ف", "ب", "ل"].iter().any(|p| t.strip_prefix(p) == Some(w.as_str())))
    })
}

/// First-person use in Arabic, leaving out "I haven't used it".
fn arabic_experience(folded: &str) -> bool {
    let mut t = folded.to_owned();
    for negated in ["ما استخدم", "لم استخدم", "ما جربت", "لم اجرب", "ما استعمل", "لم استعمل"] {
        t = t.replace(negated, " ");
    }
    has_any(&t, EXPERIENCE_AR)
}

/// Whether a caption says it is paid: a whole "#ad", "#إعلان" or
/// "#sponsored" tag (not "#adidas"), or the words "paid partnership" /
/// "شراكة مدفوعة".
fn paid_tagged(caption: &str) -> bool {
    let c = fold(caption);
    let tags = ["#ad", "#ads", "#اعلان", "#sponsored", "#paidpartnership", "#شراكه_مدفوعه"];
    let tagged = c.match_indices('#').any(|(i, _)| {
        let tag: String = c[i..].chars().take(1).chain(c[i + 1..].chars().take_while(|ch| ch.is_alphanumeric() || *ch == '_')).collect();
        tags.contains(&tag.as_str())
    });
    tagged || c.contains("paid partnership") || c.contains("شراكه مدفوعه")
}

/// One piece of text the check reads, and where it sits.
struct Piece<'a> {
    text: String,
    beat: Option<usize>,
    hook: Option<&'a Hook>,
}

/// Runs the Ad check on one script with its hooks.
pub fn check(card: &ProductCard, brief: &AdBrief, script: &Script, hooks: &[Hook], ctx: &CheckContext) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut pieces: Vec<Piece> =
        script.beats.iter().enumerate().map(|(i, b)| Piece { text: format!("{} \n {}", b.spoken, b.on_screen), beat: Some(i), hook: None }).collect();
    pieces.extend(hooks.iter().map(|h| Piece { text: format!("{} \n {}", h.spoken, h.on_screen), beat: None, hook: Some(h) }));

    let issue =
        |code: &str, blocks: bool, text: Bilingual, p: &Piece| Issue { code: code.into(), blocks, text, beat: p.beat, hook_id: p.hook.map(|h| h.id.clone()) };

    // Numbers must come from the card or from what the user said.
    let mut known: Vec<f64> = Vec::new();
    let user_said = [&brief.offer, &brief.difference, &brief.problem, &brief.audience];
    for t in card.fact_texts().iter().chain(user_said.iter().filter_map(|s| s.as_ref())) {
        known.extend(numbers(t).into_iter().map(|(_, v)| v));
    }

    for p in &pieces {
        let folded = fold(&p.text);
        if brief.used_it != Some(true) && (EXPERIENCE_EN.is_match(&folded) || arabic_experience(&folded)) {
            let (en, ar) = if brief.used_it == Some(false) {
                (
                    "You said you haven't used it, so the ad can't say you use it or describe results. Make it a first impression instead.",
                    "قلت إنك ما استخدمته، فالإعلان ما يقدر يقول إنك تستخدمه أو يوصف نتايج. خله انطباع أول بدالها.",
                )
            } else {
                (
                    "This line says you use the product. Tell Qassa you've used it, or rewrite it as a first impression.",
                    "هالجملة تقول إنك تستخدم المنتج. قل لقصة إنك استخدمته، أو اكتبها كانطباع أول.",
                )
            };
            issues.push(issue("experience", true, say(en, ar), p));
        }
        if CURE_EN.is_match(&folded) || has_any(&folded, CURE_AR) {
            issues.push(issue(
                "cureClaim",
                true,
                say(
                    "Health cure claims (cures, heals, treats) aren't allowed in ads. Say what it does instead, without promising to cure.",
                    "ادعاءات العلاج (يعالج، يشفي) ممنوعة في الإعلانات. قل وش يسوي بدون ما تعد بعلاج.",
                ),
                p,
            ));
        }
        if SUPERLATIVE_EN.is_match(&folded) || has_word(&folded, SUPERLATIVE_AR) {
            issues.push(issue(
                "superlative",
                false,
                say(
                    "\"Best\", \"number one\" and \"guaranteed\" need proof. Keep it only if the brand can back it up.",
                    "كلمات مثل «الأفضل» و«رقم ١» و«مضمون» تحتاج إثبات. خلها بس إذا البراند يقدر يثبتها.",
                ),
                p,
            ));
        }
        for (raw, value) in numbers(&p.text) {
            if !known.iter().any(|k| (k - value).abs() < 1e-6) {
                issues.push(issue(
                    "unsupportedNumber",
                    true,
                    say(
                        format!("The number {raw} isn't on the Product card. Add it to the card if it's true, or take it out."),
                        format!("الرقم {raw} مو موجود في بطاقة المنتج. أضفه للبطاقة إذا صحيح، أو شيله."),
                    ),
                    p,
                ));
            }
        }
        // A third-person hook template is a made-up story: it blocks. A
        // friend or relative the person wrote in themselves may be true, so
        // that only asks.
        let template = p.hook.is_some_and(|h| h.family == HookFamily::ThirdPerson);
        if template {
            issues.push(issue(
                "thirdPerson",
                true,
                say(
                    "This hook tells a story about someone else that Qassa made up. Pick another hook, or write what really happened.",
                    "هالهوك يحكي قصة عن شخص ثاني ألّفتها قصّة. اختر هوك ثاني، أو اكتب اللي صار فعلًا.",
                ),
                p,
            ));
        } else if FRIEND_EN.is_match(&folded) || has_word(&folded, FRIEND_AR) {
            issues.push(issue(
                "thirdPerson",
                false,
                say("Did this really happen? Keep a \"my friend told me\" line only if it's true.", "صار هالشي فعلًا؟ خل جملة «خويي قال لي» بس إذا كانت صحيحة."),
                p,
            ));
        }
        if p.hook.is_some_and(|h| h.family == HookFamily::BeforeAfter) && brief.used_it != Some(true) {
            issues.push(issue(
                "beforeAfter",
                true,
                say("A before and after needs real footage of you using it. Pick another hook.", "قبل وبعد يحتاج لقطات حقيقية وأنت تستخدمه. اختر هوك ثاني."),
                p,
            ));
        }
    }

    let whole = Piece { text: String::new(), beat: None, hook: None };
    let caption = ctx.caption.as_deref().unwrap_or("");
    let caption_tagged = paid_tagged(caption);
    if brief.owner == Owner::Brand && (!ctx.paid_tag || (ctx.caption.is_some() && !caption_tagged)) {
        issues.push(issue(
            "paidTag",
            false,
            say(
                "You're making this for a brand, so it needs the visible \"Ad\" tag and #ad in the caption.",
                "تسويه لبراند، فلازم يكون فيه وسم «إعلان» ظاهر و#إعلان في الوصف.",
            ),
            &whole,
        ));
    }

    let placements = if ctx.placements.is_empty() { &brief.placements } else { &ctx.placements };
    if placements.contains(&Placement::TikTok) && caption.chars().count() > TIKTOK_CAPTION_MAX {
        issues.push(issue(
            "captionLength",
            false,
            say(
                format!("TikTok cuts captions after about {TIKTOK_CAPTION_MAX} characters; this one has {}.", caption.chars().count()),
                format!("تيك توك يقص الوصف بعد تقريبًا {TIKTOK_CAPTION_MAX} حرف؛ هذا فيه {}.", caption.chars().count()),
            ),
            &whole,
        ));
    }
    let length = if ctx.length_s > 0.0 { ctx.length_s } else { script.seconds as f32 };
    for p in placements {
        let (lo, hi) = p.best_seconds();
        if length < lo - 0.5 || length > hi + 0.5 {
            issues.push(issue(
                "length",
                false,
                say(
                    format!("{} s is outside what works best on {} ({} to {} s).", length.round(), p.label(crate::Lang::En), lo, hi),
                    format!("{} ثانية خارج الطول الأنسب لـ{} (من {} إلى {} ثانية).", length.round(), p.label(crate::Lang::Ar), lo, hi),
                ),
                &whole,
            ));
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brief::Dialect;
    use crate::card::{Fact, Price};
    use crate::plan::{plan, Beat, BeatKind};

    fn card() -> ProductCard {
        ProductCard {
            name: Some(Fact::page("Hydro Bottle 750ml")),
            price: Some(Price::new(99.0, "SAR".into())),
            benefits: vec![Fact::page("Keeps drinks cold for 24 hours")],
            ..ProductCard::default()
        }
    }

    fn script(lines: &[&str]) -> Script {
        let beats: Vec<Beat> = lines.iter().map(|l| Beat { kind: BeatKind::Fix, spoken: (*l).into(), on_screen: String::new() }).collect();
        Script { seconds: 15, words: 0, beats }
    }

    fn codes(issues: &[Issue]) -> Vec<(&str, bool)> {
        issues.iter().map(|i| (i.code.as_str(), i.blocks)).collect()
    }

    fn ctx() -> CheckContext {
        CheckContext { placements: vec![Placement::Reels], ..CheckContext::default() }
    }

    #[test]
    fn first_person_results_without_use_block() {
        let not_used = AdBrief { used_it: Some(false), ..AdBrief::default() };
        for line in
            ["I've been using it for a month.", "Honestly it changed my life", "صار لي شهر أستخدمه", "جربته من أسبوع وفرق معي", "I use it every morning"]
        {
            let issues = check(&card(), &not_used, &script(&[line]), &[], &ctx());
            assert_eq!(codes(&issues), vec![("experience", true)], "{line}");
            assert_eq!(issues[0].beat, Some(0));
        }
        let used = AdBrief { used_it: Some(true), ..AdBrief::default() };
        assert!(check(&card(), &used, &script(&["I've been using it for a month."]), &[], &ctx()).is_empty());
        let unknown = AdBrief::default();
        assert_eq!(codes(&check(&card(), &unknown, &script(&["I use it daily"]), &[], &ctx())), vec![("experience", true)]);
        assert!(check(&card(), &not_used, &script(&["First look. Let's open it.", "أول مرة أفتحه", "لسا ما استخدمته، هذا انطباع أول"]), &[], &ctx()).is_empty());
        // Words that only look like the flagged ones.
        let b = AdBrief { used_it: Some(true), ..AdBrief::default() };
        assert!(check(&card(), &b, &script(&["تفضل، هذا الأمين على طلبك"]), &[], &ctx()).is_empty());
    }

    #[test]
    fn cure_words_block_and_superlatives_warn() {
        let b = AdBrief { used_it: Some(true), ..AdBrief::default() };
        assert_eq!(codes(&check(&card(), &b, &script(&["It cures dry skin"]), &[], &ctx())), vec![("cureClaim", true)]);
        assert_eq!(codes(&check(&card(), &b, &script(&["يعالج تساقط الشعر"]), &[], &ctx())), vec![("cureClaim", true)]);
        assert_eq!(codes(&check(&card(), &b, &script(&["علاج طبيعي للحبوب"]), &[], &ctx())), vec![("cureClaim", true)]);
        assert_eq!(codes(&check(&card(), &b, &script(&["The best bottle, guaranteed."]), &[], &ctx())), vec![("superlative", false)]);
        assert_eq!(codes(&check(&card(), &b, &script(&["الأفضل في السوق ومضمون"]), &[], &ctx())), vec![("superlative", false)]);
        assert_eq!(codes(&check(&card(), &b, &script(&["رقم ١ في المملكة"]), &[], &ctx()))[0], ("superlative", false));
    }

    #[test]
    fn numbers_must_be_on_the_card() {
        let b = AdBrief { used_it: Some(true), offer: Some("15% off".into()), ..AdBrief::default() };
        let ok = script(&["Cold for 24 hours.", "Only SAR 99.00, and 15% off.", "Hydro Bottle 750ml", "بـ ٩٩ ريال"]);
        assert!(check(&card(), &b, &ok, &[], &ctx()).is_empty(), "{:?}", check(&card(), &b, &ok, &[], &ctx()));
        let bad = check(&card(), &b, &script(&["Cold for 48 hours", "يبرد ٣٦ ساعة"]), &[], &ctx());
        assert_eq!(codes(&bad), vec![("unsupportedNumber", true), ("unsupportedNumber", true)]);
        assert_eq!(bad[1].beat, Some(1));
        assert!(bad[0].text.en.contains("48") && bad[1].text.ar.contains("36"));
    }

    #[test]
    fn numbers_from_unconfirmed_photos_are_not_known() {
        let b = AdBrief { used_it: Some(true), ..AdBrief::default() };
        let mut c = card();
        c.benefits.push(Fact::photo("KEEP COLD 48H"));
        assert_eq!(codes(&check(&c, &b, &script(&["Cold for 48 hours"]), &[], &ctx())), vec![("unsupportedNumber", true)]);
        c.confirm_all();
        assert!(check(&c, &b, &script(&["Cold for 48 hours"]), &[], &ctx()).is_empty());
    }

    #[test]
    fn third_person_hooks_block_friends_ask_and_before_after_needs_use() {
        let b = AdBrief { used_it: Some(false), ..AdBrief::default() };
        let hook = |family, spoken: &str| Hook { id: "x-1".into(), family, spoken: spoken.into(), on_screen: String::new(), first_shot: String::new() };
        let issues = check(&card(), &b, &script(&[]), &[hook(HookFamily::ThirdPerson, "My sister wouldn't stop sending me this.")], &ctx());
        assert_eq!(codes(&issues), vec![("thirdPerson", true)]);
        assert_eq!(issues[0].hook_id.as_deref(), Some("x-1"));
        // Written by the person: it may be true, so it only asks.
        let issues = check(&card(), &b, &script(&["My sister showed me this bottle."]), &[], &ctx());
        assert_eq!(codes(&issues), vec![("thirdPerson", false)]);
        let issues = check(&card(), &b, &script(&[]), &[hook(HookFamily::BeforeAfter, "Before. After.")], &ctx());
        assert_eq!(codes(&issues), vec![("beforeAfter", true)]);
    }

    #[test]
    fn tags_and_platform_rules() {
        let brand = AdBrief { owner: Owner::Brand, used_it: Some(true), ..AdBrief::default() };
        let s = script(&["Tap the link."]);
        assert_eq!(codes(&check(&card(), &brand, &s, &[], &ctx())), vec![("paidTag", false)]);
        let tagged = CheckContext { paid_tag: true, caption: Some("#ad Cold all day".into()), ..ctx() };
        assert!(check(&card(), &brand, &s, &[], &tagged).is_empty());
        let untagged_caption = CheckContext { paid_tag: true, caption: Some("Cold all day".into()), ..ctx() };
        assert_eq!(codes(&check(&card(), &brand, &s, &[], &untagged_caption)), vec![("paidTag", false)]);
        for caption in ["New drop #adidas", "#adventure time", "#ADVERT"] {
            let c = CheckContext { paid_tag: true, caption: Some(caption.into()), ..ctx() };
            assert_eq!(codes(&check(&card(), &brand, &s, &[], &c)), vec![("paidTag", false)], "{caption}");
        }
        for caption in ["Cold all day #ad", "#AD: cold", "#إعلان بارد", "#اعلان", "Paid partnership with Hydro", "شراكة مدفوعة مع المتجر", "#sponsored."]
        {
            let c = CheckContext { paid_tag: true, caption: Some(caption.into()), ..ctx() };
            assert!(check(&card(), &brand, &s, &[], &c).is_empty(), "{caption}");
        }

        let mine = AdBrief { used_it: Some(true), ..AdBrief::default() };
        let long_caption = CheckContext { caption: Some("x".repeat(120)), placements: vec![Placement::TikTok], length_s: 12.0, paid_tag: false };
        assert_eq!(codes(&check(&card(), &mine, &s, &[], &long_caption)), vec![("captionLength", false)]);
        let too_long = CheckContext { length_s: 30.0, placements: vec![Placement::TikTok, Placement::Reels], ..CheckContext::default() };
        let issues = check(&card(), &mine, &s, &[], &too_long);
        assert_eq!(codes(&issues), vec![("length", false)]);
        assert!(issues[0].text.en.contains("TikTok"));
        let shorts = CheckContext { length_s: 75.0, placements: vec![Placement::Shorts], ..CheckContext::default() };
        assert_eq!(codes(&check(&card(), &mine, &s, &[], &shorts)), vec![("length", false)]);
    }

    /// The planner's own output never trips a blocking check, whatever the
    /// user said about using the product.
    #[test]
    fn planned_ads_pass_the_blocking_checks() {
        for dialect in [Dialect::Gulf, Dialect::Msa, Dialect::English] {
            for used in [None, Some(false), Some(true)] {
                for owner in [Owner::Mine, Owner::Brand] {
                    let brief = AdBrief { dialect, used_it: used, owner, problem: Some("warm water".into()), ..AdBrief::default() };
                    let p = plan(&card(), &brief, crate::Lang::En);
                    for a in &p.angles {
                        for s in &a.scripts {
                            let ctx = CheckContext { paid_tag: true, caption: Some("#ad".into()), length_s: 0.0, placements: vec![] };
                            let blocking: Vec<_> = check(&card(), &brief, s, &a.hooks, &ctx).into_iter().filter(|i| i.blocks).collect();
                            assert!(blocking.is_empty(), "{dialect:?} {used:?} {:?}: {blocking:?}\n{s:?}\n{:?}", a.format, a.hooks);
                        }
                    }
                }
            }
        }
    }
}
