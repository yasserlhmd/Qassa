//! Places around the characters: rooms (studio, office, kitchen, classroom,
//! living room, majlis, shop), outdoors (park, beach, desert, city, night)
//! and space. Each is a floor, a back wall or sky, and a few objects.

use crate::math::{v3, M4, V3};
use crate::mesh::{Builder, Material, Shape};
use crate::props;

pub struct Place {
    pub id: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    pub words: &'static [&'static str],
    /// Sky (or wall glow) from top to bottom.
    pub sky: ([u8; 3], [u8; 3]),
    pub floor: [u8; 3],
    /// Back wall colour; None outdoors.
    pub wall: Option<[u8; 3]>,
}

macro_rules! place {
    ($id:expr, $en:expr, $ar:expr, [$($w:expr),*], $sky:expr, $floor:expr, $wall:expr) => {
        Place { id: $id, en: $en, ar: $ar, words: &[$($w),*], sky: $sky, floor: $floor, wall: $wall }
    };
}

pub const PLACES: &[Place] = &[
    place!("studio", "Studio", "استوديو", ["studio", "plain", "استوديو", "ستوديو", "خلفيه ساده"], ([235, 238, 245], [205, 212, 228]), [215, 220, 232], None),
    place!("office", "Office", "مكتب", ["office", "work", "مكتب", "دوام", "شركه"], ([200, 225, 245], [200, 225, 245]), [150, 120, 95], Some([232, 228, 220])),
    place!("kitchen", "Kitchen", "مطبخ", ["kitchen", "cooking", "مطبخ", "طبخ"], ([220, 235, 240], [220, 235, 240]), [210, 200, 185], Some([245, 240, 228])),
    place!(
        "classroom",
        "Classroom",
        "فصل",
        ["classroom", "school", "lesson", "فصل", "صف", "مدرسه", "درس"],
        ([220, 235, 245], [220, 235, 245]),
        [180, 150, 120],
        Some([238, 232, 210])
    ),
    place!(
        "living",
        "Living room",
        "صالة",
        ["living room", "home", "house", "صاله", "البيت", "غرفه جلوس"],
        ([230, 230, 240], [230, 230, 240]),
        [170, 130, 100],
        Some([236, 222, 205])
    ),
    place!(
        "majlis",
        "Majlis",
        "مجلس",
        ["majlis", "diwan", "مجلس", "ديوانيه", "ديوان"],
        ([235, 225, 205], [235, 225, 205]),
        [160, 50, 50],
        Some([232, 215, 185])
    ),
    place!("shop", "Shop", "متجر", ["shop", "store", "متجر", "محل", "دكان"], ([240, 240, 245], [240, 240, 245]), [225, 225, 230], Some([250, 245, 240])),
    place!(
        "park",
        "Park",
        "حديقة",
        ["park", "garden", "outside", "outdoors", "حديقه", "منتزه", "برا"],
        ([120, 190, 245], [200, 230, 250]),
        [110, 180, 90],
        None
    ),
    place!("beach", "Beach", "شاطئ", ["beach", "sea", "شاطئ", "بحر", "شاطي"], ([90, 180, 240], [190, 230, 250]), [240, 215, 160], None),
    place!("desert", "Desert", "صحراء", ["desert", "sand", "dunes", "صحراء", "صحرا", "بر", "رمال"], ([140, 190, 240], [250, 220, 180]), [230, 190, 130], None),
    place!("city", "City", "مدينة", ["city", "street", "town", "مدينه", "شارع"], ([150, 195, 240], [215, 230, 245]), [150, 150, 158], None),
    place!("night", "Night", "ليل", ["night", "evening", "ليل", "الليل", "مسا"], ([12, 18, 45], [45, 40, 90]), [40, 45, 70], None),
    place!("space", "Space", "فضاء", ["space", "stars", "galaxy", "فضاء", "الفضاء", "نجوم"], ([5, 5, 20], [25, 15, 50]), [70, 70, 90], None),
];

pub fn place(id: &str) -> Option<&'static Place> {
    PLACES.iter().find(|p| p.id == id)
}

fn tinted(c: [u8; 3], tint: Option<[u8; 3]>) -> Material {
    match tint {
        Some(t) => Material::rgb([
            ((c[0] as u16 + t[0] as u16 * 2) / 3) as u8,
            ((c[1] as u16 + t[1] as u16 * 2) / 3) as u8,
            ((c[2] as u16 + t[2] as u16 * 2) / 3) as u8,
        ]),
        None => Material::rgb(c),
    }
}

