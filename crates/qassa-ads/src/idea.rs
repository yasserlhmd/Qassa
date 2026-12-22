//! "Make a video from an idea": the ad maker's plan, for a topic instead of
//! a product. A few questions, then three ranked angles, each with a 15, 30
//! and 60 second script, five hooks and a shot list, by rules only.
//!
//! The honesty rules carry over: the scripts only say what the person told
//! us (their topic and their points); where a point is missing the script
//! shows a "[…]" for them to fill in instead of making one up; there are no
//! testimonials or third-person stories; and [`idea_check`] flags numbers
//! and big claims that did not come from the person.

use crate::brief::{Dialect, Placement, Question};
use crate::check::{Bilingual, Issue};
use crate::plan::{Beat, BeatKind, Hook, HookFamily, Script, Shot};
use crate::text::{fold, normalize_digits};
use crate::Lang;
use serde::{Deserialize, Serialize};

/// What the video is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IdeaGoal {
    /// Explain something.
    Teach,
    /// A few tips or steps.
    List,
    /// Something that happened to the person.
    Story,
    /// What the person thinks.
    Opinion,
}

/// How the person shows up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IdeaVoice {
    /// On camera.
    #[default]
    Face,
    /// Their voice over clips, no face.
    VoiceOnly,
    /// No filming: words on screen with a read-aloud voice (or their own).
    TextOnly,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct IdeaBrief {
    pub topic: String,
    pub goal: Option<IdeaGoal>,
    pub audience: Option<String>,
    /// The person's own points, in their words: the only facts a script uses.
    pub points: Vec<String>,
    /// What viewers should do at the end ("follow for part two").
    pub ending: Option<String>,
    pub dialect: Dialect,
    pub placements: Vec<Placement>,
    pub voice: IdeaVoice,
    /// Questions answered (or skipped), so they are not asked again.
    pub answered: Vec<String>,
}

impl Default for IdeaBrief {
    fn default() -> IdeaBrief {
        IdeaBrief {
            topic: String::new(),
            goal: None,
            audience: None,
            points: Vec::new(),
            ending: None,
            dialect: Dialect::Gulf,
            placements: vec![Placement::TikTok, Placement::Reels],
            voice: IdeaVoice::Face,
            answered: Vec::new(),
        }
    }
}

impl IdeaBrief {
    pub fn for_lang(lang: Lang) -> IdeaBrief {
        IdeaBrief { dialect: if lang == Lang::En { Dialect::English } else { Dialect::Gulf }, ..IdeaBrief::default() }
    }

    fn script_lang(&self) -> Lang {
        self.dialect.lang()
    }
}

const MAX_QUESTIONS: usize = 5;
pub const MAX_POINTS: usize = 5;

fn ask(lang: Lang, id: &str, ar: &str, en: &str, chips: &[(&str, &str)], allow_other: bool) -> Question {
    Question { id: id.into(), text: lang.pick(ar, en).into(), chips: chips.iter().map(|(a, e)| lang.pick(a, e).to_owned()).collect(), allow_other }
}

const GOALS: [(IdeaGoal, &str, &str); 4] = [
    (IdeaGoal::Teach, "أشرح شيئًا", "Explain something"),
    (IdeaGoal::List, "نصائح أو خطوات", "Tips or steps"),
    (IdeaGoal::Story, "قصة حصلت لي", "A story of mine"),
    (IdeaGoal::Opinion, "رأيي في شيء", "My opinion"),
];

/// At most five questions, only for what is still missing. The points are
/// asked for until there are some: they are what the script is made of.
pub fn idea_questions(brief: &IdeaBrief, lang: Lang) -> Vec<Question> {
    let open = |id: &str| !brief.answered.iter().any(|a| a == id);
    let mut out = Vec::new();
    if brief.topic.trim().is_empty() {
        out.push(ask(lang, "topic", "ما فكرة الفيديو؟", "What is the video about?", &[], true));
    }
    if brief.goal.is_none() && open("goal") {
        let chips: Vec<(&str, &str)> = GOALS.iter().map(|(_, a, e)| (*a, *e)).collect();
        out.push(ask(lang, "goal", "ماذا تريد أن يكون الفيديو؟", "What kind of video is it?", &chips, false));
    }
    if brief.points.is_empty() {
        out.push(ask(lang, "points", "ما أهم ما تريد قوله؟ اكتب كل فكرة في سطر (حتى ٥).", "What do you want to say? One point per line (up to 5).", &[], true));
    }
    if brief.audience.is_none() && open("audience") {
        let chips: &[(&str, &str)] = &[("المبتدئين", "beginners"), ("الطلاب", "students"), ("أصحاب المشاريع", "small business owners"), ("الأهالي", "parents")];
        out.push(ask(lang, "audience", "لمن الفيديو؟", "Who is it for?", chips, true));
    }
    if brief.ending.is_none() && open("ending") {
        let chips: &[(&str, &str)] = &[
            ("تابعني للمزيد", "follow for more"),
            ("اكتب رأيك في التعليقات", "tell me in the comments"),
            ("احفظ الفيديو لوقت الحاجة", "save this for later"),
            ("أرسله لصديق يحتاجه", "send it to a friend who needs it"),
        ];
        out.push(ask(lang, "ending", "ماذا تطلب من المشاهد في النهاية؟", "What should viewers do at the end?", chips, true));
    }
    out.truncate(MAX_QUESTIONS);
    out
}

