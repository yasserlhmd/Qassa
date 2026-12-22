//! "Chat with Qassa": turning what someone types ("remove the pauses, make it
//! vertical and add Arabic captions") into a list of steps the editor already
//! knows how to do. Simple word rules understand the common asks in English
//! and Arabic straight away; anything they cannot place can go to a language
//! model (the built-in one or the person's own service), which may only
//! answer with the same steps. Nothing here edits: the app runs the steps,
//! each one an ordinary undoable edit.

use serde::{Deserialize, Serialize};

/// One thing to do, by name, with at most one setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl Step {
    fn new(tool: &str, value: Option<&str>) -> Step {
        Step { tool: tool.into(), value: value.map(str::to_owned) }
    }
}

/// What the request became.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Parts of the request nothing matched, in the person's words.
    pub unknown: Vec<String>,
    /// "rules" or "ai": who understood it, shown honestly.
    pub by: String,
}

/// Every tool, its setting, and a line for the model.
pub const TOOLS: &[(&str, &str, &str)] = &[
    ("takes", "", "remove bad takes (lines said twice: keep the last try)"),
    ("pauses", "", "remove long pauses"),
    ("fillers", "", "remove filler words like um, uh"),
    ("captions", "ar|en|auto", "add captions (subtitles) in this language"),
    ("translate", "en|ar|fr|es|de|tr|ur|fa|id|hi", "translate the captions into this language and show the translation"),
    ("captionStyle", "pop|boxed|yellow|animated", "change how captions look; animated = word by word with key words in colour and emoji"),
    ("vertical", "", "make it vertical 9:16 for Reels/TikTok/Shorts, following the face"),
    (
        "cleanVoice",
        "studio|natural|podcast",
        "clean up the voice: noise out, even loudness; studio = clear and close, natural = keeps the room, podcast = warm radio voice",
    ),
    ("music", "calm|chill|upbeat|inspiring|arabic|drums", "add original background music in this mood"),
    ("title", "the words", "put a hook title on screen at the start"),
    ("speak", "the words", "a voice reads these words aloud at the playhead (text to speech, Arabic or English)"),
    ("sfx", "", "add sound effects: a whoosh on each cut and a pop on each title"),
    ("duck", "", "turn the music down by itself whenever someone speaks (ducking)"),
    ("beatCut", "", "move the cuts between clips onto the beat of the music"),
    ("progressBar", "bottom|top", "a bar in the brand colour that fills as the video plays"),
    ("look", "warm|cool|vivid|soft|film|mono|auto|original", "change the colours"),
    ("speed", "0.5|0.75|1.25|1.5|2", "play the video faster or slower"),
    ("transitions", "fade|dip|none", "add a transition on every cut"),
    ("fadeIn", "", "fade in from black at the start"),
    ("fadeOut", "", "fade out to black at the end"),
    ("zoomIn", "", "slow zoom in on the clip at the playhead"),
    ("punchIn", "", "a quick punch-in zoom at the playhead"),
    ("autoZoom", "", "short zooms on numbers, questions and strong words all through the video"),
    ("background", "blur|black|white|green", "remove or blur what is behind the person"),
    ("greenScreen", "green|blue", "take out a green or blue screen filmed behind the person (chroma key)"),
    ("steady", "", "steady a shaky hand-held video (stabilize)"),
    ("shorts", "", "find short clips worth posting in a long video"),
    ("postKit", "", "write a title, a description, YouTube chapters and hashtags for posting the video"),
    ("cover", "", "make a cover picture (thumbnail) from the best frame with big words"),
    (
        "speedCurve",
        "slowMiddle|slowEnd|speedUp|bullet|off",
        "a smooth speed curve (speed ramp) on the clip at the playhead: slow motion in the middle, slow at the end, speeding up, or a fast-slow-fast bullet dip; off takes it away",
    ),
    ("move3d", "flip|swing|tiltBack|float", "move the clip at the playhead in 3D like a card: flip in, swing in, tilt back, or float"),
    (
        "colourStep",
        "sky|skin|greens|reds|shadows|highlights",
        "change the colour of one part of the picture only: bluer sky, warmer skin, richer plants, richer reds, lighter shadows, calmer bright parts",
    ),
    ("particles", "confetti|snow|sparkles|bubbles|rain|hearts|dust|embers", "particles over the video at the playhead for 3 seconds"),
    ("pin", "face|moving", "make the title at the playhead follow the face, or the moving thing under it"),
    ("group", "", "group the clips at the playhead into one clip (nested), to move or colour them together"),
    ("ungroup", "", "open a grouped clip back out into its clips"),
    ("plugin", "the plugin's name", "put an added effect (plugin) on the clip at the playhead, like Echo, Bit crusher, Poster or Old TV"),
    ("freeze", "", "hold the picture at the playhead for 2 seconds"),
    ("marker", "", "add a marker at the playhead"),
    ("export", "", "export the video as an MP4"),
    (
        "scene3d",
        "the words",
        "make or change a 3D scene with no filming: characters (woman, man, kids, robot; hijab, ghutra, colours) that talk and wave, objects, a place (office, majlis, desert...), a style (cartoon, clay, neon...)",
    ),
];

pub fn is_tool(name: &str) -> bool {
    TOOLS.iter().any(|(t, _, _)| *t == name)
}

/// Lower case, Arabic letters folded (أ إ آ → ا, ة → ه, ى → ي), no harakat or tatweel.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{064B}'..='\u{065F}').contains(c) && *c != '\u{0640}')
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            '،' | '؛' => ',',
            c => c,
        })
        .collect()
}