/// Builds the floor, walls and the place's own objects.
pub fn build(b: &mut Builder, p: &Place, tint: Option<[u8; 3]>) {
    let id = M4::IDENTITY;
    b.group = 1000;
    let floor = tinted(p.floor, if p.wall.is_some() { None } else { tint });
    b.block(&id, v3(0.0, -0.05, -6.0), v3(30.0, 0.05, 14.0), V3::default(), &floor.plain());
    let put = |b: &mut Builder, kind: &str, x: f32, z: f32, turn: f32, colour: Option<[u8; 3]>| {
        props::build(b, kind, &(M4::translate(v3(x, 0.0, z)) * M4::rot_y(turn)), colour.map(Material::rgb), None);
    };
    if let Some(wall) = p.wall {
        let w = tinted(wall, tint);
        b.next_group();
        b.block(&id, v3(0.0, 2.5, -2.6), v3(30.0, 2.6, 0.05), V3::default(), &w.clone().plain());
        // A skirting line along the bottom.
        b.block(&id, v3(0.0, 0.06, -2.53), v3(30.0, 0.06, 0.02), V3::default(), &w.darker(0.8).plain());
    }
    match p.id {
        "studio" => {}
        "office" => {
            put(b, "window", -1.2, -2.5, 0.0, None);
            put(b, "window", 1.2, -2.5, 0.0, None);
            put(b, "shelf", 2.4, -2.35, 0.0, None);
            put(b, "plant", -2.3, -2.1, 0.0, None);
            put(b, "clock", 0.0, -2.52, 0.0, None);
        }
        "kitchen" => {
            let counter = Material::rgb([230, 230, 235]);
            b.next_group();
            b.block(&id, v3(0.0, 0.45, -2.25), v3(3.5, 0.45, 0.3), V3::default(), &Material::rgb([120, 150, 175]));
            b.block(&id, v3(0.0, 0.92, -2.25), v3(3.55, 0.03, 0.33), V3::default(), &counter);
            b.block(&id, v3(0.0, 1.9, -2.4), v3(3.5, 0.3, 0.18), V3::default(), &Material::rgb([120, 150, 175]));
            put(b, "cup", -0.8, -2.15, 0.0, None);
            props::build(b, "plant", &(M4::translate(v3(1.3, 0.95, -2.2)) * M4::scale(v3(0.5, 0.5, 0.5))), None, None);
            put(b, "window", 0.0, -2.52, 0.0, None);
        }
        "classroom" => {
            put(b, "board", 0.0, -2.5, 0.0, Some([40, 80, 60]));
            put(b, "clock", 1.9, -2.52, 0.0, None);
            put(b, "desk", -2.0, -1.2, 0.3, None);
            put(b, "shelf", -2.6, -2.35, 0.0, None);
        }
        "living" => {
            put(b, "sofa", 0.0, -2.0, 0.0, None);
            put(b, "lamp", -1.4, -2.1, 0.0, None);
            put(b, "plant", 1.5, -2.1, 0.0, None);
            put(b, "picture", 0.0, -2.5, 0.0, Some([200, 170, 120]));
            put(b, "tv", 2.6, -2.45, -0.3, None);
        }
        "majlis" => {
            // Floor cushions along the wall, a rug, a coffee pot.
            let cushion = tinted([150, 40, 45], tint);
            b.next_group();
            b.block(&id, v3(0.0, 0.15, -2.2), v3(3.5, 0.15, 0.35), V3::default(), &cushion);
            b.block(&id, v3(0.0, 0.5, -2.45), v3(3.5, 0.22, 0.1), V3::default(), &cushion.darker(0.85));
            b.block(&id, v3(0.0, 0.005, -0.4), v3(1.6, 0.005, 1.0), V3::default(), &Material::rgb([180, 60, 50]).plain());
            b.block(&id, v3(0.0, 0.01, -0.4), v3(1.4, 0.005, 0.85), V3::default(), &Material::rgb([220, 180, 110]).plain());
            props::build(b, "dallah", &M4::translate(v3(-1.3, 0.3, -2.0)), None, None);
            props::build(b, "lantern", &M4::translate(v3(1.4, 0.3, -2.1)), None, None);
        }
        "shop" => {
            for x in [-1.8f32, 1.8] {
                put(b, "shelf", x, -2.35, 0.0, Some([235, 235, 240]));
            }
            put(b, "table", 0.0, -1.6, 0.0, Some([240, 240, 245]));
            for (i, x) in [-0.4f32, 0.0, 0.4].iter().enumerate() {
                props::build(b, "box", &M4::translate(v3(*x, 0.74, -1.6)), Some(Material::rgb([[230, 120, 90], [90, 160, 220], [240, 200, 80]][i])), None);
            }
        }
        "park" => {
            put(b, "tree", -2.4, -3.5, 0.0, None);
            put(b, "tree", 2.8, -4.5, 0.0, None);
            put(b, "bush", 1.6, -2.5, 0.0, None);
            put(b, "bush", -1.2, -3.0, 0.0, None);
            put(b, "cloud", -1.0, -8.0, 0.0, None);
            put(b, "cloud", 2.5, -9.0, 0.0, None);
        }
        "beach" => {
            b.next_group();
            b.block(&id, v3(0.0, -0.03, -9.0), v3(40.0, 0.04, 4.0), V3::default(), &Material::rgb([60, 150, 210]).shiny(0.6).plain());
            put(b, "palm", -2.4, -2.5, 0.3, None);
            put(b, "ball", 1.4, -0.8, 0.0, Some([250, 90, 90]));
            put(b, "sun", 2.5, -12.0, 0.0, None);
        }
        "desert" => {
            let sand = tinted([225, 180, 120], tint);
            b.next_group();
            for (x, z, r) in [(-4.0f32, -9.0f32, 4.0f32), (3.5, -11.0, 5.0), (0.0, -14.0, 6.0)] {
                b.blob(&id, v3(x, -r * 0.6, z), v3(r, r * 0.8, r * 0.7), V3::default(), &sand);
            }
            put(b, "palm", 2.6, -3.5, 0.0, None);
            put(b, "rock", -1.8, -2.0, 0.0, Some([200, 150, 100]));
            put(b, "sun", -2.0, -14.0, 0.0, None);
        }
        "city" => {
            for (i, x) in [-4.0f32, -2.5, -1.0, 1.2, 2.8, 4.3].iter().enumerate() {
                let h = 1.0 + (i * 37 % 5) as f32 * 0.35;
                let col = [[200, 205, 215], [170, 190, 210], [220, 210, 195], [185, 200, 220]][i % 4];
                props::build(
                    b,
                    "building",
                    &(M4::translate(v3(*x, 0.0, -6.0 - (i % 2) as f32 * 1.5)) * M4::scale(v3(1.0, h, 1.0))),
                    Some(Material::rgb(col)),
                    None,
                );
            }
            b.next_group();
            b.block(&id, v3(0.0, 0.002, -1.5), v3(30.0, 0.004, 1.0), V3::default(), &Material::rgb([80, 82, 90]).plain());
            put(b, "car", -2.2, -1.6, std::f32::consts::FRAC_PI_2, None);
        }
        "night" => {
            put(b, "crescent", 1.8, -8.0, 0.0, None);
            for (i, x) in [-3.0f32, -1.5, 1.0, 3.2].iter().enumerate() {
                props::build(
                    b,
                    "building",
                    &(M4::translate(v3(*x, 0.0, -7.0)) * M4::scale(v3(1.0, 0.8 + i as f32 * 0.2, 1.0))),
                    Some(Material::rgb([40, 45, 80])),
                    None,
                );
            }
        }
        "space" => {
            b.next_group();
            b.blob(&id, v3(-2.5, 2.8, -10.0), v3(1.4, 1.4, 1.4), V3::default(), &Material::rgb([230, 120, 80]));
            b.add(Shape::Ring, M4::trs(v3(-2.5, 2.8, -10.0), v3(0.3, 0.0, 0.25), v3(2.3, 0.3, 2.3)), &Material::rgb([240, 200, 150]));
            b.blob(&id, v3(3.0, 4.0, -14.0), v3(0.6, 0.6, 0.6), V3::default(), &Material::rgb([120, 180, 250]));
        }
        _ => {}
    }
}

