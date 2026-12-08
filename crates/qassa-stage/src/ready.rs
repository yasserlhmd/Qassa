//! Ready-made starting points, so nobody starts from a blank stage: scenes
//! for common videos (a presenter, a lesson, a chat in the majlis, a product
//! on a stand, a Ramadan greeting ...), characters with names, and colour
//! swatches for quick changes. Each is plain data to change afterwards.

use crate::words::{base_look, empty_stage, spread};
use qassa_timeline::{CameraMove, Figure, FigureKind, FigureLook, Gesture, HairStyle, HeadCover, Move, Prop, Shot, Stage, StageStyle, Time};
use serde::Serialize;

/// A ready character.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadyFigure {
    pub id: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    pub look: FigureLook,
}

fn look(kind: FigureKind, f: impl FnOnce(&mut FigureLook)) -> FigureLook {
    let mut l = base_look(kind);
    f(&mut l);
    l
}

pub fn figures() -> Vec<ReadyFigure> {
    use FigureKind::*;
    vec![
        ReadyFigure {
            id: "sara",
            en: "Sara, presenter",
            ar: "سارة، مذيعة",
            look: look(Woman, |l| {
                l.cover = HeadCover::Hijab;
                l.cover_colour = "#2f5fb3".into();
                l.top = "#e8e2d6".into();
            }),
        },
        ReadyFigure {
            id: "ahmed",
            en: "Ahmed, in a thobe",
            ar: "أحمد، بثوب وشماغ",
            look: look(Man, |l| {
                l.cover = HeadCover::Ghutra;
                l.robe = true;
                l.top = "#f4f4f2".into();
                l.beard = true;
                l.skin = "#c98f6a".into();
            }),
        },
        ReadyFigure {
            id: "noura",
            en: "Noura, in an abaya",
            ar: "نورة، بعباية",
            look: look(Woman, |l| {
                l.cover = HeadCover::Hijab;
                l.cover_colour = "#1d1d22".into();
                l.robe = true;
                l.top = "#1d1d22".into();
                l.skin = "#e9bf9f".into();
            }),
        },
        ReadyFigure {
            id: "omar",
            en: "Omar, casual",
            ar: "عمر، كاجوال",
            look: look(Man, |l| {
                l.top = "#3c9a52".into();
                l.bottom = "#2b3a55".into();
                l.beard = true;
                l.hair_colour = "#1b1512".into();
            }),
        },
        ReadyFigure {
            id: "lina",
            en: "Lina, long hair",
            ar: "لينا، شعر طويل",
            look: look(Woman, |l| {
                l.hair = HairStyle::Long;
                l.top = "#ef7fae".into();
                l.hair_colour = "#5a3a26".into();
            }),
        },
        ReadyFigure {
            id: "yousef",
            en: "Yousef, with a cap",
            ar: "يوسف، بكاب",
            look: look(Man, |l| {
                l.cover = HeadCover::Cap;
                l.cover_colour = "#d93a3a".into();
                l.top = "#f2f2f2".into();
                l.skin = "#b7835e".into();
            }),
        },
        ReadyFigure {
            id: "maryam",
            en: "Maryam, with glasses",
            ar: "مريم، بنظارة",
            look: look(Girl, |l| {
                l.glasses = true;
                l.hair = HairStyle::Ponytail;
                l.hair_colour = "#1b1512".into();
            }),
        },
        ReadyFigure {
            id: "ali",
            en: "Ali, a boy",
            ar: "علي، ولد",
            look: look(Boy, |l| {
                l.hair = HairStyle::Curly;
                l.skin = "#b7835e".into();
            }),
        },
        ReadyFigure {
            id: "grandpa",
            en: "Grandpa",
            ar: "الجد",
            look: look(Man, |l| {
                l.cover = HeadCover::Ghutra;
                l.robe = true;
                l.top = "#d9c6a5".into();
                l.beard = true;
                l.hair_colour = "#d0d0d0".into();
                l.glasses = true;
            }),
        },
        ReadyFigure {
            id: "grandma",
            en: "Grandma",
            ar: "الجدة",
            look: look(Woman, |l| {
                l.cover = HeadCover::Hijab;
                l.cover_colour = "#7a1f2b".into();
                l.robe = true;
                l.top = "#7a1f2b".into();
                l.glasses = true;
                l.skin = "#d9a587".into();
            }),
        },
        ReadyFigure {
            id: "doctor",
            en: "Doctor",
            ar: "طبيبة",
            look: look(Woman, |l| {
                l.top = "#f4f4f2".into();
                l.bottom = "#2bb3a8".into();
                l.hair = HairStyle::Bun;
                l.glasses = true;
            }),
        },
        ReadyFigure {
            id: "chef",
            en: "Chef",
            ar: "طبّاخ",
            look: look(Man, |l| {
                l.top = "#f4f4f2".into();
                l.bottom = "#1d1d22".into();
                l.cover = HeadCover::Cap;
                l.cover_colour = "#f4f4f2".into();
            }),
        },
        ReadyFigure {
            id: "business",
            en: "Business man",
            ar: "رجل أعمال",
            look: look(Man, |l| {
                l.top = "#1f2f5a".into();
                l.bottom = "#1f2f5a".into();
                l.hair_colour = "#2a1d16".into();
            }),
        },
        ReadyFigure {
            id: "student",
            en: "Student",
            ar: "طالبة",
            look: look(Woman, |l| {
                l.cover = HeadCover::Hijab;
                l.cover_colour = "#8a4fc4".into();
                l.top = "#f2c230".into();
            }),
        },
        ReadyFigure {
            id: "athlete",
            en: "Athlete",
            ar: "رياضي",
            look: look(Man, |l| {
                l.top = "#f08a2e".into();
                l.bottom = "#1d1d22".into();
                l.skin = "#7a4d33".into();
                l.hair = HairStyle::Short;
            }),
        },
        ReadyFigure {
            id: "robo",
            en: "Robo the robot",
            ar: "روبو الروبوت",
            look: look(Robot, |l| {
                l.top = "#9aa4b8".into();
            }),
        },
    ]
}