/// Splits a request into its asks: at commas, full stops, "and", "then", "ثم",
/// and an Arabic "و" joined to the next word.
fn clauses(text: &str) -> Vec<String> {
    let t = fold(text);
    let mut parts = Vec::new();
    for piece in t.split([',', '.', '\n', ';', '!', '?', '؟']) {
        let mut cur: Vec<&str> = Vec::new();
        for w in piece.split_whitespace() {
            let joiner = matches!(w, "and" | "then" | "also" | "plus" | "ثم" | "و" | "بعدين" | "وبعدين" | "كمان" | "وكمان");
            if joiner {
                if !cur.is_empty() {
                    parts.push(cur.join(" "));
                    cur.clear();
                }
                continue;
            }
            cur.push(w);
        }
        if !cur.is_empty() {
            parts.push(cur.join(" "));
        }
    }
    // "و" glued to an Arabic verb starts a new ask: "شيل السكتات واضف ترجمة".
    let mut out = Vec::new();
    for p in parts {
        let mut cur: Vec<String> = Vec::new();
        for w in p.split_whitespace() {
            let glued = w.starts_with('و') && w.chars().count() > 3 && ASK_VERBS.iter().any(|v| w[('و'.len_utf8())..].starts_with(v));
            if glued && !cur.is_empty() {
                out.push(cur.join(" "));
                cur.clear();
                cur.push(w['و'.len_utf8()..].to_owned());
            } else {
                cur.push(w.to_owned());
            }
        }
        if !cur.is_empty() {
            out.push(cur.join(" "));
        }
    }
    out.into_iter().filter(|c| !c.trim().is_empty()).collect()
}

/// Arabic verbs that start an ask (folded).
const ASK_VERBS: &[&str] = &[
    "اضف", "ضيف", "حط", "شيل", "احذف", "امسح", "خلي", "سوي", "اجعل", "حول", "غير", "صدر", "ابحث", "دور", "قرب", "ثبت", "نظف", "سرع", "بطئ", "اكتب", "ركب",
    "زيل", "ازل",
];

/// Languages by the words people use for them (folded), English then Arabic.
const LANGUAGE_WORDS: &[(&str, &[&str])] = &[
    ("en", &["english", "انجليزي", "انكليزي", "الانجليزي", "الانكليزي"]),
    ("ar", &["arabic", "عربي", "العربي"]),
    ("fr", &["french", "فرنسي", "الفرنسي"]),
    ("es", &["spanish", "اسباني", "الاسباني"]),
    ("de", &["german", "الماني"]),
    ("tr", &["turkish", "تركي", "التركي"]),
    ("ur", &["urdu", "اردو", "الاردو"]),
    ("fa", &["persian", "farsi", "فارسي", "الفارسي"]),
    ("id", &["indonesian", "اندونيسي", "الاندونيسي"]),
    ("hi", &["hindi", "هندي", "الهندي"]),
];

/// "translate it into French", "ترجم الكلام للانجليزي": the language asked
/// for, when the ask is to translate (not to caption in a language: in
/// Arabic, captions are also called ترجمة, so a target is needed).
fn translate_target(c: &str) -> Option<&'static str> {
    // Dubbing (a new voice in another language) is not something Qassa does.
    if !has(c, &["translat", "ترجم"]) || has(c, &["voice", "dub", "صوت", "دبلج"]) {
        return None;
    }
    LANGUAGE_WORDS.iter().find_map(|(code, words)| {
        let hit = words.iter().any(|w| {
            let bare = w.strip_prefix("ال").unwrap_or(w);
            ["to ", "into ", "in "].iter().any(|p| c.contains(&format!("{p}{w}")))
                || ["الى ", "الي ", "الى ال", "الي ال", "لل", "بال", "لـ"].iter().any(|p| c.contains(&format!("{p}{bare}")))
        });
        hit.then_some(*code)
    })
}

fn has(c: &str, words: &[&str]) -> bool {
    words.iter().any(|w| c.contains(w))
}

/// "Make it ready": what a talking video usually needs before posting, in
/// the order it runs (captions first, since cutting needs the words).
pub fn ready_steps() -> Vec<Step> {
    [
        ("captions", Some("auto")),
        ("takes", None),
        ("pauses", None),
        ("fillers", None),
        ("vertical", None),
        ("autoZoom", None),
        ("music", Some("calm")),
        ("title", None),
        ("progressBar", Some("bottom")),
    ]
    .into_iter()
    .map(|(tool, value)| Step::new(tool, value))
    .collect()
}