/// The sky or the wall's glow at height `y` (0 top, 1 bottom), with a few
/// stars at night and in space.
pub fn sky(p: &Place, tint: Option<[u8; 3]>, x: f32, y: f32) -> [f32; 4] {
    let (top, bottom) = p.sky;
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * y) / 255.0;
    let mut c = [mix(top[0], bottom[0]), mix(top[1], bottom[1]), mix(top[2], bottom[2]), 1.0];
    if let (Some(t), true) = (tint, p.id == "studio") {
        for k in 0..3 {
            c[k] = c[k] * 0.4 + t[k] as f32 / 255.0 * 0.6 * (1.0 - y * 0.15);
        }
    }
    if p.id == "night" || p.id == "space" {
        let gx = (x * 90.0).floor();
        let gy = (y * 160.0).floor();
        let h = crate::math::hash01((gx as i64 * 7919 + gy as i64 * 104_729) as u64);
        if h > 0.985 && y < 0.7 {
            c = [1.0, 1.0, 0.95, 1.0];
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_builds() {
        for p in PLACES {
            let mut b = Builder::new(false);
            build(&mut b, p, None);
            assert!(!b.parts.is_empty(), "{}", p.id);
            assert_eq!(sky(p, None, 0.5, 0.5)[3], 1.0);
        }
    }
}