pub fn figure(id: &str) -> Option<ReadyFigure> {
    figures().into_iter().find(|f| f.id == id)
}

/// A ready scene.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadyScene {
    pub id: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    /// What it is good for, shown under the name.
    pub use_en: &'static str,
    pub use_ar: &'static str,
}

pub const SCENES: &[ReadyScene] = &[
    ReadyScene {
        id: "presenter", en: "Presenter at a desk", ar: "مذيعة على مكتب", use_en: "Explain, news, tips", use_ar: "شرح، أخبار، نصائح"
    },
    ReadyScene {
        id: "teacher", en: "Teacher at the board", ar: "معلم عند السبورة", use_en: "Lessons and how-tos", use_ar: "دروس وشروحات"
    },
    ReadyScene { id: "majlis", en: "Talk in the majlis", ar: "حديث في المجلس", use_en: "Two people talking", use_ar: "حوار بين شخصين" },
    ReadyScene {
        id: "product", en: "Product on a stand", ar: "منتج على قاعدة عرض", use_en: "Ads: add your product photo", use_ar: "إعلان: أضف صورة منتجك"
    },
    ReadyScene { id: "friends", en: "Friends at home", ar: "أصدقاء في البيت", use_en: "Stories and sketches", use_ar: "قصص ومواقف" },
    ReadyScene { id: "kids", en: "Kids in the park", ar: "أطفال في الحديقة", use_en: "Kids' stories", use_ar: "قصص أطفال" },
    ReadyScene { id: "ramadan", en: "Ramadan greeting", ar: "تهنئة رمضان", use_en: "Occasions and greetings", use_ar: "مناسبات وتهاني" },
    ReadyScene { id: "desert", en: "Story in the desert", ar: "قصة في الصحراء", use_en: "Heritage and tales", use_ar: "تراث وحكايات" },
    ReadyScene { id: "robot", en: "Robot explains", ar: "روبوت يشرح", use_en: "Tech and AI topics", use_ar: "مواضيع تقنية" },
    ReadyScene { id: "chef", en: "Chef in the kitchen", ar: "طباخ في المطبخ", use_en: "Recipes", use_ar: "وصفات" },
    ReadyScene { id: "city", en: "Reporter in the city", ar: "مراسل في المدينة", use_en: "Street news", use_ar: "أخبار الشارع" },
    ReadyScene { id: "space", en: "Trip to space", ar: "رحلة للفضاء", use_en: "Science for kids", use_ar: "علوم للأطفال" },
    ReadyScene {
        id: "overlay",
        en: "Character over my video",
        ar: "شخصية فوق الفيديو",
        use_en: "A guide in a corner of your own video",
        use_ar: "مرشد في زاوية الفيديو",
    },
];