/// The steps the word rules find in one ask, if any.
fn rule(c: &str, original: &str) -> Vec<Step> {
    let mut out = Vec::new();
    let mut push = |tool: &str, value: Option<&str>| out.push(Step::new(tool, value));
    // "Write a description and hashtags": the post kit, not a title on screen.
    let post_kit = has(c, &["description", "hashtag", "chapters", "post kit", "youtube title", "وصف", "هاشتاق", "هاشتاج", "هشتاق", "وسوم", "فصول"]);
    let neg = has(c, &["remove", "delete", "cut", "get rid", "drop", "شيل", "احذف", "امسح", "زيل", "ازل", "قص"]);
    let pinned = has(c, &["follow", "pin the", "pin it", "pin title", "stick to", "track the", "tracking", "يتبع", "يلحق", "تتبع", "يمشي مع", "يتحرك مع"])
        && has(c, &["title", "text", "words", "label", "sticker", "face", "moving", "عنوان", "نص", "الكلام", "ملصق", "وجه", "يتحرك", "متحرك"])
        && !has(c, &["vertical", "طولي", "عمودي"]);

    if has(c, &["make it ready", "get it ready", "ready to post", "ready for posting", "finish it", "جهز", "جاهز للنشر"]) {
        out.extend(ready_steps());
        return out;
    }

    if has(c, &["take", "retake", "repeat", "said twice", "محاول", "مكرر", "اعاد", "الاعاده", "تكرار"]) {
        push("takes", None);
    }
    if has(c, &["pause", "silence", "gap", "سكت", "سكوت", "صمت", "فراغ", "وقف"]) && !has(c, &["playhead"]) {
        push("pauses", None);
    }
    // "um" and "uh" as words only: not inside "thumbnail" or "summary".
    let padded = format!(" {c} ");
    if has(c, &["filler", "hesitat", "تردد", "اممم", "امم", "اه "]) || has(&padded, &[" um ", " uh ", " ums ", " uhs "]) {
        push("fillers", None);
    }
    if let Some(to) = translate_target(c) {
        push("translate", Some(to));
    } else if has(c, &["caption", "subtitle", "ترجم", "كابشن", "سبتايتل", "نص على"]) {
        if has(c, &["animat", "word by word", "karaoke", "moving", "متحرك", "كلمه كلمه", "كلمه بكلمه", "كاريوكي"]) {
            push("captionStyle", Some("animated"));
        } else if has(c, &["style", "look", "yellow", "box", "pop", "شكل", "اصفر", "صندوق"]) {
            let v = if has(c, &["yellow", "اصفر"]) {
                "yellow"
            } else if has(c, &["box", "صندوق"]) {
                "boxed"
            } else {
                "pop"
            };
            push("captionStyle", Some(v));
        } else {
            let v = if has(c, &["arabic", "عربي"]) {
                "ar"
            } else if has(c, &["english", "انجليزي", "انكليزي"]) {
                "en"
            } else {
                "auto"
            };
            push("captions", Some(v));
        }
    }
    if has(c, &["vertical", "9:16", "reel", "tiktok", "tik tok", "portrait", "طولي", "عمودي", "ريلز", "ريل", "تيك توك", "شورتس"])
        && !has(c, &["find", "ابحث", "دور", "طلع"])
    {
        push("vertical", None);
    }
    let voice_style = if has(c, &["podcast", "radio", "بودكاست", "اذاع", "اذاعي"]) {
        Some("podcast")
    } else if has(c, &["studio", "ستوديو", "استوديو"]) {
        Some("studio")
    } else if has(c, &["natural voice", "keep the room", "صوت طبيعي"]) {
        Some("natural")
    } else {
        None
    };
    if voice_style.is_some() && has(c, &["voice", "sound", "صوت"]) {
        push("cleanVoice", voice_style);
    } else if has(c, &["clean", "noise", "denoise", "sound better", "نظف", "ضوضاء", "تشويش", "وضح الصوت"])
        && !has(c, &["music", "موسيق", "voice-over", "voiceover", "تعليق"])
    {
        push("cleanVoice", None);
    }
    let beat_cut = has(
        c,
        &[
            "to the beat",
            "on the beat",
            "with the beat",
            "beat sync",
            "sync to the music",
            "cuts to the music",
            "cut to the music",
            "علي الايقاع",
            "مع الايقاع",
            "علي الموسيقي",
            "مع الموسيقي",
            "علي النبض",
        ],
    );
    let add_music = has(c, &["add music", "add some music", "put music", "with music", "ضيف موسيق", "اضف موسيق", "حط موسيق", "ضع موسيق"]);
    let duck_only = has(
        c,
        &[
            "duck",
            "music down",
            "lower the music",
            "music quieter",
            "music too loud",
            "music is too loud",
            "وطي الموسيق",
            "خفض الموسيق",
            "الموسيقي عاليه",
            "الموسيقي عالي",
        ],
    ) && !add_music;
    if has(c, &["music", "song", "soundtrack", "موسيق", "اغنيه", "لحن"]) && (!beat_cut || add_music) && !duck_only {
        let moods = [
            ("calm", &["calm", "hadi", "هادي", "هاديه"][..]),
            ("chill", &["chill", "relax", "lofi", "lo-fi", "رايق", "استرخاء"][..]),
            ("upbeat", &["upbeat", "happy", "energ", "dance", "fast", "حماس", "مرح", "سريع", "طاقه"][..]),
            ("inspiring", &["inspir", "epic", "cinematic", "ملهم", "حماسي", "سينمائي"][..]),
            ("arabic", &["arabic", "oud", "عربي", "عود", "شرقي"][..]),
            ("drums", &["drum", "beat", "percussion", "طبل", "ايقاع", "دربك"][..]),
        ];
        let mood = moods.iter().find(|(_, w)| has(c, w)).map(|(m, _)| *m).unwrap_or("calm");
        push("music", Some(mood));
    }
    if has(
        c,
        &[
            "duck",
            "music down",
            "lower the music",
            "music quieter",
            "music too loud",
            "music is too loud",
            "وطي الموسيق",
            "خفض الموسيق",
            "الموسيقي عاليه",
            "الموسيقي عالي",
        ],
    ) {
        push("duck", None);
    }
    if has(c, &["progress bar", "progress line", "شريط التقدم", "شريط تقدم"]) {
        push("progressBar", Some(if has(c, &["top", "اعلي", "فوق"]) { "top" } else { "bottom" }));
    }
    if has(c, &["sound effect", "sfx", "whoosh", "swoosh", "مؤثرات صوت", "مؤثر صوت", "مؤثرات"]) {
        push("sfx", None);
    }
    if beat_cut {
        push("beatCut", None);
    }
    let speak = has(
        c,
        &[
            "read aloud",
            "read out",
            "read it aloud",
            "text to speech",
            "tts",
            "narrat",
            "voice say",
            "a voice that says",
            "اقرا بصوت",
            "صوت يقرا",
            "صوت يقول",
            "قراءه بصوت",
            "حول النص لصوت",
            "تعليق صوتي يقول",
        ],
    );
    if speak {
        let words = quoted(original).or_else(|| after_marker(original));
        push("speak", words.as_deref());
    } else if has(c, &["title", "hook", "headline", "text on", "عنوان", "هوك", "اكتب"])
        && !(post_kit && quoted(original).is_none())
        && !(pinned && quoted(original).is_none() && after_marker(original).is_none())
    {
        // The words after "saying"/":" or in quotes, else let the app write one.
        let words = quoted(original).or_else(|| after_marker(original));
        push("title", words.as_deref());
    }
    // A speed curve: slow motion in part of the clip, not the whole clip.
    let curve = has(
        c,
        &[
            "speed ramp",
            "speed curve",
            "ramp",
            "bullet time",
            "in the middle",
            "at the end",
            "gradually faster",
            "منحني السرعه",
            "منحني سرعه",
            "تسارع تدريجي",
            "في النص",
            "بالنص",
            "في الوسط",
            "في النهايه",
            "بالنهايه",
            "في الاخير",
        ],
    ) && has(c, &["speed", "slow", "fast", "ramp", "bullet", "سرع", "ابطا", "بطي", "منحني", "تسارع"])
        && (!has(c, &["fade", "تلاشي", "zoom", "زوم"]) || has(c, &["curve", "ramp", "منحني"]));
    if curve {
        let v = if neg && has(c, &["curve", "ramp", "منحني"]) {
            "off"
        } else if has(c, &["bullet", "fast-slow", "ramp"]) && !has(c, &["at the end", "in the middle", "النهايه", "الاخير", "النص", "الوسط"])
        {
            "bullet"
        } else if has(c, &["at the end", "في النهايه", "بالنهايه", "في الاخير"]) {
            "slowEnd"
        } else if has(c, &["gradually faster", "speeds up", "speed up", "تسارع", "يسرع"]) && !has(c, &["slow", "بطي", "ابطا"]) {
            "speedUp"
        } else if has(c, &["slow", "بطي", "ابطا", "in the middle", "النص", "الوسط"]) {
            "slowMiddle"
        } else {
            "bullet"
        };
        push("speedCurve", Some(v));
    }
    if has(c, &["3d", "3 d", "flip in", "swing in", "tilt back", "tilt it", "like a card", "ثلاثي الابعاد", "ثري دي", "كالبطاقه", "مثل البطاقه"])
    {
        let v = if has(c, &["flip", "قلب", "يقلب"]) {
            "flip"
        } else if has(c, &["swing", "يدخل", "تأرجح"]) {
            "swing"
        } else if has(c, &["tilt", "lean back", "مايل", "ميل"]) {
            "tiltBack"
        } else {
            "float"
        };
        push("move3d", Some(v));
    }
    let parts = [
        ("sky", &[" sky", "السما"][..]),
        ("skin", &["skin", "face colour", "face color", "بشره", "لون الوجه"][..]),
        ("greens", &["green plants", "plants", "grass", "trees", "greenery", "الزرع", "العشب", "الشجر", "النباتات", "الاخضر"][..]),
        ("reds", &["the reds", "red things", "reds", "الاحمر", "الحمرا"][..]),
        ("shadows", &["shadows", "dark parts", "darks", "الظلال", "الاماكن المظلمه", "الغامق"][..]),
        ("highlights", &["bright parts", "too bright", "الاماكن الساطعه", "الفاتح", "اللمعه"][..]),
    ];
    let part = parts.iter().find(|(_, w)| has(&format!(" {c}"), w)).map(|(p, _)| *p);
    let screen_words = has(c, &["green screen", "greenscreen", "chroma", "كروما", "شاشه خضرا"]);
    if let Some(p) = part.filter(|_| !screen_words && !has(c, &["caption", "ترجم", "background", "خلفيه"])) {
        push("colourStep", Some(p));
    }
    let kinds = [
        ("confetti", &["confetti", "كونفيتي", "قصاصات ملونه", "احتفال"][..]),
        ("snow", &["snow", "ثلج"][..]),
        ("sparkles", &["sparkle", "glitter", "twinkle", "لمعان", "بريق", "نجوم لامعه"][..]),
        ("bubbles", &["bubble", "فقاع"][..]),
        ("rain", &[" rain", "مطر"][..]),
        ("hearts", &["hearts", "قلوب"][..]),
        ("dust", &[" dust", "floating specks", "غبار"][..]),
        ("embers", &["embers", "sparks", "fire particles", "جمر", "شرار"][..]),
    ];
    if let Some((k, _)) = kinds.iter().find(|(_, w)| has(&format!(" {c}"), w)) {
        push("particles", Some(k));
    } else if has(c, &["particle", "جزيئات", "جسيمات"]) {
        push("particles", Some("sparkles"));
    }
    if pinned {
        push("pin", Some(if has(c, &["face", "وجه"]) { "face" } else { "moving" }));
    }
    if has(c, &["ungroup", "open the group", "unnest", "فك المجموعه", "فك التجميع", "فك الدمج"]) {
        push("ungroup", None);
    } else if has(
        &format!(" {c}"),
        &["group", " nest", "combine the clips", "combine clips", "جمع المقاطع", "اجمع المقاطع", "مجموعه واحده", "دمج المقاطع", "ادمج المقاطع"],
    ) {
        push("group", None);
    }
    let effects = [
        ("Echo", &["echo", "صدي"][..]),
        ("Bit crusher", &["bit crusher", "bitcrush", "crusher", "robot sound", "8-bit", "8 bit", "صوت روبوت", "صوت الي"][..]),
        ("Poster", &["poster", "posteriz", "comic", "بوستر", "كرتوني"][..]),
        ("Old TV", &["old tv", "scanline", "retro tv", "vhs", "تلفزيون قديم", "تلفاز قديم"][..]),
    ];
    let effect = effects.iter().find(|(_, w)| has(c, w)).map(|(n, _)| *n);
    if let Some(name) = effect {
        push("plugin", Some(name));
    } else if has(c, &["plugin", "بلقن", "بلجن", "الاضافه البرمجيه"]) {
        let words = quoted(original).or_else(|| after_marker(original));
        push("plugin", words.as_deref());
    }
    if has(
        c,
        &[
            "colour",
            "color",
            "look",
            "warm",
            "cool",
            "vivid",
            "film",
            "black and white",
            "mono",
            "bright",
            "الوان",
            "لون",
            "دافي",
            "بارد",
            "ابيض واسود",
            "ابيض و اسود",
            "سينمائي",
        ],
    ) && !has(c, &["caption", "ترجم"])
        && part.is_none()
        && effect.is_none()
    {
        let looks = [
            ("warm", &["warm", "دافي", "دافئ"][..]),
            ("cool", &["cool", "cold", "بارد"][..]),
            ("vivid", &["vivid", "bright", "pop", "زاهي", "حيوي"][..]),
            ("soft", &["soft", "ناعم"][..]),
            ("film", &["film", "cinema", "فيلم", "سينمائي"][..]),
            ("mono", &["black and white", "mono", "b&w", "ابيض واسود", "ابيض و اسود", "رمادي"][..]),
            ("original", &["original", "reset", "الاصلي"][..]),
        ];
        let v = looks.iter().find(|(_, w)| has(c, w)).map(|(l, _)| *l).unwrap_or("auto");
        if !(v == "film" && has(c, &["music", "موسيق"])) {
            push("look", Some(v));
        }
    }
    if has(c, &["faster", "speed up", "slower", "slow down", "slow motion", "سرع", "اسرع", "ابطا", "بطئ", "بطيء", "حركه بطيئه"])
        && !has(c, &["zoom", "قرب"])
        && !curve
    {
        let v = number(c).map(|n| n.to_string());
        let v = v.as_deref().unwrap_or(if has(c, &["slow", "ابطا", "بطئ", "بطيء"]) { "0.5" } else { "1.5" });
        push("speed", Some(v));
    }
    if has(c, &["transition", "انتقال"]) {
        let v = if neg {
            "none"
        } else if has(c, &["dip", "black", "اسود"]) {
            "dip"
        } else {
            "fade"
        };
        push("transitions", Some(v));
    }
    if has(c, &["fade in", "ظهور تدريجي", "يظهر تدريجي", "تلاشي في البدايه", "تلاشي بالبدايه"]) {
        push("fadeIn", None);
    }
    if has(c, &["fade out", "اختفاء تدريجي", "يختفي تدريجي", "تلاشي في النهايه", "تلاشي بالنهايه", "تلاشي في الاخير"])
    {
        push("fadeOut", None);
    }
    if has(c, &["auto zoom", "zooms", "zoom on", "key words", "زوم تلقائي", "تقريب تلقائي", "تقريبات"]) {
        push("autoZoom", None);
    } else if has(c, &["punch", "zoom in quick", "quick zoom", "تقريب سريع"]) {
        push("punchIn", None);
    } else if has(c, &["zoom", "ken burns", "قرب", "تقريب", "زووم"]) {
        push("zoomIn", None);
    }
    if has(c, &["stabili", "steady", "shaky", "shake", "wobbl", "ثبت الفيديو", "ثبت الصوره", "تثبيت", "اهتزاز", "مهزوز", "يهتز", "رجفه"])
    {
        push("steady", None);
    }
    let screen = has(c, &["green screen", "greenscreen", "blue screen", "chroma", "كروما", "شاشه خضرا", "شاشه زرقا", "الشاشه الخضرا", "الشاشه الزرقا"]);
    if screen {
        push("greenScreen", Some(if has(c, &["blue", "زرقا"]) { "blue" } else { "green" }));
    }
    if !screen && has(c, &["background", "behind me", "خلفيه", "الخلفيه", "ورا"]) {
        let v = if has(c, &["black", "اسود"]) {
            "black"
        } else if has(c, &["white", "ابيض"]) {
            "white"
        } else if has(c, &["green", "اخضر"]) {
            "green"
        } else {
            "blur"
        };
        push("background", Some(v));
    }
    if has(c, &["shorts", "short clip", "clips from", "best moment", "highlights", "مقاطع قصيره", "افضل اللحظات", "طلع مقاطع", "قصاصات"])
        && !has(c, &["make it vertical"])
    {
        push("shorts", None);
    }
    if post_kit {
        push("postKit", None);
    }
    if has(c, &["thumbnail", "cover", "ثمبنيل", "غلاف", "صوره مصغره", "كفر"]) {
        push("cover", None);
    }
    if has(c, &["freeze", "hold the frame", "still frame", "ثبت الصوره", "تجميد"]) {
        push("freeze", None);
    }
    if has(c, &["marker", "bookmark", "علامه"]) {
        push("marker", None);
    }
    if has(c, &["export", "save as mp4", "render", "صدر", "تصدير", "احفظ الفيديو"]) {
        push("export", None);
    }
    // "Find shorts" also matches "vertical" words; keep one.
    if out.iter().any(|s| s.tool == "shorts") {
        out.retain(|s| s.tool != "vertical" || has(c, &["vertical", "طولي", "عمودي"]));
    }
    out
}