/// Stores an answer. Also takes "dialect" (gulf, msa, english), "voice"
/// (face, voiceOnly, textOnly) and "placements" (comma separated).
pub fn idea_answer(brief: &mut IdeaBrief, id: &str, value: &str) {
    let value = value.trim();
    let text = (!value.is_empty()).then(|| value.to_owned());
    match id {
        "topic" => brief.topic = value.to_owned(),
        "goal" => {
            brief.goal =
                GOALS.iter().find(|(g, a, e)| value.eq_ignore_ascii_case(e) || value == *a || value.eq_ignore_ascii_case(goal_id(*g))).map(|(g, _, _)| *g)
        }
        "points" => {
            brief.points = value
                .lines()
                .map(|l| l.trim().trim_start_matches(['-', '•', '*', '·']).trim().trim_end_matches(['.', '،', ',', '؛', ';']).trim().to_owned())
                .filter(|l| !l.is_empty())
                .take(MAX_POINTS)
                .collect();
        }
        "audience" => brief.audience = text,
        "ending" => brief.ending = text,
        "dialect" => {
            brief.dialect = match value {
                "msa" => Dialect::Msa,
                "english" => Dialect::English,
                _ => Dialect::Gulf,
            }
        }
        "voice" => {
            brief.voice = match value {
                "voiceOnly" => IdeaVoice::VoiceOnly,
                "textOnly" => IdeaVoice::TextOnly,
                _ => IdeaVoice::Face,
            }
        }
        "placements" => {
            let picked: Vec<Placement> = value
                .split(',')
                .filter_map(|p| match p.trim() {
                    "tikTok" => Some(Placement::TikTok),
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
        _ => {}
    }
    if !brief.answered.iter().any(|a| a == id) {
        brief.answered.push(id.to_owned());
    }
}

fn goal_id(g: IdeaGoal) -> &'static str {
    match g {
        IdeaGoal::Teach => "teach",
        IdeaGoal::List => "list",
        IdeaGoal::Story => "story",
        IdeaGoal::Opinion => "opinion",
    }
}

/// The five idea formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IdeaFormat {
    Explainer,
    QuickTips,
    HowTo,
    StoryTime,
    MyTake,
}

impl IdeaFormat {
    pub fn id(self) -> &'static str {
        match self {
            IdeaFormat::Explainer => "explainer",
            IdeaFormat::QuickTips => "quickTips",
            IdeaFormat::HowTo => "howTo",
            IdeaFormat::StoryTime => "storyTime",
            IdeaFormat::MyTake => "myTake",
        }
    }

    fn name(self, lang: Lang) -> &'static str {
        match self {
            IdeaFormat::Explainer => lang.pick("شرح مبسّط", "Simple explainer"),
            IdeaFormat::QuickTips => lang.pick("نصائح سريعة", "Quick tips"),
            IdeaFormat::HowTo => lang.pick("خطوة بخطوة", "Step by step"),
            IdeaFormat::StoryTime => lang.pick("قصتي", "My story"),
            IdeaFormat::MyTake => lang.pick("رأيي", "My take"),
        }
    }

    fn reason(self, lang: Lang) -> &'static str {
        match self {
            IdeaFormat::Explainer => lang.pick("يجعل الفكرة واضحة في دقيقة.", "Makes the idea clear in under a minute."),
            IdeaFormat::QuickTips => lang.pick("سهل الحفظ والمشاركة.", "Easy to save and share."),
            IdeaFormat::HowTo => lang.pick("يتبعه المشاهد وهو يجرّب.", "Viewers can follow along and try it."),
            IdeaFormat::StoryTime => lang.pick("القصة تشدّ المشاهد حتى النهاية.", "A story keeps people watching to the end."),
            IdeaFormat::MyTake => lang.pick("الرأي الواضح يفتح التعليقات.", "A clear view gets people commenting."),
        }
    }

    /// Hook families, best first.
    fn families(self) -> [HookFamily; 3] {
        match self {
            IdeaFormat::Explainer => [HookFamily::Curiosity, HookFamily::DirectAddress, HookFamily::Problem],
            IdeaFormat::QuickTips => [HookFamily::Claim, HookFamily::DirectAddress, HookFamily::Curiosity],
            IdeaFormat::HowTo => [HookFamily::Problem, HookFamily::DirectAddress, HookFamily::Claim],
            IdeaFormat::StoryTime => [HookFamily::Scenario, HookFamily::Curiosity, HookFamily::DirectAddress],
            IdeaFormat::MyTake => [HookFamily::Contrarian, HookFamily::Curiosity, HookFamily::DirectAddress],
        }
    }
}

/// One angle for an idea: the same shape as an ad's angle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaAngle {
    pub id: String,
    pub name: String,
    pub reason: String,
    pub format: IdeaFormat,
    /// 15, 30 and 60 seconds.
    pub scripts: Vec<Script>,
    pub hooks: Vec<Hook>,
    pub shots: Vec<Shot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaPlan {
    pub angles: Vec<IdeaAngle>,
    pub script_language: Lang,
    pub by: String,
}

/// The formats for a goal, best first (three of them). "My story" only
/// when the person said they have a story to tell: Qassa never makes one up.
pub fn ranked_idea_formats(brief: &IdeaBrief) -> [IdeaFormat; 3] {
    use IdeaFormat::*;
    match brief.goal {
        Some(IdeaGoal::Teach) => [Explainer, HowTo, QuickTips],
        Some(IdeaGoal::List) => [QuickTips, HowTo, Explainer],
        Some(IdeaGoal::Story) => [StoryTime, MyTake, QuickTips],
        Some(IdeaGoal::Opinion) => [MyTake, Explainer, QuickTips],
        None if brief.points.len() >= 3 => [QuickTips, Explainer, HowTo],
        None => [Explainer, QuickTips, MyTake],
    }
}

