//! Everyday objects, built from simple shapes so they fit every style and
//! take any colour: furniture, tech, food and drink, nature, signs, Gulf
//! and Ramadan things, and a box or a card that shows the person's own
//! product photo. Names are in English and Arabic for Ask Qassa.

use crate::math::{v3, M4, V3};
use crate::mesh::{Builder, Material, Shape, Texture};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// One built-in object.
pub struct PropKind {
    pub id: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    /// Other words people use for it (folded Arabic, lower-case English).
    pub words: &'static [&'static str],
    /// Its own main colour.
    pub colour: [u8; 3],
    /// Sits on a table or desk when one is near.
    pub small: bool,
    /// Its top, for small things put on it (0: nothing goes on it).
    pub top: f32,
}

macro_rules! p {
    ($id:expr, $en:expr, $ar:expr, [$($w:expr),*], $c:expr, $small:expr, $top:expr) => {
        PropKind { id: $id, en: $en, ar: $ar, words: &[$($w),*], colour: $c, small: $small, top: $top }
    };
}

pub const PROPS: &[PropKind] = &[
    p!("desk", "Desk", "مكتب", ["desk", "مكتب", "طاوله مكتب"], [176, 124, 84], false, 0.76),
    p!("table", "Table", "طاولة", ["table", "طاوله", "طاولة", "سفره"], [196, 150, 104], false, 0.74),
    p!("chair", "Chair", "كرسي", ["chair", "seat", "كرسي"], [70, 90, 130], false, 0.0),
    p!("sofa", "Sofa", "كنبة", ["sofa", "couch", "كنبه", "كنب", "قنفه"], [120, 80, 150], false, 0.0),
    p!("shelf", "Shelf", "رف", ["shelf", "bookcase", "رف", "مكتبه كتب"], [150, 105, 70], false, 0.0),
    p!("lamp", "Lamp", "مصباح", ["lamp", "light", "مصباح", "لمبه", "اباجوره"], [250, 220, 140], false, 0.0),
    p!("plant", "Plant", "نبتة", ["plant", "flower", "نبته", "نبات", "زرع", "ورد", "زهور"], [70, 160, 90], false, 0.0),
    p!("laptop", "Laptop", "لابتوب", ["laptop", "computer", "لابتوب", "كمبيوتر", "حاسوب"], [180, 185, 195], true, 0.0),
    p!("phone", "Phone", "جوال", ["phone", "mobile", "جوال", "موبايل", "هاتف", "تلفون"], [30, 32, 40], true, 0.0),
    p!("cup", "Cup", "كوب", ["cup", "mug", "coffee", "tea", "كوب", "فنجان", "قهوه", "شاي"], [240, 240, 235], true, 0.0),
    p!("book", "Book", "كتاب", ["book", "كتاب"], [200, 70, 60], true, 0.0),
    p!("books", "Books", "كتب", ["books", "كتب"], [70, 110, 190], true, 0.0),
    p!("box", "Box", "صندوق", ["box", "parcel", "package", "صندوق", "كرتون", "طرد"], [200, 160, 110], true, 0.0),
    p!("gift", "Gift", "هدية", ["gift", "present", "هديه"], [220, 60, 90], true, 0.0),
    p!("bottle", "Bottle", "قارورة", ["bottle", "perfume", "قاروره", "علبه", "عطر", "زجاجه"], [90, 170, 220], true, 0.0),
    p!("microphone", "Microphone", "مايك", ["microphone", "mic", "podcast", "مايك", "ميكروفون", "بودكاست"], [40, 40, 46], true, 0.0),
    p!("camera", "Camera", "كاميرا", ["camera", "كاميرا"], [40, 40, 46], true, 0.0),
    p!("dallah", "Coffee pot (dallah)", "دلة", ["dallah", "coffee pot", "دله", "دلة"], [212, 175, 90], true, 0.0),
    p!("dates", "Dates", "تمر", ["dates", "تمر", "تمور"], [120, 60, 30], true, 0.0),
    p!("lantern", "Lantern", "فانوس", ["lantern", "ramadan", "فانوس", "رمضان"], [212, 160, 60], true, 0.0),
    p!("crescent", "Crescent moon", "هلال", ["crescent", "moon", "هلال", "قمر"], [250, 220, 120], false, 0.0),
    p!("tv", "Screen", "شاشة", ["tv", "screen", "monitor", "television", "شاشه", "تلفزيون", "تلفاز"], [25, 25, 30], false, 0.0),
    p!("board", "Whiteboard", "سبورة", ["whiteboard", "board", "chalkboard", "سبوره", "لوح"], [245, 245, 245], false, 0.0),
    p!("clock", "Clock", "ساعة", ["clock", "ساعه حائط", "ساعه"], [245, 245, 240], false, 0.0),
    p!("window", "Window", "نافذة", ["window", "نافذه", "شباك"], [170, 215, 245], false, 0.0),
    p!("tree", "Tree", "شجرة", ["tree", "شجره", "شجر"], [70, 150, 80], false, 0.0),
    p!("palm", "Palm tree", "نخلة", ["palm", "نخله", "نخل"], [80, 150, 70], false, 0.0),
    p!("bush", "Bush", "شجيرة", ["bush", "شجيره"], [80, 160, 80], false, 0.0),
    p!("rock", "Rock", "صخرة", ["rock", "stone", "صخره", "حجر"], [140, 135, 130], false, 0.0),
    p!("building", "Building", "مبنى", ["building", "tower", "house", "مبني", "برج", "عماره", "بيت"], [200, 205, 215], false, 0.0),
    p!("car", "Car", "سيارة", ["car", "سياره", "سيارة"], [210, 50, 50], false, 0.0),
    p!("ball", "Ball", "كرة", ["ball", "football", "كوره", "كره"], [245, 245, 245], false, 0.0),
    p!("balloon", "Balloons", "بالونات", ["balloon", "بالون", "بالونات"], [240, 80, 110], false, 0.0),
    p!("trophy", "Trophy", "كأس", ["trophy", "cup winner", "award", "كاس", "جائزه"], [230, 190, 60], true, 0.0),
    p!("star", "Star", "نجمة", ["star", "نجمه"], [250, 210, 70], false, 0.0),
    p!("heart", "Heart", "قلب", ["heart", "love", "قلب", "حب"], [230, 60, 90], false, 0.0),
    p!("cloud", "Cloud", "غيمة", ["cloud", "غيمه", "سحابه", "غيم"], [250, 250, 255], false, 0.0),
    p!("sun", "Sun", "شمس", ["sun", "شمس"], [255, 205, 70], false, 0.0),
    p!("productBox", "Product box", "علبة المنتج", ["product box", "product", "منتج", "علبه المنتج", "المنتج"], [240, 240, 240], true, 0.0),
    p!("picture", "Picture card", "صورة", ["picture", "photo", "image", "poster", "صوره", "بوستر"], [255, 255, 255], false, 0.0),
    p!("pedestal", "Stand", "قاعدة عرض", ["stand", "pedestal", "podium", "قاعده", "منصه"], [235, 235, 240], false, 0.6),
];