fn quoted(text: &str) -> Option<String> {
    // Shared with the 3D scene words: apostrophes ("Lina's") stay in the line.
    qassa_stage::words::quoted(text)
}

fn after_marker(text: &str) -> Option<String> {
    for m in ["saying ", "that says ", ": ", "يقول ", "فيه "] {
        if let Some(a) = text.find(m) {
            let w: String = text[a + m.len()..].split([',', '.', '،']).next().unwrap_or("").trim().to_owned();
            if !w.is_empty() {
                return Some(w);
            }
        }
    }
    None
}

fn number(c: &str) -> Option<f32> {
    c.split(|ch: char| !(ch.is_ascii_digit() || ch == '.')).filter_map(|w| w.trim_end_matches('.').parse::<f32>().ok()).find(|n| (0.25..=4.0).contains(n))
}

/// What the word rules make of a request.
pub fn rules_plan(text: &str) -> Plan {
    let mut plan = Plan { by: "rules".into(), ..Plan::default() };
    for c in clauses(text) {
        let found = rule(&c, text);
        if found.is_empty() {
            // Small words alone ("please", "for me") are not asks.
            if c.split_whitespace().any(|w| w.chars().count() > 3 && !FILLER_WORDS.contains(&w)) {
                plan.unknown.push(c);
            }
            continue;
        }
        for s in found {
            if !plan.steps.contains(&s) {
                plan.steps.push(s);
            }
        }
    }
    order(&mut plan.steps);
    plan
}