/// The words a script is filled with.
struct Words {
    lang: Lang,
    topic: String,
    audience: Option<String>,
    points: Vec<String>,
    ending: String,
}

impl Words {
    fn new(brief: &IdeaBrief) -> Words {
        let lang = brief.script_lang();
        let topic = brief.topic.trim().trim_end_matches(['.', '؟', '?', '!']).trim().to_owned();
        let topic = if topic.is_empty() { lang.pick("[فكرتك]", "[your idea]").to_owned() } else { topic };
        let ending = brief.ending.clone().filter(|e| !e.trim().is_empty()).unwrap_or_else(|| lang.pick("تابعني للمزيد", "follow for more").to_owned());
        Words { lang, topic, audience: brief.audience.clone().filter(|a| !a.trim().is_empty()), points: brief.points.clone(), ending }
    }

    /// The person's point `i`, or a "[…]" for them to fill in.
    fn point(&self, i: usize) -> String {
        self.points.get(i).cloned().unwrap_or_else(|| {
            let n = [("الأولى", "first"), ("الثانية", "second"), ("الثالثة", "third"), ("الرابعة", "fourth"), ("الخامسة", "fifth")];
            let (ar, en) = n[i.min(4)];
            match self.lang {
                Lang::Ar => format!("[فكرتك {ar}]"),
                Lang::En => format!("[your {en} point]"),
            }
        })
    }

    fn say(&self, ar: &str, en: &str) -> String {
        let t = self.lang.pick(ar, en);
        let mut out = t.replace("{topic}", &self.topic).replace("{ending}", &self.ending);
        out = out.replace("{audience}", self.audience.as_deref().unwrap_or(self.lang.pick("كل من يهمه الأمر", "anyone curious")));
        for i in 0..MAX_POINTS {
            let key = format!("{{point{}}}", i + 1);
            if out.contains(&key) {
                out = out.replace(&key, &self.point(i));
            }
        }
        if self.lang == Lang::En {
            capitalise_first(&out)
        } else {
            out
        }
    }

    /// How many points the script lists: the person's, at least `min`.
    fn count(&self, min: usize, max: usize) -> usize {
        self.points.len().clamp(min, max)
    }
}