fn person(id: &str, ready: &str) -> Figure {
    Figure {
        id: id.into(),
        name: crate::ready::figure(ready).map(|f| f.en.split(',').next().unwrap_or("").to_string()).unwrap_or_default(),
        look: figure(ready).map(|f| f.look).unwrap_or_default(),
        at: 0.0,
        turn: 0.0,
        voice: None,
        moves: vec![],
    }
}

fn thing(id: &str, kind: &str, x: f32, depth: f32) -> Prop {
    Prop { id: id.into(), kind: kind.into(), x, depth, scale: 1.0, colour: None, image: None, model: None, spin: false }
}

/// Builds ready scene `id` as a scene `seconds` long starting at `start`.
pub fn scene(id: &str, scene_id: &str, start: Time, seconds: f64) -> Option<Stage> {
    let mut s = empty_stage(scene_id, start, seconds);
    let wave = |f: &mut Figure| f.moves.push(Move { at: Time::from_seconds(0.4), gesture: Gesture::Wave });
    match id {
        "presenter" => {
            s.place = "office".into();
            let mut f = person("p1", "sara");
            wave(&mut f);
            s.figures = vec![f];
            s.props = vec![thing("desk1", "desk", 0.0, 0.3), thing("laptop1", "laptop", 0.0, 0.3), thing("cup1", "cup", 0.35, 0.3)];
        }
        "teacher" => {
            s.place = "classroom".into();
            let mut f = person("p1", "omar");
            f.moves.push(Move { at: Time::from_seconds(0.8), gesture: Gesture::Point });
            s.figures = vec![f];
        }
        "majlis" => {
            s.place = "majlis".into();
            s.shot = Shot::Wide;
            s.figures = vec![person("p1", "ahmed"), person("p2", "noura")];
            s.props = vec![thing("dates1", "dates", 0.0, 0.1)];
        }
        "product" => {
            s.place = "studio".into();
            s.style = StageStyle::Glossy;
            s.camera = CameraMove::Orbit;
            let mut p = thing("product1", "productBox", 0.0, 0.4);
            p.spin = true;
            s.props = vec![p, thing("plant1", "plant", -0.55, 0.8)];
        }
        "friends" => {
            s.place = "living".into();
            s.shot = Shot::Wide;
            s.figures = vec![person("p1", "lina"), person("p2", "yousef")];
        }
        "kids" => {
            s.place = "park".into();
            s.shot = Shot::Wide;
            let mut a = person("p1", "maryam");
            a.moves.push(Move { at: Time::from_seconds(0.6), gesture: Gesture::Cheer });
            s.figures = vec![a, person("p2", "ali")];
            s.props = vec![thing("ball1", "ball", 0.25, 0.1)];
        }
        "ramadan" => {
            s.place = "night".into();
            let mut f = person("p1", "grandpa");
            wave(&mut f);
            s.figures = vec![f];
            s.props = vec![thing("lantern1", "lantern", 0.4, 0.1), thing("crescent1", "crescent", 0.6, 0.9)];
            s.props[0].x = 0.35;
            s.props.push(thing("pedestal1", "pedestal", 0.35, 0.1));
        }
        "desert" => {
            s.place = "desert".into();
            s.shot = Shot::Wide;
            s.figures = vec![person("p1", "grandpa")];
            s.props = vec![thing("palm1", "palm", 0.9, 0.7), thing("dallah1", "dallah", 0.3, 0.1)];
        }
        "robot" => {
            s.place = "studio".into();
            s.tint = Some("#2b3a55".into());
            let mut f = person("p1", "robo");
            f.moves.push(Move { at: Time::from_seconds(0.6), gesture: Gesture::Wave });
            s.figures = vec![f];
            s.props = vec![thing("tv1", "tv", 0.75, 0.9)];
        }
        "chef" => {
            s.place = "kitchen".into();
            s.figures = vec![person("p1", "chef")];
            s.props = vec![thing("table1", "table", 0.0, 0.3), thing("cup1", "cup", 0.1, 0.3)];
        }
        "city" => {
            s.place = "city".into();
            let mut f = person("p1", "student");
            f.moves.push(Move { at: Time::from_seconds(0.8), gesture: Gesture::Point });
            s.figures = vec![f];
            s.props = vec![thing("mic1", "microphone", 0.0, 0.3), thing("table1", "pedestal", 0.0, 0.3)];
        }
        "space" => {
            s.place = "space".into();
            s.style = StageStyle::Glossy;
            s.figures = vec![person("p1", "robo"), person("p2", "ali")];
        }
        "overlay" => {
            s.place.clear();
            s.shot = Shot::Medium;
            s.x = 0.78;
            s.y = 0.78;
            s.size = 0.45;
            let mut f = person("p1", "sara");
            wave(&mut f);
            s.figures = vec![f];
        }
        _ => return None,
    }
    spread(&mut s);
    // Keep each ready scene inside its own limits.
    s.validate().ok()?;
    Some(s)
}