/// Like [`rules_plan`], and 3D scenes too: words that ask for a scene or a
/// character (or, when the video already has a scene, words about what is
/// in it: "make her hijab red") become one "scene3d" step with those words.
/// Anything else in the request is read as usual.
pub fn rules_plan_with(text: &str, has_scene: bool) -> Plan {
    use qassa_stage::words::{asks_for_scene, is_scene_words};
    if !(asks_for_scene(text) || (has_scene && is_scene_words(text))) {
        return rules_plan(text);
    }
    let mut plan = Plan { by: "rules".into(), ..Plan::default() };
    let mut scene: Vec<String> = Vec::new();
    // The spoken line is kept whole (commas, apostrophes) and out of the scene words.
    let line = quoted(text);
    for c in clauses(&qassa_stage::words::without_quoted(text)) {
        if is_scene_words(&c) {
            // Words the character says are read aloud first, so the lips can follow them.
            let says = has(&c, &["saying", "says", "say ", "speaks", "talking about", "يقول", "تقول", "يتكلم", "تتكلم", "يحكي", "تحكي"]) || line.is_some();
            if (says || rule(&c, text).iter().any(|s| s.tool == "speak")) && !plan.steps.iter().any(|s| s.tool == "speak") {
                if let Some(words) = line.clone().or_else(|| after_marker(text)) {
                    plan.steps.push(Step::new("speak", Some(&words)));
                }
            }
            scene.push(c);
            continue;
        }
        let found = rule(&c, text);
        if found.is_empty() {
            if c.split_whitespace().any(|w| w.chars().count() > 3 && !FILLER_WORDS.contains(&w)) {
                plan.unknown.push(c);
            }
            continue;
        }
        for s in found {
            if !plan.steps.contains(&s) {
                plan.steps.push(s);
            }
        }
    }
    if !scene.is_empty() {
        plan.steps.push(Step::new("scene3d", Some(&scene.join(", "))));
    }
    plan.steps.dedup();
    order(&mut plan.steps);
    plan
}