pub fn kind(id: &str) -> Option<&'static PropKind> {
    PROPS.iter().find(|p| p.id == id)
}

/// Builds object `id` on the floor at `at` (facing +z). `time` turns spinning things.
pub fn build(b: &mut Builder, id: &str, at: &M4, colour: Option<Material>, tex: Option<Arc<Texture>>) {
    let own = kind(id).map(|k| k.colour).unwrap_or([200, 200, 200]);
    let c = colour.unwrap_or_else(|| Material::rgb(own));
    let wood = c.clone();
    let dark = Material::rgb([45, 45, 52]);
    let white = Material::rgb([245, 245, 245]);
    let leaf = c.clone();
    let trunk = Material::rgb([120, 82, 50]);
    let at = *at;
    b.next_group();
    match id {
        "desk" | "table" => {
            let (w, d, h) = if id == "desk" { (0.75, 0.38, 0.76) } else { (0.6, 0.45, 0.74) };
            b.block(&at, v3(0.0, h - 0.025, 0.0), v3(w, 0.025, d), V3::default(), &wood);
            for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                b.limb(&at, v3((w - 0.06) * x, 0.0, (d - 0.06) * z), v3((w - 0.06) * x, h - 0.03, (d - 0.06) * z), 0.025, false, &wood.darker(0.85));
            }
        }
        "chair" => {
            b.block(&at, v3(0.0, 0.45, 0.0), v3(0.22, 0.03, 0.22), V3::default(), &c);
            b.block(&at, v3(0.0, 0.75, -0.2), v3(0.22, 0.28, 0.025), V3::default(), &c);
            for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                b.limb(&at, v3(0.18 * x, 0.0, 0.18 * z), v3(0.18 * x, 0.44, 0.18 * z), 0.02, false, &dark);
            }
        }
        "sofa" => {
            b.block(&at, v3(0.0, 0.25, 0.0), v3(0.85, 0.15, 0.38), V3::default(), &c);
            b.block(&at, v3(0.0, 0.55, -0.3), v3(0.85, 0.25, 0.1), V3::default(), &c);
            for s in [-1.0f32, 1.0] {
                b.block(&at, v3(0.8 * s, 0.45, 0.0), v3(0.1, 0.18, 0.38), V3::default(), &c.darker(0.9));
                b.blob(&at, v3(0.4 * s, 0.45, -0.05), v3(0.36, 0.09, 0.3), V3::default(), &c.darker(1.08));
            }
        }
        "shelf" => {
            b.block(&at, v3(0.0, 0.9, -0.0), v3(0.5, 0.9, 0.16), V3::default(), &wood.darker(0.8));
            let colours = [[200, 70, 60], [70, 110, 190], [230, 190, 70], [90, 160, 110], [150, 90, 170]];
            for row in 0..4 {
                let y = 0.2 + row as f32 * 0.45;
                b.block(&at, v3(0.0, y - 0.02, 0.05), v3(0.47, 0.015, 0.13), V3::default(), &wood);
                for i in 0..6 {
                    let col = colours[(i + row * 2) % colours.len()];
                    let h = 0.13 + 0.04 * ((i * 7 + row) % 3) as f32;
                    b.block(&at, v3(-0.38 + i as f32 * 0.13, y + h, 0.06), v3(0.05, h, 0.1), V3::default(), &Material::rgb(col));
                }
            }
        }
        "lamp" => {
            b.limb(&at, v3(0.0, 0.0, 0.0), v3(0.0, 1.45, 0.0), 0.018, false, &dark);
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 0.0, 0.0), V3::default(), v3(0.16, 0.03, 0.16)), &dark);
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 1.35, 0.0), V3::default(), v3(0.2, 0.28, 0.2)), &c.clone().glowing(0.6));
        }
        "plant" => {
            b.add(Shape::Cylinder, at * M4::scale(v3(0.16, 0.32, 0.16)), &Material::rgb([200, 110, 80]));
            for i in 0..7 {
                let a = i as f32 / 7.0 * TAU;
                b.blob(&at, v3(0.12 * a.cos(), 0.62 + 0.08 * (i % 3) as f32, 0.12 * a.sin()), v3(0.08, 0.26, 0.05), v3(0.0, -a, 0.5 * a.cos()), &leaf);
            }
            b.blob(&at, v3(0.0, 0.52, 0.0), v3(0.18, 0.2, 0.18), V3::default(), &leaf.darker(0.9));
        }
        "laptop" => {
            b.block(&at, v3(0.0, 0.012, 0.0), v3(0.17, 0.012, 0.12), V3::default(), &c.clone().shiny(0.6));
            let lid = at * M4::translate(v3(0.0, 0.02, -0.12)) * M4::rot_x(-0.25);
            b.block(&lid, v3(0.0, 0.12, 0.0), v3(0.17, 0.12, 0.008), V3::default(), &c.clone().shiny(0.6));
            b.block(&lid, v3(0.0, 0.12, 0.01), v3(0.155, 0.105, 0.002), V3::default(), &Material::rgb([90, 160, 240]).glowing(0.7).plain());
        }
        "phone" => {
            let up = at * M4::translate(v3(0.0, 0.09, 0.0)) * M4::rot_x(-0.25);
            b.block(&up, V3::default(), v3(0.04, 0.085, 0.007), V3::default(), &c.clone().shiny(0.8));
            b.block(&up, v3(0.0, 0.0, 0.008), v3(0.035, 0.075, 0.001), V3::default(), &Material::rgb([90, 160, 240]).glowing(0.7).plain());
        }
        "cup" => {
            b.add(Shape::Cylinder, at * M4::scale(v3(0.045, 0.1, 0.045)), &c);
            b.add(Shape::RingThin, at * M4::trs(v3(0.05, 0.055, 0.0), v3(FRAC_PI_2, 0.0, 0.0), v3(0.03, 0.03, 0.03)), &c);
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 0.095, 0.0), V3::default(), v3(0.04, 0.003, 0.04)), &Material::rgb([110, 60, 30]).plain());
        }
        "book" => b.block(&at, v3(0.0, 0.025, 0.0), v3(0.12, 0.025, 0.16), v3(0.0, 0.3, 0.0), &c),
        "books" => {
            let cols = [[200, 70, 60], [70, 110, 190], [230, 190, 70]];
            for (i, col) in cols.iter().enumerate() {
                b.block(&at, v3(0.0, 0.025 + i as f32 * 0.05, 0.0), v3(0.12, 0.024, 0.16), v3(0.0, 0.25 * i as f32, 0.0), &Material::rgb(*col));
            }
        }
        "box" | "productBox" => {
            let (w, h, d) = match &tex {
                Some(t) => {
                    let a = t.aspect().clamp(0.4, 2.5);
                    (0.12 * a.sqrt(), 0.12 / a.sqrt(), 0.07)
                }
                None => (0.14, 0.11, 0.12),
            };
            b.block(&at, v3(0.0, h, 0.0), v3(w, h, d), V3::default(), &c);
            if let Some(t) = tex {
                let face = Material { texture: Some(t), ..Material::rgb([255, 255, 255]).plain() };
                b.add(Shape::Card, at * M4::trs(v3(0.0, h, d + 0.002), V3::default(), v3(w, h, 1.0)), &face);
            }
        }
        "gift" => {
            b.block(&at, v3(0.0, 0.12, 0.0), v3(0.13, 0.12, 0.13), V3::default(), &c);
            let ribbon = Material::rgb([250, 220, 90]);
            b.block(&at, v3(0.0, 0.12, 0.0), v3(0.135, 0.125, 0.025), V3::default(), &ribbon);
            b.block(&at, v3(0.0, 0.12, 0.0), v3(0.025, 0.125, 0.135), V3::default(), &ribbon);
            for s in [-1.0f32, 1.0] {
                b.blob(&at, v3(0.04 * s, 0.27, 0.0), v3(0.05, 0.03, 0.02), v3(0.0, 0.0, 0.5 * s), &ribbon);
            }
        }
        "bottle" => {
            b.add(Shape::Cylinder, at * M4::scale(v3(0.05, 0.16, 0.05)), &c.clone().shiny(0.9));
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 0.16, 0.0), V3::default(), v3(0.022, 0.06, 0.022)), &c.clone().shiny(0.9));
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 0.215, 0.0), V3::default(), v3(0.026, 0.03, 0.026)), &dark);
            if let Some(t) = tex {
                let label = Material { texture: Some(t), ..Material::rgb([255, 255, 255]).plain() };
                b.add(Shape::Card, at * M4::trs(v3(0.0, 0.08, 0.052), V3::default(), v3(0.04, 0.05, 1.0)), &label);
            }
        }
        "microphone" => {
            b.add(Shape::Cylinder, at * M4::scale(v3(0.07, 0.015, 0.07)), &dark);
            b.limb(&at, v3(0.0, 0.0, 0.0), v3(0.0, 0.22, 0.03), 0.01, false, &dark);
            b.blob(&at, v3(0.0, 0.27, 0.04), v3(0.04, 0.06, 0.04), V3::default(), &Material::rgb([90, 90, 100]).shiny(0.6));
        }
        "camera" => {
            b.block(&at, v3(0.0, 0.06, 0.0), v3(0.09, 0.06, 0.05), V3::default(), &c.clone().shiny(0.4));
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 0.06, 0.05), v3(FRAC_PI_2, 0.0, 0.0), v3(0.04, 0.06, 0.04)), &dark.clone().shiny(0.8));
        }
        "dallah" => {
            let gold = c.clone().shiny(0.9);
            b.blob(&at, v3(0.0, 0.08, 0.0), v3(0.08, 0.08, 0.08), V3::default(), &gold);
            b.add(Shape::Cone, at * M4::trs(v3(0.0, 0.13, 0.0), V3::default(), v3(0.06, 0.12, 0.06)), &gold);
            b.add(Shape::Cone, at * M4::trs(v3(0.0, 0.24, 0.0), V3::default(), v3(0.03, 0.06, 0.03)), &gold);
            b.limb(&at, v3(0.06, 0.1, 0.0), v3(0.15, 0.22, 0.0), 0.012, false, &gold);
            b.add(Shape::RingThin, at * M4::trs(v3(-0.08, 0.13, 0.0), v3(FRAC_PI_2, 0.0, 0.0), v3(0.05, 0.05, 0.05)), &gold);
        }
        "dates" => {
            b.blob(&at, v3(0.0, 0.03, 0.0), v3(0.13, 0.04, 0.13), V3::default(), &Material::rgb([230, 225, 215]));
            for i in 0..7 {
                let a = i as f32 / 7.0 * TAU;
                b.blob(&at, v3(0.06 * a.cos(), 0.07, 0.06 * a.sin()), v3(0.025, 0.018, 0.04), v3(0.0, a, 0.0), &c.clone().shiny(0.5));
            }
        }
        "lantern" => {
            let gold = c.clone().shiny(0.7);
            b.add(Shape::Cylinder, at * M4::scale(v3(0.08, 0.02, 0.08)), &gold);
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 0.02, 0.0), V3::default(), v3(0.065, 0.2, 0.065)), &Material::rgb([255, 200, 90]).glowing(0.9));
            b.add(Shape::Cone, at * M4::trs(v3(0.0, 0.22, 0.0), V3::default(), v3(0.09, 0.12, 0.09)), &gold);
            b.add(Shape::RingThin, at * M4::trs(v3(0.0, 0.37, 0.0), v3(FRAC_PI_2, 0.0, 0.0), v3(0.035, 0.035, 0.035)), &gold);
        }
        "crescent" => {
            let lift = at * M4::translate(v3(0.0, 1.9, 0.0));
            for i in 0..9 {
                let a = PI * 0.15 + i as f32 / 8.0 * PI * 1.1;
                let r = 0.06 + 0.05 * (1.0 - ((i as f32 / 8.0) * 2.0 - 1.0).abs());
                b.blob(&lift, v3(0.25 * a.cos(), 0.25 * a.sin(), 0.0), v3(r, r, r * 0.6), V3::default(), &c.clone().glowing(0.5));
            }
        }
        "tv" => {
            b.block(&at, v3(0.0, 1.3, 0.0), v3(0.55, 0.32, 0.03), V3::default(), &c.clone().shiny(0.6));
            let screen = match tex {
                Some(t) => Material { texture: Some(t), ..Material::rgb([255, 255, 255]).plain() },
                None => Material::rgb([70, 140, 230]).glowing(0.6).plain(),
            };
            b.add(Shape::Card, at * M4::trs(v3(0.0, 1.3, 0.032), V3::default(), v3(0.51, 0.29, 1.0)), &screen);
        }
        "board" => {
            b.block(&at, v3(0.0, 1.35, 0.0), v3(0.8, 0.45, 0.02), V3::default(), &Material::rgb([190, 190, 200]));
            b.block(&at, v3(0.0, 1.35, 0.02), v3(0.76, 0.41, 0.004), V3::default(), &c.clone().plain());
            for i in 0..3 {
                b.block(
                    &at,
                    v3(-0.3 + 0.08 * i as f32, 1.5 - 0.15 * i as f32, 0.026),
                    v3(0.3 - 0.06 * i as f32, 0.012, 0.002),
                    V3::default(),
                    &Material::rgb([60, 90, 170]).plain(),
                );
            }
        }
        "clock" => {
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 1.8, 0.0), v3(FRAC_PI_2, 0.0, 0.0), v3(0.18, 0.03, 0.18)), &c);
            b.add(Shape::Ring, at * M4::trs(v3(0.0, 1.8, 0.03), v3(FRAC_PI_2, 0.0, 0.0), v3(0.18, 0.1, 0.18)), &dark);
            b.block(&at, v3(0.0, 1.85, 0.035), v3(0.008, 0.06, 0.004), V3::default(), &dark.clone().plain());
            b.block(&at, v3(0.03, 1.8, 0.035), v3(0.04, 0.008, 0.004), V3::default(), &dark.clone().plain());
        }
        "window" => {
            b.block(&at, v3(0.0, 1.4, 0.0), v3(0.5, 0.55, 0.02), V3::default(), &white);
            b.block(&at, v3(0.0, 1.4, 0.015), v3(0.45, 0.5, 0.004), V3::default(), &c.clone().glowing(0.5).plain());
            b.block(&at, v3(0.0, 1.4, 0.022), v3(0.02, 0.5, 0.004), V3::default(), &white.clone().plain());
            b.block(&at, v3(0.0, 1.4, 0.022), v3(0.45, 0.02, 0.004), V3::default(), &white.clone().plain());
        }
        "tree" => {
            b.limb(&at, v3(0.0, 0.0, 0.0), v3(0.0, 1.1, 0.0), 0.09, false, &trunk);
            for (x, y, r) in [(0.0, 1.55, 0.55), (-0.3, 1.3, 0.38), (0.32, 1.32, 0.4), (0.05, 1.95, 0.36)] {
                b.blob(&at, v3(x, y, 0.0), v3(r, r * 0.9, r), V3::default(), &leaf);
            }
        }
        "palm" => {
            for i in 0..8 {
                let y = i as f32 * 0.28;
                b.blob(&at, v3(0.02 * i as f32, y + 0.14, 0.0), v3(0.1, 0.15, 0.1), V3::default(), &trunk.darker(1.0 - 0.03 * (i % 2) as f32));
            }
            let crown = at * M4::translate(v3(0.16, 2.3, 0.0));
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                let f = crown * M4::rot_y(a) * M4::rot_x(1.0);
                b.blob(&f, v3(0.0, 0.38, 0.0), v3(0.09, 0.42, 0.03), V3::default(), &leaf);
            }
            for i in 0..4 {
                let a = i as f32 / 4.0 * TAU;
                b.blob(&crown, v3(0.07 * a.cos(), -0.08, 0.07 * a.sin()), v3(0.05, 0.07, 0.05), V3::default(), &Material::rgb([170, 100, 40]));
            }
        }
        "bush" => {
            for (x, r) in [(-0.2, 0.25), (0.15, 0.3), (0.0, 0.22)] {
                b.blob(&at, v3(x, r * 0.8, 0.0), v3(r, r * 0.85, r), V3::default(), &leaf);
            }
        }
        "rock" => b.blob(&at, v3(0.0, 0.15, 0.0), v3(0.35, 0.22, 0.28), v3(0.0, 0.4, 0.15), &c),
        "building" => {
            b.block(&at, v3(0.0, 1.6, 0.0), v3(0.6, 1.6, 0.5), V3::default(), &c);
            let glass = Material::rgb([120, 180, 230]).glowing(0.2).plain();
            for row in 0..6 {
                for col in 0..3 {
                    b.block(&at, v3(-0.35 + col as f32 * 0.35, 0.45 + row as f32 * 0.48, 0.505), v3(0.11, 0.15, 0.004), V3::default(), &glass);
                }
            }
        }
        "car" => {
            b.block(&at, v3(0.0, 0.32, 0.0), v3(0.42, 0.14, 0.85), V3::default(), &c.clone().shiny(0.8));
            b.block(&at, v3(0.0, 0.56, -0.05), v3(0.38, 0.12, 0.45), V3::default(), &c.clone().shiny(0.8));
            b.block(&at, v3(0.0, 0.56, -0.05), v3(0.385, 0.09, 0.4), V3::default(), &Material::rgb([140, 190, 230]).shiny(0.9));
            for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                b.add(Shape::Cylinder, at * M4::trs(v3(0.42 * x - 0.06 * x, 0.18, 0.55 * z), v3(0.0, 0.0, FRAC_PI_2), v3(0.18, 0.12, 0.18)), &dark);
            }
        }
        "ball" => {
            b.blob(&at, v3(0.0, 0.11, 0.0), v3(0.11, 0.11, 0.11), V3::default(), &c);
            for i in 0..5 {
                let a = i as f32 / 5.0 * TAU;
                b.blob(&at, v3(0.1 * a.cos(), 0.11 + 0.03 * a.sin(), 0.1 * a.sin()), v3(0.03, 0.03, 0.03), V3::default(), &dark.clone().plain());
            }
        }
        "balloon" => {
            for (i, x) in [-0.18f32, 0.0, 0.18].iter().enumerate() {
                let col = [[240, 80, 110], [80, 160, 240], [250, 200, 70]][i];
                let y = 1.6 + 0.12 * (i % 2) as f32;
                b.blob(&at, v3(*x, y, 0.0), v3(0.15, 0.19, 0.15), V3::default(), &Material::rgb(col).shiny(0.9));
                b.limb(&at, v3(*x, y - 0.19, 0.0), v3(0.0, 0.7, 0.0), 0.004, false, &dark);
            }
        }
        "trophy" => {
            let gold = c.clone().shiny(0.9);
            b.block(&at, v3(0.0, 0.03, 0.0), v3(0.07, 0.03, 0.07), V3::default(), &dark);
            b.limb(&at, v3(0.0, 0.06, 0.0), v3(0.0, 0.16, 0.0), 0.015, false, &gold);
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 0.16, 0.0), V3::default(), v3(0.07, 0.12, 0.07)), &gold);
            for s in [-1.0f32, 1.0] {
                b.add(Shape::RingThin, at * M4::trs(v3(0.075 * s, 0.23, 0.0), v3(FRAC_PI_2, 0.0, 0.0), v3(0.035, 0.035, 0.035)), &gold);
            }
        }
        "star" => star(b, &(at * M4::translate(v3(0.0, 1.8, 0.0))), &c.clone().glowing(0.3)),
        "heart" => {
            let h = at * M4::translate(v3(0.0, 1.6, 0.0));
            for s in [-1.0f32, 1.0] {
                b.blob(&h, v3(0.09 * s, 0.05, 0.0), v3(0.12, 0.12, 0.08), V3::default(), &c);
            }
            b.add(Shape::Cone, h * M4::trs(v3(0.0, 0.03, 0.0), v3(PI, 0.0, 0.0), v3(0.2, 0.25, 0.08)), &c);
        }
        "cloud" => {
            let h = at * M4::translate(v3(0.0, 2.4, 0.0));
            for (x, y, r) in [(-0.3, 0.0, 0.22), (0.0, 0.08, 0.3), (0.3, 0.0, 0.22), (0.12, -0.05, 0.2)] {
                b.blob(&h, v3(x, y, 0.0), v3(r, r * 0.8, r * 0.7), V3::default(), &c);
            }
        }
        "sun" => {
            let h = at * M4::translate(v3(0.0, 2.6, 0.0));
            b.blob(&h, V3::default(), v3(0.35, 0.35, 0.2), V3::default(), &c.clone().glowing(0.8));
            for i in 0..10 {
                let a = i as f32 / 10.0 * TAU;
                b.add(Shape::Cone, h * M4::rot_z(a) * M4::trs(v3(0.0, 0.42, 0.0), V3::default(), v3(0.06, 0.16, 0.03)), &c.clone().glowing(0.8));
            }
        }
        "picture" => {
            let a = tex.as_ref().map(|t| t.aspect()).unwrap_or(0.75).clamp(0.3, 3.0);
            let (w, h) = if a >= 1.0 { (0.45, 0.45 / a) } else { (0.45 * a, 0.45) };
            b.block(&at, v3(0.0, 1.0, -0.02), v3(w + 0.03, h + 0.03, 0.015), V3::default(), &c);
            let face = match tex {
                Some(t) => Material { texture: Some(t), ..Material::rgb([255, 255, 255]).plain() },
                None => Material::rgb([180, 200, 220]).plain(),
            };
            b.add(Shape::Card, at * M4::trs(v3(0.0, 1.0, 0.0), V3::default(), v3(w, h, 1.0)), &face);
            b.limb(&at, v3(0.0, 0.0, -0.05), v3(0.0, 1.0 - h, -0.03), 0.015, false, &dark);
            b.add(Shape::Cylinder, at * M4::trs(v3(0.0, 0.0, -0.05), V3::default(), v3(0.15, 0.02, 0.15)), &dark);
        }
        "pedestal" => {
            b.add(Shape::Cylinder, at * M4::scale(v3(0.28, 0.6, 0.28)), &c.clone().shiny(0.3));
        }
        _ => {
            // Unknown: a neutral rounded block, so the scene still works.
            b.blob(&at, v3(0.0, 0.2, 0.0), v3(0.2, 0.2, 0.2), V3::default(), &c);
        }
    }
}

fn star(b: &mut Builder, at: &M4, mat: &Material) {
    for i in 0..5 {
        let a = i as f32 / 5.0 * TAU;
        b.add(Shape::Cone, *at * M4::rot_z(a) * M4::scale(v3(0.1, 0.28, 0.06)), mat);
    }
    b.blob(at, V3::default(), v3(0.12, 0.12, 0.07), V3::default(), mat);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_object_builds_and_has_both_names() {
        for k in PROPS {
            let mut b = Builder::new(false);
            build(&mut b, k.id, &M4::IDENTITY, None, None);
            assert!(!b.parts.is_empty(), "{}", k.id);
            assert!(!k.en.is_empty() && !k.ar.is_empty());
        }
        let ids: std::collections::HashSet<_> = PROPS.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), PROPS.len(), "ids are unique");
    }

    #[test]
    fn a_product_photo_goes_on_the_box_front() {
        let tex = Arc::new(Texture { width: 2, height: 4, data: vec![255; 32] });
        let mut b = Builder::new(false);
        build(&mut b, "productBox", &M4::IDENTITY, None, Some(tex));
        assert!(b.parts.iter().any(|p| p.mat.texture.is_some()));
    }
}