/// Swatches for quick changes.
pub const SKIN_SWATCHES: &[&str] = &["#f6dccb", "#f3d2bd", "#e9bf9f", "#e0ac8a", "#c98f6a", "#b7835e", "#94603f", "#7a4d33"];
pub const HAIR_SWATCHES: &[&str] = &["#1b1512", "#3b2a20", "#5a3a26", "#8a5a36", "#b4532a", "#e3c27a", "#c9c9c9", "#6a4fc4"];
pub const CLOTH_SWATCHES: &[&str] = &[
    "#f4f4f2", "#1d1d22", "#d93a3a", "#f08a2e", "#f2c230", "#3c9a52", "#2bb3a8", "#2f5fb3", "#1f2f5a", "#8a4fc4", "#ef7fae", "#7a1f2b", "#d9c6a5", "#7b4f32",
    "#8c8f96",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ready_scene_builds_and_is_valid() {
        for r in SCENES {
            let s = scene(r.id, "s1", Time::ZERO, 6.0).unwrap_or_else(|| panic!("{} builds", r.id));
            assert!(s.validate().is_ok(), "{}", r.id);
            assert!(!r.ar.is_empty() && !r.use_ar.is_empty());
        }
        assert!(scene("nope", "s", Time::ZERO, 3.0).is_none());
        assert!(!scene("overlay", "s", Time::ZERO, 3.0).unwrap().is_full(), "over the video");
    }

    #[test]
    fn ready_characters_are_valid_and_unique() {
        let all = figures();
        for f in &all {
            assert!(f.look.validate().is_ok(), "{}", f.id);
        }
        let ids: std::collections::HashSet<_> = all.iter().map(|f| f.id).collect();
        assert_eq!(ids.len(), all.len());
        for s in SKIN_SWATCHES.iter().chain(HAIR_SWATCHES).chain(CLOTH_SWATCHES) {
            assert!(qassa_timeline::hex_rgb(s).is_some());
        }
    }
}