fn capitalise_first(text: &str) -> String {
    let mut c = text.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn beat(kind: BeatKind, spoken: String, on_screen: String) -> Beat {
    Beat { kind, spoken, on_screen }
}

/// Whether a topic starts with its own count: "3 tips for…", "٥ أفكار…".
fn counts_itself(topic: &str) -> bool {
    let mut words = topic.split_whitespace();
    let number: Option<u32> = words.next().and_then(|w| {
        w.chars().try_fold(0u32, |n, c| {
            let d = c.to_digit(10).or_else(|| ('٠'..='٩').position(|a| a == c).map(|d| d as u32))?;
            n.checked_mul(10)?.checked_add(d)
        })
    });
    number.is_some_and(|n| (2..=20).contains(&n)) && words.next().is_some()
}

/// Short words for the screen: up to six words of the line.
fn screen(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= 6 {
        text.trim().trim_end_matches(['.', '،', ',']).to_owned()
    } else {
        format!("{}…", words[..6].join(" ").trim_end_matches(['.', '،', ',']))
    }
}

const ORDINALS: [(&str, &str); 5] = [("أولًا", "First"), ("ثانيًا", "Second"), ("ثالثًا", "Third"), ("رابعًا", "Fourth"), ("خامسًا", "Fifth")];
const STEPS: [(&str, &str); 5] = [
    ("الخطوة الأولى", "Step one"),
    ("الخطوة الثانية", "Step two"),
    ("الخطوة الثالثة", "Step three"),
    ("الخطوة الرابعة", "Step four"),
    ("الخطوة الخامسة", "Step five"),
];

/// The body of a script (everything after the hook) for a format and length.
fn body(w: &Words, format: IdeaFormat, seconds: u32) -> Vec<Beat> {
    let long = seconds >= 30;
    let longest = seconds >= 60;
    let mut beats = Vec::new();
    let ord = |i: usize, table: &[(&str, &str); 5]| w.lang.pick(table[i].0, table[i].1).to_owned();
    match format {
        IdeaFormat::Explainer => {
            if long {
                let s = w.say("هذا هو {topic} بكلمات بسيطة.", "Here's {topic}, in plain words.");
                beats.push(beat(BeatKind::Problem, s, w.say("لماذا يهمك؟", "Why it matters")));
            }
            let s = w.say("ببساطة: {point1}.", "Simply put: {point1}.");
            beats.push(beat(BeatKind::Fix, s, screen(&w.point(0))));
            if long {
                let s = w.say("والأهم: {point2}.", "And the key part: {point2}.");
                beats.push(beat(BeatKind::Fix, s, screen(&w.point(1))));
            }
            if longest {
                let s = w.say("مثال بسيط: {point3}.", "A simple example: {point3}.");
                beats.push(beat(BeatKind::Proof, s, screen(&w.point(2))));
                let s = w.say("الخلاصة: {point1}.", "So, in short: {point1}.");
                beats.push(beat(BeatKind::Proof, s, w.say("الخلاصة", "In short")));
            }
        }
        IdeaFormat::QuickTips | IdeaFormat::HowTo => {
            let table = if format == IdeaFormat::HowTo { &STEPS } else { &ORDINALS };
            if longest {
                let s = if format == IdeaFormat::HowTo {
                    w.say("إذا أردت أن تبدأ في {topic}، اتبع هذه الخطوات.", "If you want to get started with {topic}, follow these steps.")
                } else {
                    w.say("هذه النصائح التي أنصح بها من يبدأ في {topic}.", "These are the tips I'd give anyone starting with {topic}.")
                };
                beats.push(beat(BeatKind::Problem, s, w.say("{topic}", "{topic}")));
            }
            let n = match seconds {
                0..=15 => w.count(2, 2),
                16..=30 => w.count(3, 3),
                _ => w.count(3, MAX_POINTS),
            };
            for i in 0..n {
                let s = format!("{}: {}.", ord(i, table), w.point(i));
                beats.push(beat(BeatKind::Fix, s, format!("{}. {}", i + 1, screen(&w.point(i)))));
            }
            if longest {
                let s = w.say("جرّبها واحدة واحدة، ولا تستعجل.", "Try them one at a time, no rush.");
                beats.push(beat(BeatKind::Proof, s, w.say("واحدة واحدة", "One at a time")));
            }
        }
        IdeaFormat::StoryTime => {
            let s = w.say("البداية: {point1}.", "It started like this: {point1}.");
            beats.push(beat(BeatKind::Problem, s, screen(&w.point(0))));
            let s = w.say("بعدها: {point2}.", "Then: {point2}.");
            beats.push(beat(BeatKind::Fix, s, screen(&w.point(1))));
            if long {
                let s = w.say("وما تعلمته: {point3}.", "What I learned: {point3}.");
                beats.push(beat(BeatKind::Proof, s, screen(&w.point(2))));
            }
            if longest {
                let s = w.say("هذه قصتي. ماذا كنت ستفعل مكاني؟", "That's my story. What would you have done?");
                beats.push(beat(BeatKind::Proof, s, w.say("ماذا كنت ستفعل؟", "What would you do?")));
            }
        }
        IdeaFormat::MyTake => {
            let s = w.say("رأيي في {topic}: {point1}.", "Here's what I think about {topic}: {point1}.");
            beats.push(beat(BeatKind::Problem, s, screen(&w.point(0))));
            let s = w.say("لماذا؟ {point2}.", "Why? {point2}.");
            beats.push(beat(BeatKind::Fix, s, screen(&w.point(1))));
            if long {
                let s = w.say("مثال: {point3}.", "For example: {point3}.");
                beats.push(beat(BeatKind::Proof, s, screen(&w.point(2))));
            }
            if longest {
                let s = w.say("قد لا تتفق معي، وهذا طبيعي. هذا رأيي أنا.", "You might not agree, and that's fine. This is just my view.");
                beats.push(beat(BeatKind::Proof, s, w.say("هذا رأيي", "Just my view")));
            }
        }
    }
    let cta = if format == IdeaFormat::MyTake && w.ending == w.lang.pick("تابعني للمزيد", "follow for more") {
        w.say("وأنت، ما رأيك؟ اكتبه في التعليقات.", "What do you think? Tell me in the comments.")
    } else {
        w.say("{ending}.", "{ending}.")
    };
    beats.push(beat(BeatKind::Cta, capitalise_first(&cta), screen(&cta)));
    beats
}

/// Hooks of one family for an idea: (spoken, on screen).
fn family_lines(w: &Words, family: HookFamily) -> Vec<(String, String)> {
    let n = w.points.len();
    let p = |ar: &str, en: &str, sar: &str, sen: &str| (w.say(ar, en), w.say(sar, sen));
    match family {
        HookFamily::Curiosity => vec![
            p("هذا ما لا يخبرك به أحد عن {topic}.", "Here's what nobody tells you about {topic}.", "ما لا يخبرك به أحد", "Nobody tells you this"),
            p("{topic} في أقل من دقيقة.", "{topic}, explained in under a minute.", "{topic} باختصار", "{topic} in short"),
            p("انتظر حتى تسمع النقطة الأخيرة عن {topic}.", "Wait for the last point about {topic}.", "انتظر النقطة الأخيرة", "Wait for the last one"),
        ],
        HookFamily::DirectAddress => {
            let mut lines = Vec::new();
            if w.audience.is_some() {
                lines.push(p(
                    "إذا كنت من {audience}، هذا الفيديو لك.",
                    "If you're one of the {audience}, this one's for you.",
                    "إلى {audience}",
                    "For {audience}",
                ));
            }
            lines.push(p("قبل أن تبدأ في {topic}، اسمع هذا.", "Before you start with {topic}, hear this.", "قبل أن تبدأ", "Before you start"));
            lines.push(p("احفظ هذا الفيديو إذا كان {topic} يهمك.", "Save this if {topic} matters to you.", "احفظه لوقت الحاجة", "Save this for later"));
            lines
        }
        HookFamily::Problem => vec![
            p("تفكر في {topic}؟ شاهد هذا أولًا.", "Thinking about {topic}? Watch this first.", "شاهد هذا أولًا", "Watch this first"),
            p("محتار في {topic}؟ ابدأ من هنا.", "Stuck on {topic}? Start here.", "ابدأ من هنا", "Start here"),
        ],
        HookFamily::Claim => {
            // The count is the person's own points; Arabic says two with the dual.
            // A topic that already counts ("3 tips for…") is not counted twice.
            if counts_itself(&w.topic) {
                return vec![p("إليك {topic}.", "Here are {topic}.", "{topic}", "{topic}"), p("جرّب {topic}.", "Try these {topic}.", "{topic}", "{topic}")];
            }
            let (ar, en) = match n {
                2 => ("{topic}: أهم نقطتين تحتاج معرفتهما.".to_owned(), "2 things to know about {topic}.".to_owned()),
                3.. => (format!("{{topic}}: أهم {} نقاط تحتاج معرفتها.", arabic_number(n)), format!("{n} things to know about {{topic}}.")),
                _ => ("ما تحتاج معرفته عن {topic}.".to_owned(), "What to know about {topic}.".to_owned()),
            };
            vec![
                p(&ar, &en, "ما تحتاج معرفته", "What to know"),
                p("أسهل طريقة لتبدأ في {topic}.", "The easiest way to start with {topic}.", "أسهل بداية", "The easy start"),
            ]
        }
        HookFamily::Scenario => vec![
            p("دعني أحكي لك ما حصل معي في {topic}.", "Let me tell you what happened with {topic}.", "ما حصل معي", "What happened"),
            p("قصتي مع {topic}، باختصار.", "My story with {topic}, in short.", "قصتي باختصار", "My story, in short"),
        ],
        HookFamily::Contrarian => vec![
            p("رأي قد لا يعجبك عن {topic}.", "An opinion about {topic} you might not like.", "رأي قد لا يعجبك", "You might not like this"),
            p("أرى {topic} بشكل مختلف، وهذا السبب.", "I see {topic} differently, and here's why.", "أراها بشكل مختلف", "I see it differently"),
        ],
        // Never used for ideas: reactions, third-person stories and before-after need real events we can't know.
        HookFamily::Reaction | HookFamily::ThirdPerson | HookFamily::BeforeAfter => Vec::new(),
    }
}

/// "٣" for 3.
fn arabic_number(n: usize) -> String {
    n.to_string().chars().map(|c| char::from_u32(0x0660 + c.to_digit(10).unwrap_or(0)).unwrap_or(c)).collect()
}

fn first_shot(lang: Lang, voice: IdeaVoice, family: HookFamily) -> String {
    match voice {
        IdeaVoice::TextOnly => lang.pick("كلمات الافتتاحية كبيرة على خلفية واضحة.", "The hook's words, big, on a plain background.").into(),
        IdeaVoice::VoiceOnly => {
            lang.pick("لقطة قريبة لشيء يخص الفكرة، والصوت يبدأ فورًا.", "A close shot of something about the idea; the voice starts at once.").into()
        }
        IdeaVoice::Face => match family {
            HookFamily::Scenario => lang.pick("وجهك قريب من الكاميرا، كأنك تحكي لصديق.", "Your face close, as if telling a friend.").into(),
            _ => lang
                .pick("وجهك قريب من الكاميرا، والجوال طولي، وضوء النافذة أمامك.", "Your face close to the camera, phone upright, window light in front.")
                .into(),
        },
    }
}

fn idea_hooks(w: &Words, brief: &IdeaBrief, format: IdeaFormat, lang: Lang) -> Vec<Hook> {
    let mut families: Vec<HookFamily> = format.families().to_vec();
    for f in [HookFamily::Curiosity, HookFamily::DirectAddress, HookFamily::Problem, HookFamily::Claim] {
        if !families.contains(&f) {
            families.push(f);
        }
    }
    let pools: Vec<Vec<Hook>> = families
        .iter()
        .map(|f| {
            family_lines(w, *f)
                .into_iter()
                .enumerate()
                .map(|(i, (spoken, on_screen))| Hook {
                    id: format!("idea-{}-{}", f.id(), i + 1),
                    family: *f,
                    spoken,
                    on_screen,
                    first_shot: first_shot(lang, brief.voice, *f),
                })
                .collect()
        })
        .collect();
    // Round the families so the five hooks come from at least three.
    let mut out = Vec::new();
    let mut at = vec![0usize; pools.len()];
    'fill: loop {
        let mut added = false;
        for (k, pool) in pools.iter().enumerate() {
            if out.len() >= crate::plan::HOOKS_PER_ANGLE {
                break 'fill;
            }
            if let Some(h) = pool.get(at[k]) {
                out.push(h.clone());
                at[k] += 1;
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    out
}

fn shots(lang: Lang, voice: IdeaVoice, script: &Script) -> Vec<Shot> {
    let tip = match voice {
        IdeaVoice::Face => lang.pick("صوّر كل جزء لقطة قصيرة لوحده.", "Film each part as its own short take."),
        IdeaVoice::VoiceOnly => lang.pick("سجّل صوتك أولًا، ثم صوّر لقطات تناسب كل جزء.", "Record your voice first, then film clips that fit each part."),
        IdeaVoice::TextOnly => lang.pick("لا تصوير: الكلمات على الشاشة والصوت يقرأها.", "No filming: the words go on screen and a voice reads them."),
    };
    script
        .beats
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let what = match (voice, b.kind) {
                (IdeaVoice::TextOnly, _) => format!("{} «{}»", lang.pick("بطاقة:", "Card:"), b.on_screen),
                (IdeaVoice::Face, BeatKind::Hook) => lang.pick("وجهك قريب، تبدأ بالكلام فورًا.", "Your face close, talking from the first second.").into(),
                (IdeaVoice::Face, BeatKind::Cta) => lang.pick("وجهك، مع ابتسامة، وأشر للأسفل.", "Your face, smiling, pointing down.").into(),
                (IdeaVoice::Face, _) => lang.pick("وجهك، أو يداك تُريان ما تقوله.", "Your face, or your hands showing what you say.").into(),
                (IdeaVoice::VoiceOnly, _) => format!("{} {}", lang.pick("لقطة تُظهر:", "A clip that shows:"), b.on_screen),
            };
            Shot { id: format!("shot-{}", i + 1), beat: b.kind, what, tip: tip.into() }
        })
        .collect()
}

fn script_of(beats: Vec<Beat>, seconds: u32) -> Script {
    let words = beats.iter().map(|b| b.spoken.split_whitespace().count()).sum();
    Script { seconds, beats, words }
}

/// The plan: three ranked angles, each with a 15, 30 and 60 second script.
/// `lang` is the app's language (names, reasons, tips); the scripts follow
/// the brief's dialect.
pub fn idea_plan(brief: &IdeaBrief, lang: Lang) -> IdeaPlan {
    let w = Words::new(brief);
    let angles = ranked_idea_formats(brief)
        .into_iter()
        .map(|format| {
            let hooks = idea_hooks(&w, brief, format, lang);
            let scripts: Vec<Script> = [15, 30, 60]
                .into_iter()
                .map(|seconds| {
                    let mut beats = Vec::new();
                    if let Some(h) = hooks.first() {
                        beats.push(beat(BeatKind::Hook, h.spoken.clone(), h.on_screen.clone()));
                    }
                    beats.extend(body(&w, format, seconds));
                    script_of(beats, seconds)
                })
                .collect();
            let shots = shots(lang, brief.voice, &scripts[1]);
            IdeaAngle { id: format.id().into(), name: format.name(lang).into(), reason: format.reason(lang).into(), format, scripts, hooks, shots }
        })
        .collect();
    IdeaPlan { angles, script_language: brief.script_lang(), by: "rules".into() }
}

fn say(en: &str, ar: &str) -> Bilingual {
    Bilingual { en: en.into(), ar: ar.into() }
}

/// Words that state a claim as fact: fine as the person's own point, not
/// when the script adds them.
const BIG_CLAIMS: &[&str] = &[
    "guaranteed",
    "100%",
    "proven",
    "studies show",
    "science says",
    "scientifically",
    "doctors recommend",
    "everyone agrees",
    "always works",
    "never fails",
    "مضمون",
    "مثبت علميا",
    "اثبتت الدراسات",
    "الدراسات تقول",
    "العلم يقول",
    "ينصح الاطباء",
    "الكل متفق",
    "دائما ينجح",
];

/// Testimonial phrasing: someone else vouching, which Qassa can't know.
const TESTIMONIAL: &[&str] = &[
    "my followers say",
    "people tell me",
    "everyone told me",
    "my friend said",
    "customers say",
    "reviews say",
    "متابعيني يقولون",
    "الناس يقولون لي",
    "صديقي قال",
    "العملاء يقولون",
];

/// The idea check: "[…]" left to fill in (must fix), and numbers, big
/// claims or testimonials the person's own points don't back (check).
pub fn idea_check(brief: &IdeaBrief, script: &Script) -> Vec<Issue> {
    let own = fold(&normalize_digits(&format!("{} {} {}", brief.topic, brief.points.join(" "), brief.audience.clone().unwrap_or_default())));
    let own_numbers: Vec<String> = numbers(&own);
    let mut out = Vec::new();
    for (i, b) in script.beats.iter().enumerate() {
        let text = fold(&normalize_digits(&b.spoken));
        if b.spoken.contains('[') && b.spoken.contains(']') {
            out.push(Issue {
                code: "fillIn".into(),
                blocks: true,
                text: say("Fill in the part in [ ] with your own words.", "اكتب الجزء الذي بين [ ] بكلماتك."),
                beat: Some(i),
                hook_id: None,
            });
        }
        if numbers(&text).iter().any(|n| !own_numbers.contains(n)) && b.kind != BeatKind::Hook {
            out.push(Issue {
                code: "unsupportedNumber".into(),
                blocks: false,
                text: say("This number isn't in your points. Check it, or say where it comes from.", "هذا الرقم ليس في أفكارك. تأكد منه أو اذكر مصدره."),
                beat: Some(i),
                hook_id: None,
            });
        }
        if BIG_CLAIMS.iter().any(|c| text.contains(&fold(c)) && !own.contains(&fold(c))) {
            out.push(Issue {
                code: "bigClaim".into(),
                blocks: false,
                text: say(
                    "This says it as a fact for everyone. Say where it comes from, or say it as your own view.",
                    "هذا يقدّم الكلام كحقيقة للجميع. اذكر مصدره أو قله كرأي شخصي.",
                ),
                beat: Some(i),
                hook_id: None,
            });
        }
        if TESTIMONIAL.iter().any(|c| text.contains(&fold(c))) {
            out.push(Issue {
                code: "testimonial".into(),
                blocks: true,
                text: say("Only say what others told you if it really happened, and you can show it.", "لا تنقل كلام الآخرين إلا إذا حصل فعلًا وتستطيع إثباته."),
                beat: Some(i),
                hook_id: None,
            });
        }
    }
    out
}

/// Runs of digits in text, such as "24" and "3".
fn numbers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brief(lang: Lang) -> IdeaBrief {
        let mut b = IdeaBrief::for_lang(lang);
        b.topic = "filming with your phone".into();
        b.points = vec!["face the window".into(), "hold the phone upright".into(), "say the hook in the first second".into()];
        b.goal = Some(IdeaGoal::List);
        b
    }

    fn all_text(plan: &IdeaPlan) -> String {
        plan.angles
            .iter()
            .flat_map(|a| {
                a.scripts
                    .iter()
                    .flat_map(|s| s.beats.iter().map(|b| format!("{} {}", b.spoken, b.on_screen)))
                    .chain(a.hooks.iter().map(|h| format!("{} {}", h.spoken, h.on_screen)))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn questions_ask_only_for_what_is_missing() {
        let b = IdeaBrief::for_lang(Lang::En);
        let ids: Vec<String> = idea_questions(&b, Lang::En).into_iter().map(|q| q.id).collect();
        assert_eq!(ids, vec!["topic", "goal", "points", "audience", "ending"]);
        let full = brief(Lang::En);
        let ids: Vec<String> = idea_questions(&full, Lang::En).into_iter().map(|q| q.id).collect();
        assert_eq!(ids, vec!["audience", "ending"]);
        let mut answered = full.clone();
        idea_answer(&mut answered, "audience", "");
        idea_answer(&mut answered, "ending", "save this for later");
        assert!(idea_questions(&answered, Lang::En).is_empty());
        assert_eq!(answered.ending.as_deref(), Some("save this for later"));
        let ar = idea_questions(&IdeaBrief::for_lang(Lang::Ar), Lang::Ar);
        assert_eq!(ar[0].text, "ما فكرة الفيديو؟");
    }

    #[test]
    fn answers_fill_the_brief() {
        let mut b = IdeaBrief::default();
        idea_answer(&mut b, "topic", "  Saving money ");
        idea_answer(&mut b, "goal", "Tips or steps");
        idea_answer(&mut b, "points", "- Pay yourself first.\n\n• Track one week, \nCook at home\n4\n5\n6");
        idea_answer(&mut b, "voice", "textOnly");
        idea_answer(&mut b, "dialect", "english");
        assert_eq!(b.topic, "Saving money");
        assert_eq!(b.goal, Some(IdeaGoal::List));
        assert_eq!(b.points, vec!["Pay yourself first", "Track one week", "Cook at home", "4", "5"]);
        assert_eq!(b.voice, IdeaVoice::TextOnly);
        idea_answer(&mut b, "goal", "قصة حصلت لي");
        assert_eq!(b.goal, Some(IdeaGoal::Story));
    }

    #[test]
    fn the_plan_has_three_angles_with_15_30_and_60_second_scripts_and_five_hooks() {
        let plan = idea_plan(&brief(Lang::En), Lang::En);
        assert_eq!(plan.by, "rules");
        let ids: Vec<&str> = plan.angles.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["quickTips", "howTo", "explainer"]);
        for a in &plan.angles {
            let lengths: Vec<u32> = a.scripts.iter().map(|s| s.seconds).collect();
            assert_eq!(lengths, vec![15, 30, 60]);
            assert_eq!(a.hooks.len(), 5, "{}", a.id);
            let families: std::collections::HashSet<_> = a.hooks.iter().map(|h| h.family).collect();
            assert!(families.len() >= 3);
            assert_eq!(a.scripts[0].beats[0].kind, BeatKind::Hook);
            assert_eq!(a.scripts[0].beats.last().unwrap().kind, BeatKind::Cta);
            // Longer scripts say more.
            assert!(
                a.scripts[0].words < a.scripts[1].words && a.scripts[1].words < a.scripts[2].words,
                "{}: {:?}",
                a.id,
                a.scripts.iter().map(|s| s.words).collect::<Vec<_>>()
            );
            assert_eq!(a.shots.len(), a.scripts[1].beats.len());
        }
        let tips = &plan.angles[0].scripts[1];
        let said: Vec<&str> = tips.beats.iter().map(|b| b.spoken.as_str()).collect();
        assert!(said.contains(&"First: face the window."), "{said:?}");
        assert!(said.contains(&"Third: say the hook in the first second."));
        // The "3 things" hook counts the person's own points.
        assert!(all_text(&plan).contains("3 things to know about filming with your phone."));
        // No audience given: no "for {audience}" hook.
        assert!(!all_text(&plan).contains("one of the"));
    }

    #[test]
    fn missing_points_are_left_for_the_person_and_the_check_says_so() {
        let mut b = brief(Lang::En);
        b.points.truncate(1);
        let plan = idea_plan(&b, Lang::En);
        let script = &plan.angles[0].scripts[1];
        let text: String = script.beats.iter().map(|x| x.spoken.clone()).collect::<Vec<_>>().join(" ");
        assert!(text.contains("[your second point]"), "{text}");
        let issues = idea_check(&b, script);
        assert!(issues.iter().any(|i| i.code == "fillIn" && i.blocks));
        // With every point given, nothing is left to fill in.
        let full = idea_plan(&brief(Lang::En), Lang::En);
        assert!(idea_check(&brief(Lang::En), &full.angles[0].scripts[1]).is_empty());
    }

    #[test]
    fn arabic_scripts_use_the_persons_words() {
        let mut b = IdeaBrief::for_lang(Lang::Ar);
        b.topic = "التصوير بالجوال".into();
        b.points = vec!["قف أمام النافذة".into(), "امسك الجوال بشكل طولي".into()];
        b.goal = Some(IdeaGoal::Teach);
        let plan = idea_plan(&b, Lang::Ar);
        assert_eq!(plan.script_language, Lang::Ar);
        assert_eq!(plan.angles[0].name, "شرح مبسّط");
        let s = &plan.angles[0].scripts[0];
        assert!(s.beats.iter().any(|x| x.spoken == "ببساطة: قف أمام النافذة."), "{:?}", s.beats);
        let text = all_text(&plan);
        assert!(text.contains("التصوير بالجوال: أهم نقطتين تحتاج معرفتهما."), "{text}");
        assert!(text.contains("[فكرتك الثالثة]"));
        assert!(!text.contains('{'));
    }

    #[test]
    fn no_hook_tells_a_story_qassa_cannot_know() {
        for goal in [IdeaGoal::Teach, IdeaGoal::List, IdeaGoal::Story, IdeaGoal::Opinion] {
            let mut b = brief(Lang::En);
            b.goal = Some(goal);
            let plan = idea_plan(&b, Lang::En);
            for a in &plan.angles {
                assert!(a.hooks.iter().all(|h| !matches!(h.family, HookFamily::ThirdPerson | HookFamily::Reaction | HookFamily::BeforeAfter)));
            }
            let text = all_text(&plan).to_lowercase();
            for bad in ["my friend", "followers say", "studies show", "guaranteed", "changed my life"] {
                assert!(!text.contains(bad), "{goal:?}: {bad}");
            }
        }
    }

    #[test]
    fn the_check_flags_numbers_claims_and_testimonials_not_from_the_person() {
        let b = brief(Lang::En);
        let script = Script {
            seconds: 15,
            beats: vec![
                Beat { kind: BeatKind::Fix, spoken: "This works 100% of the time, studies show.".into(), on_screen: String::new() },
                Beat { kind: BeatKind::Proof, spoken: "My followers say it doubled their views in 7 days.".into(), on_screen: String::new() },
                Beat { kind: BeatKind::Proof, spoken: "Face the window.".into(), on_screen: String::new() },
            ],
            words: 0,
        };
        let codes: Vec<(String, Option<usize>)> = idea_check(&b, &script).into_iter().map(|i| (i.code, i.beat)).collect();
        assert!(codes.contains(&("unsupportedNumber".into(), Some(0))));
        assert!(codes.contains(&("bigClaim".into(), Some(0))));
        assert!(codes.contains(&("testimonial".into(), Some(1))));
        assert!(codes.contains(&("unsupportedNumber".into(), Some(1))));
        assert!(!codes.iter().any(|(_, beat)| *beat == Some(2)));
        // A number the person gave is theirs to say.
        let mut own = b.clone();
        own.points.push("post at 7 pm".into());
        let s = Script { seconds: 15, beats: vec![Beat { kind: BeatKind::Fix, spoken: "Post at ٧ pm.".into(), on_screen: String::new() }], words: 0 };
        assert!(idea_check(&own, &s).is_empty());
    }

    #[test]
    fn text_only_videos_get_cards_not_filming_tips() {
        let mut b = brief(Lang::En);
        b.voice = IdeaVoice::TextOnly;
        let plan = idea_plan(&b, Lang::En);
        assert!(plan.angles[0].shots.iter().all(|s| s.what.starts_with("Card:")));
        assert!(plan.angles[0].hooks[0].first_shot.contains("plain background"));
    }

    #[test]
    fn a_story_is_offered_only_when_the_person_has_one() {
        for goal in [None, Some(IdeaGoal::Teach), Some(IdeaGoal::List), Some(IdeaGoal::Opinion)] {
            for points in [0, 3] {
                let mut b = brief(Lang::En);
                b.goal = goal;
                b.points.truncate(points);
                assert!(!ranked_idea_formats(&b).contains(&IdeaFormat::StoryTime), "{goal:?} with {points} points");
                let text = all_text(&idea_plan(&b, Lang::En));
                assert!(!text.contains("It started like this") && !text.contains("What I learned"), "{goal:?}: {text}");
            }
        }
        let mut b = brief(Lang::En);
        b.goal = Some(IdeaGoal::Story);
        assert_eq!(ranked_idea_formats(&b)[0], IdeaFormat::StoryTime);
        // Nothing says the story is true for the person.
        for lang in [Lang::En, Lang::Ar] {
            let mut b = brief(lang);
            b.goal = Some(IdeaGoal::Story);
            let text = all_text(&idea_plan(&b, lang)).to_lowercase();
            assert!(!text.contains("true story") && !text.contains("قصة حقيقية"), "{text}");
        }
    }

    #[test]
    fn a_topic_that_counts_is_not_counted_twice() {
        assert!(counts_itself("3 tips for better sleep"));
        assert!(counts_itself("٥ أفكار للفطور"));
        assert!(!counts_itself("filming with your phone"));
        assert!(!counts_itself("5G phones"));
        assert!(!counts_itself("2026 trends"));
        assert!(!counts_itself("3"));
        let w = Words {
            lang: Lang::En,
            topic: "3 tips for better sleep".into(),
            audience: None,
            points: vec!["a".into(), "b".into(), "c".into()],
            ending: String::new(),
        };
        assert_eq!(family_lines(&w, HookFamily::Claim)[0].0, "Here are 3 tips for better sleep.");
    }
}