const FILLER_WORDS: &[&str] = &["please", "thanks", "thank", "could", "would", "video", "this", "that", "لو", "سمحت", "ممكن", "الفيديو", "شكرا", "رجاء"];

/// Steps in a sensible order: cutting before captions (so captions match),
/// framing before music, export last.
pub fn order(steps: &mut [Step]) {
    let rank = |t: &str| match t {
        "takes" => 0,
        "pauses" => 1,
        "fillers" => 2,
        "speed" | "speedCurve" => 3,
        "cleanVoice" => 4,
        "vertical" => 5,
        "background" | "greenScreen" | "steady" => 6,
        "look" => 7,
        "colourStep" | "plugin" => 8,
        "move3d" => 9,
        "transitions" => 8,
        "zoomIn" | "punchIn" | "autoZoom" | "fadeIn" | "fadeOut" | "freeze" | "marker" => 9,
        "captions" => 10,
        "translate" => 11,
        "captionStyle" => 11,
        "title" => 12,
        "particles" => 12,
        "pin" => 13,
        "group" | "ungroup" => 16,
        "sfx" | "music" | "speak" => 13,
        // After the voice it lip-syncs to.
        "scene3d" => 14,
        "duck" => 14,
        "beatCut" => 14,
        "shorts" => 14,
        "postKit" | "cover" => 19,
        "export" => 20,
        _ => 15,
    };
    steps.sort_by_key(|s| rank(&s.tool));
}

/// The system and user messages for a language model.
pub fn messages(request: &str) -> (String, String) {
    let mut tools = String::new();
    for (name, value, what) in TOOLS {
        if value.is_empty() {
            tools.push_str(&format!("- {name}: {what}\n"));
        } else {
            tools.push_str(&format!("- {name} (value: {value}): {what}\n"));
        }
    }
    let system = format!(
        "You turn a video creator's request into steps for the Qassa video editor. The request may be in Arabic or English.\n\
         Use only these tools:\n{tools}\
         Answer with JSON only: {{\"steps\": [{{\"tool\": \"name\", \"value\": \"setting or omit\"}}], \"unknown\": [\"parts you cannot do\"]}}.\n\
         Leave out anything the tools cannot do and list it in unknown. Never invent tools."
    );
    (system, format!("Request: {request}"))
}

/// The same request in the built-in model's chat format.
pub fn prompt(request: &str) -> String {
    let (system, user) = messages(request);
    format!("<|im_start|>system\n{system}<|im_end|>\n<|im_start|>user\n{user} /no_think<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n")
}

/// A grammar that only lets the model write a plan with our tool names.
pub fn grammar() -> String {
    let names: Vec<String> = TOOLS.iter().map(|(t, _, _)| format!("\"\\\"{t}\\\"\"")).collect();
    format!(
        "root ::= \"{{\" ws \"\\\"steps\\\"\" ws \":\" ws \"[\" ws (step (ws \",\" ws step)*)? ws \"]\" ws \",\" ws \"\\\"unknown\\\"\" ws \":\" ws \"[\" ws (str (ws \",\" ws str)*)? ws \"]\" ws \"}}\"\n\
         step ::= \"{{\" ws \"\\\"tool\\\"\" ws \":\" ws tool (ws \",\" ws \"\\\"value\\\"\" ws \":\" ws str)? ws \"}}\"\n\
         tool ::= {}\n\
         str ::= \"\\\"\" ([^\"\\\\\\n] | \"\\\\\" [\"\\\\/nt])* \"\\\"\"\n\
         ws ::= [ \\t\\n]*\n",
        names.join(" | ")
    )
}

