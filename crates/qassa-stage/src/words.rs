//! Scenes from plain words, in Arabic or English: "a woman in a blue hijab
//! at a desk with a laptop, office, cartoon", "رجل بشماغ وثوب في الصحراء
//! يلوح". Word rules understand people, what they wear, colours, objects,
//! places, styles, the camera and gestures, and change a scene step by step
//! ("make her hijab red", "شيل النبتة"). Anything they cannot place is
//! returned in the person's words, so the app can say so honestly.

use crate::places::PLACES;
use crate::props::PROPS;
use qassa_timeline::{CameraMove, Figure, FigureKind, FigureLook, Gesture, HairStyle, HeadCover, Id, Move, Prop, Shot, Stage, StageStyle, Time};

/// What a request did to the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Understood {
    pub stage: Stage,
    /// Words that asked for something Qassa does not have (for example an
    /// object not in the built-in set), as typed.
    pub unknown: Vec<String>,
    /// True when anything changed.
    pub changed: bool,
}

/// Lower case, Arabic letters folded (أ إ آ → ا, ة → ه, ى → ي), no harakat.
pub fn fold(text: &str) -> String {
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

const COLOURS: &[(&str, &[&str])] = &[
    ("#d93a3a", &["red", "احمر", "حمرا", "حمراء"]),
    ("#2f5fb3", &["blue", "ازرق", "زرقا", "زرقاء"]),
    ("#1f2f5a", &["navy", "dark blue", "كحلي"]),
    ("#3c9a52", &["green", "اخضر", "خضرا", "خضراء"]),
    ("#f2c230", &["yellow", "اصفر", "صفرا", "صفراء"]),
    ("#f08a2e", &["orange", "برتقالي"]),
    ("#8a4fc4", &["purple", "violet", "بنفسجي", "موف"]),
    ("#ef7fae", &["pink", "وردي", "زهري"]),
    ("#1d1d22", &["black", "اسود", "سودا", "سوداء"]),
    ("#f4f4f2", &["white", "ابيض", "بيضا", "بيضاء"]),
    ("#8c8f96", &["grey", "gray", "رمادي"]),
    ("#7b4f32", &["brown", "بني"]),
    ("#d9c6a5", &["beige", "بيج"]),
    ("#d4af37", &["gold", "golden", "ذهبي"]),
    ("#2bb3a8", &["teal", "turquoise", "تركوازي", "فيروزي"]),
    ("#7a1f2b", &["maroon", "burgundy", "عنابي"]),
];

const SKINS: &[(&str, &[&str])] = &[
    ("#f3d2bd", &["fair skin", "light skin", "pale", "بشره فاتحه", "بيضاء البشره", "ابيض البشره"]),
    ("#e0ac8a", &["medium skin", "wheat", "حنطي", "قمحي", "حنطيه", "قمحيه"]),
    ("#b7835e", &["tan skin", "tanned", "brown skin", "اسمراني", "سمراء", "اسمر"]),
    ("#7a4d33", &["dark skin", "black skin", "بشره داكنه", "داكن البشره", "بشره سمراء"]),
];

const HAIRS: &[(&str, &[&str])] = &[
    ("#e3c27a", &["blonde", "blond", "اشقر", "شقرا", "شقراء"]),
    ("#1b1512", &["black hair", "شعر اسود"]),
    ("#5a3a26", &["brown hair", "شعر بني"]),
    ("#b4532a", &["red hair", "ginger", "شعر احمر"]),
    ("#bdbdbd", &["grey hair", "gray hair", "white hair", "شايب", "شعر ابيض", "شعر رمادي"]),
];

fn has(c: &str, words: &[&str]) -> bool {
    words.iter().any(|w| contains_word(c, w))
}

/// Whole words only ("cap" is not inside "capture"); Arabic may carry ال or و or ب in front.
fn contains_word(c: &str, w: &str) -> bool {
    let mut from = 0;
    while let Some(i) = c[from..].find(w) {
        let s = from + i;
        let e = s + w.len();
        let before = c[..s].chars().next_back();
        let after = c[e..].chars().next();
        let ok_before = match before {
            None => true,
            Some(ch) if !ch.is_alphanumeric() => true,
            Some(_) => {
                let prefix = c[..s].rsplit(|ch: char| !ch.is_alphanumeric()).next().unwrap_or("");
                ["ال", "و", "ب", "بال", "وال", "لل", "ل", "فال", "كال"].contains(&prefix)
            }
        };
        let ok_after = match after {
            None => true,
            Some(ch) if !ch.is_alphanumeric() => true,
            // English plurals and Arabic feminine/plural endings.
            Some(_) => {
                let rest: String = c[e..].chars().take_while(|ch| ch.is_alphanumeric()).collect();
                ["s", "es", "ه", "ات", "ين", "ان", "تين", "ها"].contains(&rest.as_str())
            }
        };
        if ok_before && ok_after {
            return true;
        }
        from = s + w.len().max(1);
    }
    false
}

fn find_in<'a>(c: &str, table: &'a [(&'a str, &'a [&'a str])]) -> Option<&'a str> {
    // Longer words first so "dark blue" wins over "blue".
    let mut best: Option<(&str, usize)> = None;
    for (v, words) in table {
        for w in words.iter() {
            if contains_word(c, w) && best.is_none_or(|(_, l)| w.len() > l) {
                best = Some((v, w.len()));
            }
        }
    }
    best.map(|(v, _)| v)
}

/// A colour named right next to `noun` ("blue hijab", "حجاب ازرق").
fn colour_near(c: &str, nouns: &[&str]) -> Option<String> {
    let words: Vec<&str> = c.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        if !nouns.iter().any(|n| w.contains(n)) {
            continue;
        }
        for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(2), i + 2] {
            if let Some(near) = words.get(j) {
                if let Some(col) = find_in(near, COLOURS) {
                    return Some(col.to_string());
                }
                // "dark blue" as two words.
                if j + 1 < words.len() {
                    let pair = format!("{} {}", near, words[j + 1]);
                    if let Some(col) = find_in(&pair, COLOURS) {
                        return Some(col.to_string());
                    }
                }
            }
        }
    }
    None
}

const FIGURE_WORDS: &[(FigureKind, &[&str])] = &[
    (FigureKind::Robot, &["robot", "روبوت", "روبot", "انسان الي"]),
    (FigureKind::Girl, &["girl", "little girl", "بنت صغيره", "طفله", "بنيه"]),
    (FigureKind::Boy, &["boy", "kid", "child", "ولد", "طفل", "صبي"]),
    (
        FigureKind::Woman,
        &["woman", "women", "lady", "ladies", "presenter woman", "teacher woman", "امراه", "مراه", "سيده", "بنت", "شابه", "مذيعه", "معلمه", "حرمه"],
    ),
    (FigureKind::Man, &["man", "men", "guy", "gentleman", "رجل", "ريال", "رجال", "شاب", "مذيع", "معلم", "شيخ", "رجلين"]),
];

fn figure_kind(c: &str) -> Option<FigureKind> {
    // "little girl" before "girl", girl/boy before woman/man ("بنت صغيره").
    FIGURE_WORDS.iter().find(|(_, w)| has(c, w)).map(|(k, _)| *k)
}

fn count(c: &str) -> usize {
    if has(c, &["three", "3", "ثلاث", "ثلاثه"]) {
        3
    } else if has(c, &["two", "2", "pair", "couple", "women", "men", "اثنين", "ثنين", "رجلين", "امراتين", "بنتين", "ولدين"]) {
        2
    } else {
        1
    }
}

const GESTURES: &[(Gesture, &[&str])] = &[
    (Gesture::Wave, &["wave", "waving", "hello", "يلوح", "تلوح", "يسلم", "تسلم", "يأشر بيده"]),
    (Gesture::Point, &["point", "pointing", "يشير", "تشير", "يأشر", "تأشر"]),
    (Gesture::Nod, &["nod", "nodding", "يهز راسه", "تهز راسها", "يوافق"]),
    (Gesture::Shrug, &["shrug", "shrugging", "يرفع كتفيه", "حيران"]),
    (Gesture::Think, &["think", "thinking", "wonder", "يفكر", "تفكر"]),
    (Gesture::Cheer, &["cheer", "celebrat", "happy", "excited", "يحتفل", "تحتفل", "يفرح", "تفرح", "فرحان", "فرحانه"]),
    (Gesture::ThumbsUp, &["thumbs up", "like", "لايك", "ممتاز", "يعجبني"]),
];

const STYLES: &[(StageStyle, &[&str])] = &[
    (StageStyle::Cartoon, &["cartoon", "كرتون", "كرتوني", "انمي"]),
    (StageStyle::Clay, &["clay", "claymation", "plasticine", "صلصال", "طين"]),
    (StageStyle::LowPoly, &["low poly", "lowpoly", "low-poly", "game", "لو بولي", "مضلع"]),
    (StageStyle::Flat, &["flat", "illustration", "مسطح", "فلات"]),
    (StageStyle::Glossy, &["glossy", "shiny", "plastic", "toy", "realistic", "لامع", "بلاستيك", "واقعي"]),
    (StageStyle::Neon, &["neon", "glow", "cyber", "نيون", "مضيء"]),
];

fn remove_words(c: &str) -> bool {
    has(c, &["remove", "delete", "without", "take away", "get rid", "no more", "شيل", "احذف", "امسح", "بدون", "ازل"])
}

fn new_id(prefix: &str, taken: &[Id]) -> Id {
    (1..).map(|n| Id(format!("{prefix}{n}"))).find(|id| !taken.contains(id)).unwrap_or_else(|| Id(prefix.into()))
}

/// A fresh, empty scene of `seconds` at `start`.
pub fn empty_stage(id: &str, start: Time, seconds: f64) -> Stage {
    Stage {
        id: id.into(),
        start,
        duration: Time::from_seconds(seconds.max(0.5)),
        style: StageStyle::Cartoon,
        shot: Shot::Medium,
        camera: CameraMove::Drift,
        place: "studio".into(),
        backdrop: None,
        tint: None,
        figures: vec![],
        props: vec![],
        x: 0.5,
        y: 0.5,
        size: 1.0,
    }
}

/// Spreads characters evenly across the stage.
pub fn spread(stage: &mut Stage) {
    let n = stage.figures.len();
    for (i, f) in stage.figures.iter_mut().enumerate() {
        f.at = if n <= 1 { 0.0 } else { -0.5 * (n as f32 - 1.0) * 0.85 + i as f32 * 0.85 };
    }
}

/// Changes `stage` as the words ask.
/// The words in quotes: "…", “…”, «…», or '…' and ‘…’. A single quote
/// between two letters is an apostrophe ("Lina's", "don’t"), not the end of
/// the line, and opens a line only at the start of a word.
pub fn quoted(text: &str) -> Option<String> {
    quoted_span(text).map(|(a, b)| text[a..b].trim().to_owned()).filter(|w| !w.is_empty())
}

/// The text with the quoted words taken out, so a spoken line ("welcome to
/// the desert") does not change the scene.
pub fn without_quoted(text: &str) -> String {
    match quoted_span(text) {
        Some((a, b)) => {
            let open = text[..a].chars().next_back().map_or(0, char::len_utf8);
            let close = text[b..].chars().next().map_or(0, char::len_utf8);
            format!("{} {}", &text[..a - open], &text[b + close..])
        }
        None => text.to_owned(),
    }
}

/// Byte range of the quoted words (inside the marks).
fn quoted_span(text: &str) -> Option<(usize, usize)> {
    for (open, close) in [('"', '"'), ('“', '”'), ('«', '»')] {
        if let Some(a) = text.find(open) {
            let start = a + open.len_utf8();
            if let Some(b) = text[start..].find(close) {
                if !text[start..start + b].trim().is_empty() {
                    return Some((start, start + b));
                }
            }
        }
    }
    // Single quotes: an apostrophe sits between two letters.
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let is_word = |i: usize| chars.get(i).is_some_and(|(_, c)| c.is_alphanumeric());
    let is_mark = |c: char| c == '\'' || c == '‘' || c == '’';
    let open = (0..chars.len()).find(|&i| (chars[i].1 == '\'' || chars[i].1 == '‘') && (i == 0 || !is_word(i - 1)) && is_word(i + 1))?;
    let close = (open + 1..chars.len()).find(|&i| is_mark(chars[i].1) && !is_word(i + 1) && !chars[i - 1].1.is_whitespace())?;
    let start = chars[open].0 + chars[open].1.len_utf8();
    let end = chars[close].0;
    (!text[start..end].trim().is_empty()).then_some((start, end))
}

pub fn understand(text: &str, stage: &Stage) -> Understood {
    let mut st = stage.clone();
    let mut unknown = Vec::new();
    // What a character says is read aloud, not read as scene words.
    let text = &without_quoted(text);
    let c_all = fold(text);
    // Whole-scene words.
    if let Some((s, _)) = STYLES.iter().find(|(_, w)| has(&c_all, w)) {
        st.style = *s;
    }
    if has(&c_all, &["see-through", "transparent", "no background", "over my video", "بدون خلفيه", "شفاف", "فوق الفيديو"]) {
        st.place.clear();
        st.backdrop = None;
    } else if let Some(p) =
        PLACES.iter().filter(|p| has(&c_all, p.words)).max_by_key(|p| p.words.iter().filter(|w| contains_word(&c_all, w)).map(|w| w.len()).max().unwrap_or(0))
    {
        // "مكتب" is both a desk and an office: an office only with place words.
        let office_word_only = p.id == "office" && !has(&c_all, &["office", "in an office", "في مكتب", "بالمكتب", "في المكتب", "دوام", "شركه"]);
        if !office_word_only {
            st.place = p.id.into();
            st.backdrop = None;
        }
    }
    if has(&c_all, &["close up", "close-up", "closeup", "face", "قريب", "لقطه قريبه", "الوجه"]) {
        st.shot = Shot::Close;
    } else if has(&c_all, &["wide", "full body", "whole body", "far", "بعيد", "لقطه واسعه", "كامل الجسم"]) {
        st.shot = Shot::Wide;
    } else if has(&c_all, &["medium shot", "waist", "نص الجسم"]) {
        st.shot = Shot::Medium;
    }
    if has(&c_all, &["orbit", "around", "rotate camera", "يدور", "تدور الكاميرا", "لف"]) {
        st.camera = CameraMove::Orbit;
    } else if has(&c_all, &["push in", "zoom in", "move closer", "تقترب", "زووم"]) {
        st.camera = CameraMove::PushIn;
    } else if has(&c_all, &["still camera", "static", "no movement", "ثابت", "ثابته"]) {
        st.camera = CameraMove::Still;
    }

    for clause in c_all.split([',', '.', '\n', ';', '!', '?', '؟']).map(str::trim).filter(|s| !s.is_empty()) {
        // Words joined by "with"/"and"/"مع" still describe the same person.
        let removing = remove_words(clause);
        let kind = figure_kind(clause);
        let mentions_prop: Vec<&crate::props::PropKind> = PROPS.iter().filter(|p| has(clause, p.words)).collect();
        // A person newly asked for ("a woman ...", "add a robot").
        let adds_person = kind.is_some() && !removing && !has(clause, &["make her", "make him", "change", "خليها", "خليه", "غير"]);
        let mut target: Option<usize> = None;
        if adds_person {
            let n = count(clause);
            let existing_same = st.figures.iter().filter(|f| Some(f.look.kind) == kind).count();
            let is_new = has(clause, &["add", "another", "new", "اضف", "ضيف", "حط", "زيد", "ثاني"]) || existing_same == 0 || st.figures.is_empty();
            if is_new && st.figures.len() < qassa_timeline::stage::MAX_FIGURES {
                for _ in 0..n.min(qassa_timeline::stage::MAX_FIGURES - st.figures.len()) {
                    let taken: Vec<Id> = st.figures.iter().map(|f| f.id.clone()).collect();
                    let look = base_look(kind.unwrap_or_default());
                    st.figures.push(Figure { id: new_id("person", &taken), name: String::new(), look, at: 0.0, turn: 0.0, voice: None, moves: vec![] });
                }
                spread(&mut st);
                target = Some(st.figures.len() - 1);
                // All the new ones take the description.
                let first_new = st.figures.len() - n.min(st.figures.len());
                for i in first_new..st.figures.len() {
                    describe(clause, &mut st.figures[i].look);
                }
            } else {
                target = st.figures.iter().rposition(|f| Some(f.look.kind) == kind);
            }
        } else if removing && kind.is_some() {
            if let Some(i) = st.figures.iter().rposition(|f| Some(f.look.kind) == kind) {
                st.figures.remove(i);
                spread(&mut st);
            }
            continue;
        }
        // "Make her hijab red", "خليها بنظارة": the last person mentioned, else the only one.
        let refers = has(clause, &["her", "him", "his", "she", "he", "them", "خليها", "خليه", "لها", "له", "شعرها", "شعره"]);
        if target.is_none() && !st.figures.is_empty() && (refers || (mentions_prop.is_empty() && wears_words(clause))) {
            target = Some(st.figures.len() - 1);
            if !adds_person {
                let i = target.unwrap_or(0);
                describe(clause, &mut st.figures[i].look);
            }
        }
        if let Some(i) = target {
            if let Some((g, _)) = GESTURES.iter().find(|(_, w)| has(clause, w)) {
                let at = st.figures[i]
                    .moves
                    .last()
                    .map(|m| m.at + Time::from_seconds(crate::animate::gesture_length(m.gesture) as f64 + 0.3))
                    .unwrap_or(Time::from_seconds(0.5));
                st.figures[i].moves.push(Move { at, gesture: *g });
            }
        }
        // Objects.
        for pk in mentions_prop {
            // A desk word inside "office" place words is the place, already handled.
            if pk.id == "desk"
                && st.place == "office"
                && !has(clause, &["desk", "طاوله مكتب", "على مكتب", "خلف مكتب", "ورا مكتب"])
                && has(clause, &["office", "في مكتب", "بالمكتب", "في المكتب"])
            {
                continue;
            }
            if removing {
                if let Some(i) = st.props.iter().rposition(|p| p.kind == pk.id) {
                    st.props.remove(i);
                }
                continue;
            }
            let colour = colour_near(clause, pk.words);
            if let Some(existing) = st.props.iter_mut().rev().find(|p| p.kind == pk.id) {
                if colour.is_some() && !has(clause, &["add", "another", "اضف", "ضيف", "ثاني"]) {
                    existing.colour = colour;
                    continue;
                }
                if !has(clause, &["add", "another", "اضف", "ضيف", "ثاني"]) {
                    continue;
                }
            }
            if st.props.len() >= qassa_timeline::stage::MAX_PROPS {
                break;
            }
            let taken: Vec<Id> = st.props.iter().map(|p| p.id.clone()).collect();
            let (x, depth) = auto_place(&st, pk);
            st.props.push(Prop {
                id: new_id(pk.id, &taken),
                kind: pk.id.into(),
                x,
                depth,
                scale: 1.0,
                colour,
                image: None,
                model: None,
                spin: pk.id == "productBox",
            });
        }
        // Asked to add something with no match: say so in their words.
        if has(clause, &["add", "with", "put", "اضف", "ضيف", "حط", "مع"]) && !removing && kind.is_none() && PROPS.iter().all(|p| !has(clause, p.words))
        {
            let rest = clause
                .split_whitespace()
                .filter(|w| !["add", "with", "put", "a", "an", "the", "some", "اضف", "ضيف", "حط", "مع", "في", "على"].contains(w))
                .collect::<Vec<_>>()
                .join(" ");
            if !rest.is_empty()
                && find_in(&rest, COLOURS).is_none()
                && !wears_words(&rest)
                && STYLES.iter().all(|(_, w)| !has(&rest, w))
                && PLACES.iter().all(|p| !has(&rest, p.words))
            {
                unknown.push(rest);
            }
        }
    }
    let changed = st != *stage;
    Understood { stage: st, unknown, changed }
}

fn wears_words(c: &str) -> bool {
    has(
        c,
        &[
            "hijab",
            "headscarf",
            "ghutra",
            "shemagh",
            "cap",
            "hat",
            "glasses",
            "beard",
            "thobe",
            "abaya",
            "robe",
            "shirt",
            "dress",
            "trousers",
            "pants",
            "hair",
            "skin",
            "حجاب",
            "محجبه",
            "شماغ",
            "غتره",
            "كاب",
            "قبعه",
            "طاقيه",
            "نظاره",
            "نظارات",
            "لحيه",
            "ملتحي",
            "ثوب",
            "عبايه",
            "دشداشه",
            "قميص",
            "فستان",
            "بنطلون",
            "شعر",
            "بشره",
        ],
    )
}

/// A plain starting look for each kind of character.
pub fn base_look(kind: FigureKind) -> FigureLook {
    let mut l = FigureLook { kind, ..FigureLook::default() };
    match kind {
        FigureKind::Man => {
            l.hair = HairStyle::Short;
            l.top = "#3d6fb6".into();
        }
        FigureKind::Boy => {
            l.hair = HairStyle::Short;
            l.top = "#4caf50".into();
        }
        FigureKind::Girl => {
            l.hair = HairStyle::Ponytail;
            l.top = "#ff8a5c".into();
        }
        FigureKind::Robot => l.top = "#9aa4b8".into(),
        FigureKind::Woman => {}
    }
    l
}

/// Applies what a clause says about a look: head cover, clothes, hair, skin, colours.
pub fn describe(c: &str, l: &mut FigureLook) {
    if has(c, &["hijab", "headscarf", "veil", "حجاب", "محجبه", "طرحه", "شيله"]) {
        l.cover = HeadCover::Hijab;
        l.cover_colour = colour_near(c, &["hijab", "headscarf", "veil", "حجاب", "طرحه", "شيله", "محجبه"]).unwrap_or_else(|| "#2f5fb3".into());
    }
    if has(c, &["ghutra", "shemagh", "keffiyeh", "شماغ", "غتره", "عقال"]) {
        l.cover = HeadCover::Ghutra;
        let red = has(c, &["shemagh", "شماغ"]) && !has(c, &["white", "ابيض"]);
        l.cover_colour = colour_near(c, &["ghutra", "shemagh", "شماغ", "غتره"]).unwrap_or_else(|| if red { "#e6e1dc".into() } else { "#ffffff".into() });
        if l.kind == FigureKind::Man && !has(c, &["shirt", "قميص"]) {
            l.robe = true;
            l.top = "#f4f4f2".into();
        }
    }
    if has(c, &["cap", "hat", "كاب", "قبعه", "طاقيه", "كابه"]) {
        l.cover = HeadCover::Cap;
        if let Some(col) = colour_near(c, &["cap", "hat", "كاب", "قبعه", "طاقيه"]) {
            l.cover_colour = col;
        }
    }
    if has(c, &["no hijab", "without hijab", "بدون حجاب", "no cap", "بدون كاب"]) {
        l.cover = HeadCover::None;
    }
    if has(c, &["glasses", "spectacles", "نظاره", "نظارات", "نظارة"]) {
        l.glasses = !has(c, &["no glasses", "without glasses", "بدون نظاره"]);
    }
    if has(c, &["beard", "bearded", "لحيه", "ملتحي", "دقن"]) {
        l.beard = !has(c, &["no beard", "without beard", "بدون لحيه"]);
    }
    if has(c, &["thobe", "dishdasha", "kandura", "abaya", "robe", "ثوب", "دشداشه", "كندوره", "عبايه"]) {
        l.robe = true;
        let col = colour_near(c, &["thobe", "dishdasha", "abaya", "robe", "ثوب", "دشداشه", "عبايه"]);
        l.top = col.unwrap_or_else(|| if has(c, &["abaya", "عبايه"]) { "#1d1d22".into() } else { "#f4f4f2".into() });
    }
    if let Some(col) = colour_near(c, &["shirt", "top", "dress", "sweater", "jacket", "suit", "قميص", "بلوزه", "فستان", "جاكيت", "بدله", "تيشيرت"])
    {
        l.top = col;
        if has(c, &["dress", "فستان"]) {
            l.robe = true;
        }
    }
    if let Some(col) = colour_near(c, &["trousers", "pants", "jeans", "skirt", "بنطلون", "جينز", "تنوره"]) {
        l.bottom = col;
    }
    if let Some(h) = find_in(c, HAIRS) {
        l.hair_colour = h.into();
    }
    if let Some(s) = find_in(c, SKINS) {
        l.skin = s.into();
    }
    let hair = [
        (HairStyle::Long, &["long hair", "شعر طويل", "شعرها طويل"][..]),
        (HairStyle::Short, &["short hair", "شعر قصير"][..]),
        (HairStyle::Curly, &["curly", "afro", "كيرلي", "مجعد", "كدش"][..]),
        (HairStyle::Bun, &["bun", "كعكه"][..]),
        (HairStyle::Ponytail, &["ponytail", "ذيل حصان"][..]),
        (HairStyle::Bald, &["bald", "اصلع", "صلعه"][..]),
    ];
    if let Some((h, _)) = hair.iter().find(|(_, w)| has(c, w)) {
        l.hair = *h;
    }
    if has(c, &["old", "grandpa", "grandma", "elderly", "عجوز", "جد", "جده", "شيخ كبير", "كبير بالسن", "شايب"]) {
        l.hair_colour = "#c9c9c9".into();
        if l.kind == FigureKind::Man {
            l.beard = true;
        }
    }
}

/// A free spot for a new object: furniture near the middle back, small things
/// next to the people, nature at the sides.
fn auto_place(st: &Stage, pk: &crate::props::PropKind) -> (f32, f32) {
    let used: Vec<f32> = st.props.iter().map(|p| p.x).collect();
    if pk.small {
        // On a table if there is one, else by the first person.
        if let Some(t) = st.props.iter().find(|p| crate::props::kind(&p.kind).is_some_and(|k| k.top > 0.0)) {
            let n = st.props.iter().filter(|p| crate::props::kind(&p.kind).is_some_and(|k| k.small)).count() as f32;
            return ((t.x + 0.15 * (n - 1.0)).clamp(-2.0, 2.0), t.depth);
        }
        return (st.figures.first().map(|f| f.at / 1.6 + 0.35).unwrap_or(0.0).clamp(-2.0, 2.0), 0.2);
    }
    let candidates = match pk.id {
        "desk" | "table" | "pedestal" => vec![0.0, 0.5, -0.5],
        "tree" | "palm" | "bush" | "rock" | "building" | "plant" | "lamp" | "shelf" => vec![-0.9, 0.9, -1.3, 1.3],
        _ => vec![0.6, -0.6, 1.0, -1.0, 0.0],
    };
    let x = candidates.iter().copied().find(|x| used.iter().all(|u| (u - x).abs() > 0.3)).unwrap_or(0.0);
    let depth = match pk.id {
        "desk" | "table" | "pedestal" => 0.3,
        "tree" | "palm" | "building" => 0.9,
        "window" | "board" | "tv" | "clock" | "shelf" | "picture" => 0.95,
        _ => 0.6,
    };
    (x, depth)
}

/// Words that ask for a 3D scene or a character (Ask Qassa sends these here).
pub fn asks_for_scene(text: &str) -> bool {
    let c = fold(text);
    has(
        &c,
        &[
            "3d",
            "3 d",
            "three d",
            "character",
            "avatar",
            "cartoon",
            "animated person",
            "robot",
            "scene",
            "no filming",
            "without filming",
            "animation",
            "مشهد",
            "شخصيه",
            "شخصيات",
            "ثلاثي الابعاد",
            "ثلاثيه الابعاد",
            "كرتون",
            "كرتوني",
            "روبوت",
            "مجسم",
            "بدون تصوير",
            "انيميشن",
            "رسوم متحركه",
        ],
    )
}

/// Whether words talk about what a scene holds: people, clothes, colours,
/// objects, places, styles, gestures, the camera.
pub fn is_scene_words(text: &str) -> bool {
    let c = fold(text);
    figure_kind(&c).is_some()
        || wears_words(&c)
        || PROPS.iter().any(|p| has(&c, p.words))
        || PLACES.iter().any(|p| has(&c, p.words))
        || STYLES.iter().any(|(_, w)| has(&c, w))
        || GESTURES.iter().any(|(_, w)| has(&c, w))
        || find_in(&c, COLOURS).is_some()
        || has(&c, &["make her", "make him", "خليها", "خليه", "close up", "wide shot", "لقطه", "camera", "كاميرا", "orbit"])
        || asks_for_scene(&c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> Stage {
        empty_stage("s", Time::ZERO, 5.0)
    }

    #[test]
    fn english_description_builds_a_scene() {
        let u = understand("a woman in a blue hijab at a desk with a laptop, office, clay style", &start());
        let s = u.stage;
        assert_eq!(s.figures.len(), 1);
        assert_eq!(s.figures[0].look.cover, HeadCover::Hijab);
        assert_eq!(s.figures[0].look.cover_colour, "#2f5fb3");
        assert_eq!(s.place, "office");
        assert_eq!(s.style, StageStyle::Clay);
        assert!(s.props.iter().any(|p| p.kind == "desk") && s.props.iter().any(|p| p.kind == "laptop"));
        assert!(u.unknown.is_empty(), "{:?}", u.unknown);
    }

    #[test]
    fn arabic_description_builds_a_scene() {
        let u = understand("رجل بشماغ وثوب ابيض في الصحراء يلوح، مع دلة وتمر", &start());
        let s = u.stage;
        assert_eq!(s.figures.len(), 1, "{s:?}");
        let f = &s.figures[0];
        assert_eq!(f.look.kind, FigureKind::Man);
        assert_eq!(f.look.cover, HeadCover::Ghutra);
        assert!(f.look.robe);
        assert_eq!(f.moves.len(), 1);
        assert_eq!(s.place, "desert");
        assert!(s.props.iter().any(|p| p.kind == "dallah"));
        assert!(s.props.iter().any(|p| p.kind == "dates"));
    }

    #[test]
    fn changes_step_by_step() {
        let s = understand("a woman with long hair", &start()).stage;
        let s = understand("make her hijab red", &s).stage;
        assert_eq!(s.figures.len(), 1, "no new person");
        assert_eq!(s.figures[0].look.cover, HeadCover::Hijab);
        assert_eq!(s.figures[0].look.cover_colour, "#d93a3a");
        let s = understand("add a plant and a lamp", &s).stage;
        assert_eq!(s.props.len(), 2);
        let s = understand("شيل النبتة", &s).stage;
        assert_eq!(s.props.len(), 1);
        assert_eq!(s.props[0].kind, "lamp");
        let s = understand("add a robot", &s).stage;
        assert_eq!(s.figures.len(), 2);
        assert!(s.figures[0].at < s.figures[1].at, "spread out");
        let s = understand("neon, close up, beach", &s).stage;
        assert_eq!((s.style, s.shot, s.place.as_str()), (StageStyle::Neon, Shot::Close, "beach"));
    }

    #[test]
    fn two_people_and_unknown_things() {
        let u = understand("two women talking, add a unicorn", &start());
        assert_eq!(u.stage.figures.len(), 2);
        assert_eq!(u.unknown, vec!["unicorn".to_string()]);
    }

    #[test]
    fn scene_requests_are_noticed() {
        assert!(asks_for_scene("make a 3D character explaining this"));
        assert!(asks_for_scene("سوي شخصية كرتون"));
        assert!(!asks_for_scene("remove the pauses"));
        assert!(is_scene_words("make her hijab red"));
        assert!(is_scene_words("add a palm tree"));
        assert!(!is_scene_words("add arabic captions"));
        assert!(!is_scene_words("remove the pauses"));
    }

    #[test]
    fn whole_words_only() {
        assert!(!contains_word("capture this", "cap"));
        assert!(contains_word("a red cap", "cap"));
        assert!(contains_word("في الصحراء", "صحراء"));
    }

    #[test]
    fn see_through_over_video() {
        let u = understand("a robot waving, no background", &start());
        assert!(u.stage.place.is_empty());
        assert!(!u.stage.is_full());
    }

    #[test]
    fn quotes_keep_apostrophes_and_stay_out_of_the_scene() {
        assert_eq!(quoted("saying 'Welcome to Lina's coffee'").as_deref(), Some("Welcome to Lina's coffee"));
        assert_eq!(quoted("saying \"Welcome to Lina's coffee\"").as_deref(), Some("Welcome to Lina's coffee"));
        assert_eq!(quoted("يقول «هلا والله»").as_deref(), Some("هلا والله"));
        assert_eq!(quoted("it's Lina's coffee"), None, "apostrophes alone are not quotes");
        assert_eq!(quoted("say ‘don’t stop’ now").as_deref(), Some("don’t stop"));
        // "welcome to the desert" is spoken, so the place stays the office.
        let u = understand("a man in an office saying 'welcome to the desert, it's hot'", &start());
        assert_eq!(u.stage.place, "office");
        assert!(u.unknown.iter().all(|w| !w.contains("desert")), "{:?}", u.unknown);
    }
}