/// Reads a model's answer, keeping only known tools.
pub fn parse_plan(reply: &str) -> Plan {
    let text = reply.trim();
    let start = text.find('{').unwrap_or(0);
    let end = text.rfind('}').map(|e| e + 1).unwrap_or(text.len());
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        steps: Vec<Step>,
        #[serde(default)]
        unknown: Vec<String>,
    }
    let raw: Raw = serde_json::from_str(&text[start..end]).unwrap_or(Raw { steps: vec![], unknown: vec![] });
    let mut steps: Vec<Step> = Vec::new();
    for s in raw.steps.into_iter().filter(|s| is_tool(&s.tool)) {
        if !steps.contains(&s) {
            steps.push(s);
        }
    }
    order(&mut steps);
    Plan { steps, unknown: raw.unknown.into_iter().filter(|u| !u.trim().is_empty()).take(5).collect(), by: "ai".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools(text: &str) -> Vec<(String, Option<String>)> {
        rules_plan(text).steps.into_iter().map(|s| (s.tool, s.value)).collect()
    }
    fn t(tool: &str, value: Option<&str>) -> (String, Option<String>) {
        (tool.into(), value.map(str::to_owned))
    }

    #[test]
    fn english_request_in_one_line() {
        assert_eq!(
            tools("Remove the pauses, make it vertical and add Arabic captions and a hook saying Best coffee in Riyadh"),
            vec![t("pauses", None), t("vertical", None), t("captions", Some("ar")), t("title", Some("Best coffee in Riyadh"))]
        );
    }

    #[test]
    fn arabic_request() {
        assert_eq!(
            tools("شيل السكتات وكلمات التردد، وحط موسيقى عربية ثم صدر الفيديو"),
            vec![t("pauses", None), t("fillers", None), t("music", Some("arabic")), t("export", None)]
        );
        assert_eq!(tools("خليه طولي واضف ترجمة"), vec![t("vertical", None), t("captions", Some("auto"))]);
    }

    #[test]
    fn values_and_order() {
        assert_eq!(tools("export it, then make it 2x faster"), vec![t("speed", Some("2")), t("export", None)]);
        assert_eq!(tools("add a title and sound effects"), vec![t("title", None), t("sfx", None)]);
        assert_eq!(tools("ضيف مؤثرات صوتية"), vec![t("sfx", None)]);
        assert_eq!(tools("cut it to the beat"), vec![t("beatCut", None)]);
        assert_eq!(tools("sync the cuts to the music"), vec![t("beatCut", None)]);
        assert_eq!(tools("قص الفيديو على الإيقاع"), vec![t("beatCut", None)]);
        assert_eq!(tools("add music and cut on the beat"), vec![t("music", Some("calm")), t("beatCut", None)]);
        assert_eq!(tools("add a progress bar at the top"), vec![t("progressBar", Some("top"))]);
        assert_eq!(tools("حط شريط التقدم"), vec![t("progressBar", Some("bottom"))]);
        assert_eq!(tools("read aloud \"Welcome to my kitchen\""), vec![t("speak", Some("Welcome to my kitchen"))]);
        assert_eq!(tools("خلي صوت يقول «أهلاً بكم»"), vec![t("speak", Some("أهلاً بكم"))]);
        assert_eq!(tools("translate the captions to Arabic"), vec![t("translate", Some("ar"))]);
        assert_eq!(tools("translate it into french"), vec![t("translate", Some("fr"))]);
        assert_eq!(tools("ترجم الكلام للإنجليزي"), vec![t("translate", Some("en"))]);
        assert_eq!(tools("ترجمها إلى التركية"), vec![t("translate", Some("tr"))]);
        // Captions in a language are still captions.
        assert_eq!(tools("add arabic captions"), vec![t("captions", Some("ar"))]);
        assert_eq!(tools("أضف ترجمة"), vec![t("captions", Some("auto"))]);
        assert_eq!(tools("warm colours and upbeat music"), vec![t("look", Some("warm")), t("music", Some("upbeat"))]);
        assert_eq!(tools("blur the background"), vec![t("background", Some("blur"))]);
        assert_eq!(tools("remove the green screen background"), vec![t("greenScreen", Some("green"))]);
        assert_eq!(tools("key out the blue screen"), vec![t("greenScreen", Some("blue"))]);
        assert_eq!(tools("stabilize my shaky video"), vec![t("steady", None)]);
        assert_eq!(tools("الفيديو مهزوز، ثبته"), vec![t("steady", None)]);
        assert_eq!(tools("شيل الشاشة الخضراء"), vec![t("greenScreen", Some("green"))]);
        assert_eq!(tools("find shorts in this"), vec![t("shorts", None)]);
        assert_eq!(tools("write a description and hashtags for youtube"), vec![t("postKit", None)]);
        assert_eq!(tools("اكتب وصف وهاشتاقات للفيديو"), vec![t("postKit", None)]);
        assert_eq!(tools("make a thumbnail"), vec![t("cover", None)]);
        assert_eq!(tools("the music is too loud, duck it"), vec![t("duck", None)]);
        assert_eq!(tools("وطي الموسيقى لما أتكلم"), vec![t("duck", None)]);
        assert_eq!(tools("سوي غلاف للفيديو"), vec![t("cover", None)]);
    }

    #[test]
    fn what_it_cannot_do_is_kept_for_the_model() {
        let p = rules_plan("remove pauses and translate my voice into French dubbing");
        assert_eq!(p.steps.len(), 1);
        assert_eq!(p.unknown.len(), 1);
        assert!(rules_plan("please").unknown.is_empty());
    }

    #[test]
    fn the_suggestions_in_the_chat_panel_work() {
        assert_eq!(tools("Remove pauses and bad takes"), vec![t("takes", None), t("pauses", None)]);
        assert_eq!(tools("Make it vertical with captions"), vec![t("vertical", None), t("captions", Some("auto"))]);
        assert_eq!(tools("Add calm music and a fade out"), vec![t("fadeOut", None), t("music", Some("calm"))]);
        assert_eq!(tools("Clean up my voice"), vec![t("cleanVoice", None)]);
        assert_eq!(tools("احذف السكتات والمحاولات المكررة"), vec![t("takes", None), t("pauses", None)]);
        assert_eq!(tools("اجعله طولي مع ترجمة"), vec![t("vertical", None), t("captions", Some("auto"))]);
        assert_eq!(tools("أضف موسيقى هادئة وتلاشي في النهاية"), vec![t("fadeOut", None), t("music", Some("calm"))]);
        assert_eq!(tools("نظف صوتي"), vec![t("cleanVoice", None)]);
        assert_eq!(tools("make my voice sound like a podcast"), vec![t("cleanVoice", Some("podcast"))]);
        assert_eq!(tools("studio voice please"), vec![t("cleanVoice", Some("studio"))]);
        assert_eq!(tools("خلي صوتي مثل الاستوديو"), vec![t("cleanVoice", Some("studio"))]);
        assert_eq!(tools("add zooms on the key words"), vec![t("autoZoom", None)]);
        assert_eq!(tools("quick zoom here"), vec![t("punchIn", None)]);
        assert_eq!(tools("make the captions animated"), vec![t("captionStyle", Some("animated"))]);
        assert_eq!(tools("خل الترجمة كلمة كلمة"), vec![t("captionStyle", Some("animated"))]);
        let scene = rules_plan_with("make a 3D cartoon woman in a blue hijab saying \"welcome\", and add arabic captions", false);
        let tools: Vec<&str> = scene.steps.iter().map(|s| s.tool.as_str()).collect();
        assert!(tools.contains(&"scene3d") && tools.contains(&"speak") && tools.contains(&"captions"), "{tools:?}");
        assert!(tools.iter().position(|t| *t == "speak") < tools.iter().position(|t| *t == "scene3d"), "voice first: {tools:?}");
        let v = scene.steps.iter().find(|s| s.tool == "scene3d").and_then(|s| s.value.clone()).unwrap();
        assert!(v.contains("hijab"), "{v}");
        let edit = rules_plan_with("خليها بحجاب احمر", true);
        assert_eq!(edit.steps.iter().map(|s| s.tool.as_str()).collect::<Vec<_>>(), vec!["scene3d"]);
        assert!(rules_plan_with("خليها بحجاب احمر", false).steps.iter().all(|s| s.tool != "scene3d"), "no scene yet, no 3D words");
        assert_eq!(rules_plan_with("remove the pauses", true).steps[0].tool, "pauses");
        let ready: Vec<String> = rules_plan("make it ready to post").steps.into_iter().map(|s| s.tool).collect();
        assert_eq!(ready, ["takes", "pauses", "fillers", "vertical", "autoZoom", "captions", "title", "music", "progressBar"]);
        assert_eq!(rules_plan("جهزه للنشر").steps.len(), 9);
        let p = rules_plan("Add upbeat music and warm colours, then fade in at the start. Also dub it in French");
        assert_eq!(
            p.steps,
            vec![t("look", Some("warm")), t("fadeIn", None), t("music", Some("upbeat"))]
                .into_iter()
                .map(|(tool, value)| Step { tool, value })
                .collect::<Vec<_>>()
        );
        assert_eq!(p.unknown.len(), 1);
    }

    #[test]
    fn the_pro_tools_are_understood() {
        assert_eq!(tools("slow motion in the middle of this clip"), vec![t("speedCurve", Some("slowMiddle"))]);
        assert_eq!(tools("add a speed ramp"), vec![t("speedCurve", Some("bullet"))]);
        assert_eq!(tools("slow it down at the end"), vec![t("speedCurve", Some("slowEnd"))]);
        assert_eq!(tools("remove the speed curve"), vec![t("speedCurve", Some("off"))]);
        assert_eq!(tools("play it slower"), vec![t("speed", Some("0.5"))]);
        assert_eq!(tools("حركة بطيئة في النص"), vec![t("speedCurve", Some("slowMiddle"))]);
        assert_eq!(tools("flip it in 3D"), vec![t("move3d", Some("flip"))]);
        assert_eq!(tools("tilt back like a card"), vec![t("move3d", Some("tiltBack"))]);
        assert_eq!(tools("حرك المقطع ثلاثي الأبعاد"), vec![t("move3d", Some("float"))]);
        assert_eq!(tools("make the sky bluer"), vec![t("colourStep", Some("sky"))]);
        assert_eq!(tools("warmer skin colour"), vec![t("colourStep", Some("skin"))]);
        assert_eq!(tools("lighten the shadows"), vec![t("colourStep", Some("shadows"))]);
        assert_eq!(tools("خل السماء أزرق"), vec![t("colourStep", Some("sky"))]);
        assert_eq!(tools("warm colours"), vec![t("look", Some("warm"))]);
        assert_eq!(tools("add confetti"), vec![t("particles", Some("confetti"))]);
        assert_eq!(tools("أضف ثلج"), vec![t("particles", Some("snow"))]);
        assert_eq!(tools("adjust the volume"), vec![]);
        assert_eq!(tools("make the title follow my face"), vec![t("pin", Some("face"))]);
        assert_eq!(tools("pin the text to the moving car"), vec![t("pin", Some("moving"))]);
        assert_eq!(tools("خل العنوان يتبع الوجه"), vec![t("pin", Some("face"))]);
        assert_eq!(tools("group these clips"), vec![t("group", None)]);
        assert_eq!(tools("ungroup it"), vec![t("ungroup", None)]);
        assert_eq!(tools("an honest review"), vec![]);
        assert_eq!(tools("add an echo to my voice"), vec![t("plugin", Some("Echo"))]);
        assert_eq!(tools("old tv look"), vec![t("plugin", Some("Old TV"))]);
        assert_eq!(tools("use the plugin \"Glow\""), vec![t("plugin", Some("Glow"))]);
        let mut all: Vec<String> =
            tools("add slow motion in the middle, make the sky bluer, add confetti, add an echo and make the title follow the moving square")
                .into_iter()
                .map(|(t, _)| t)
                .collect();
        all.sort();
        assert_eq!(all, ["colourStep", "particles", "pin", "plugin", "speedCurve"]);
        assert_eq!(tools("add a title saying Hello and make it follow the moving ball").last(), Some(&t("pin", Some("moving"))));
    }

    #[test]
    fn model_answers_are_checked() {
        let p = parse_plan("Sure! {\"steps\":[{\"tool\":\"export\"},{\"tool\":\"vertical\"},{\"tool\":\"hack\"}],\"unknown\":[\"dub it\"]}");
        assert_eq!(p.steps.iter().map(|s| s.tool.as_str()).collect::<Vec<_>>(), ["vertical", "export"]);
        assert_eq!(p.unknown, ["dub it"]);
        assert_eq!(p.by, "ai");
        assert!(grammar().contains("\\\"vertical\\\""));
    }

    #[test]
    fn an_apostrophe_stays_in_a_line_in_single_quotes() {
        let plan = rules_plan_with("a cartoon woman in a cafe saying 'Welcome to Lina's coffee'", false);
        let speak = plan.steps.iter().find(|s| s.tool == "speak").and_then(|s| s.value.clone());
        assert_eq!(speak.as_deref(), Some("Welcome to Lina's coffee"));
        let scene = plan.steps.iter().find(|s| s.tool == "scene3d").and_then(|s| s.value.clone()).unwrap();
        assert!(!scene.contains("lina"), "the line is not scene words: {scene}");
        // Curly quotes and a comma inside the line too.
        let plan = rules_plan_with("a 3D man saying ‘Hi, it’s Omar’s shop’", false);
        let speak = plan.steps.iter().find(|s| s.tool == "speak").and_then(|s| s.value.clone());
        assert_eq!(speak.as_deref(), Some("Hi, it’s Omar’s shop"));
        // Titles read the same way.
        assert_eq!(tools("add a title 'Lina's coffee'"), vec![t("title", Some("Lina's coffee"))]);
    }

    /// The chat's "/" menu and its suggestions send these words: each must
    /// give its own tool, in both languages, with nothing left over.
    #[test]
    fn every_ready_made_request_is_understood() {
        #[derive(Deserialize)]
        struct Ready {
            id: String,
            tool: String,
            en: String,
            ar: String,
            #[serde(default)]
            fill: bool,
        }
        let all: Vec<Ready> = serde_json::from_str(include_str!("../../../apps/desktop/src/slashRequests.json")).unwrap();
        for r in all {
            for words in [&r.en, &r.ar] {
                let words = if r.fill { format!("{words}Hello") } else { words.clone() };
                let plan = rules_plan(&words);
                assert!(plan.steps.iter().any(|s| s.tool == r.tool), "{}: {words:?} gave {:?}", r.id, plan.steps);
                assert!(plan.unknown.is_empty(), "{}: {words:?} left {:?}", r.id, plan.unknown);
            }
        }
    }
}
