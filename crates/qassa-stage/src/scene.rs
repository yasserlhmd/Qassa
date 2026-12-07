//! A whole scene for one frame: where everyone stands, what they hold or
//! stand near, how the camera frames them, and the picture it makes.

use crate::animate::{pose_at, VoiceNow};
use crate::figure;
use crate::math::{smooth, v3, M4, V3};
use crate::mesh::{Builder, Material, Part, Shape, Texture};
use crate::model::Model;
use crate::places;
use crate::props;
use crate::raster::{draw, Camera, Picture};
use qassa_timeline::{hex_rgb, CameraMove, Id, Shot, Stage, StageStyle, Time};
use std::collections::HashMap;
use std::sync::Arc;

/// What a scene needs from outside: voices heard now, pictures and 3D files.
#[derive(Default)]
pub struct Inputs<'a> {
    /// By character id.
    pub voices: HashMap<Id, VoiceNow<'a>>,
    /// By file path.
    pub images: HashMap<String, Arc<Texture>>,
    pub models: HashMap<String, Arc<Model>>,
}

/// Things put on a table or a stand rest on its top.
fn surface_under(stage: &Stage, i: usize) -> Option<(f32, f32, f32)> {
    let p = &stage.props[i];
    let kind = props::kind(&p.kind)?;
    if !kind.small {
        return None;
    }
    stage
        .props
        .iter()
        .enumerate()
        .filter(|(j, q)| *j != i && props::kind(&q.kind).is_some_and(|k| k.top > 0.0))
        .map(|(_, q)| (q, (q.x - p.x).abs()))
        .filter(|(_, d)| *d < 0.5)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(q, _)| (q.x, z_of(stage, q), props::kind(&q.kind).map(|k| k.top).unwrap_or(0.0) * q.scale))
}

fn prop_x(x: f32) -> f32 {
    x * 1.6
}

fn prop_z(depth: f32) -> f32 {
    0.7 - depth * 2.6
}

/// Where an object stands front to back: a desk or table where someone
/// stands goes in front of them, so they stand behind it.
fn z_of(stage: &Stage, p: &qassa_timeline::Prop) -> f32 {
    let furniture = matches!(p.kind.as_str(), "desk" | "table" | "pedestal");
    if furniture && p.depth < 0.6 && stage.figures.iter().any(|f| (f.at - prop_x(p.x)).abs() < 0.7) {
        return 0.5;
    }
    prop_z(p.depth)
}

/// Builds every part of the scene at `t` seconds into it.
pub fn parts(stage: &Stage, t: f32, inputs: &Inputs) -> Vec<Part> {
    let low = stage.style == StageStyle::LowPoly;
    let mut b = Builder::new(low);
    let tint = stage.tint.as_deref().and_then(hex_rgb);
    if let Some(p) = places::place(&stage.place) {
        if stage.backdrop.is_none() {
            places::build(&mut b, p, tint);
        } else {
            // A picture behind: keep only the floor so people stand on something.
            let floor = Material::rgb(p.floor).plain();
            b.block(&M4::IDENTITY, v3(0.0, -0.05, -6.0), v3(30.0, 0.05, 14.0), V3::default(), &floor);
        }
    }
    b.group = 1;
    let n = stage.figures.len();
    for (i, f) in stage.figures.iter().enumerate() {
        b.next_group();
        // Two or more face each other a little.
        let face_in = if n > 1 { -f.at * 0.35 } else { 0.0 };
        let root = M4::translate(v3(f.at, 0.0, 0.0)) * M4::rot_y(f.turn.to_radians() + face_in);
        let voice = inputs.voices.get(&f.id);
        let pose = pose_at(f, t, voice);
        figure::build(&mut b, &root, &f.look, &pose);
        if !stage.place.is_empty() || stage.backdrop.is_some() {
            // A soft shadow on the floor.
            let shade = Material::rgb([0, 0, 0]).plain();
            let mut sh = shade.clone();
            sh.colour = [0.0, 0.0, 0.0];
            b.next_group();
            b.parts.push(Part {
                mesh: crate::mesh::shape(Shape::Cylinder, false),
                xf: M4::trs(v3(f.at, 0.001, 0.02), V3::default(), v3(0.32, 0.002, 0.22)),
                mat: dim(&stage.place),
                group: 900 + i as u32,
            });
        }
    }
    for (i, p) in stage.props.iter().enumerate() {
        let (x, z, y) = match surface_under(stage, i) {
            Some((sx, sz, top)) => (prop_x(sx) + (p.x - sx) * 0.6, sz - 0.05, top),
            None => (prop_x(p.x), z_of(stage, p), 0.0),
        };
        let mut at = M4::translate(v3(x, y, z));
        // A laptop on a desk someone stands behind faces them, not the camera.
        if p.kind == "laptop" && y > 0.0 && stage.figures.iter().any(|f| (f.at - x).abs() < 0.6) {
            at = at * M4::rot_y(std::f32::consts::PI);
        }
        if p.spin {
            at = at * M4::rot_y(t * 0.9);
        }
        let mut extra = 1.0;
        let lone_product = matches!(p.kind.as_str(), "productBox" | "bottle") && y == 0.0;
        if lone_product {
            // A product alone stands on a stand, at a height people see it.
            props::build(&mut b, "pedestal", &M4::translate(v3(x, 0.0, z)), Some(Material::rgb([236, 236, 242])), None);
            at = M4::translate(v3(x, 0.6, z)) * if p.spin { M4::rot_y(t * 0.9) } else { M4::IDENTITY };
            extra = 1.6;
        }
        at = at * M4::scale(v3(p.scale * extra, p.scale * extra, p.scale * extra));
        let colour = p.colour.as_deref().and_then(hex_rgb).map(Material::rgb);
        let tex = p.image.as_ref().and_then(|f| inputs.images.get(f).cloned());
        if p.kind == "model" {
            if let Some(m) = p.model.as_ref().and_then(|f| inputs.models.get(f)) {
                b.next_group();
                m.place(&mut b, &at, 1.0);
            }
            continue;
        }
        props::build(&mut b, &p.kind, &at, colour, tex);
    }
    b.parts
}

fn dim(place: &str) -> Material {
    let mut m = Material::rgb([0, 0, 0]).plain();
    let floor = places::place(place).map(|p| p.floor).unwrap_or([200, 200, 200]);
    m.colour = floor.map(|c| c as f32 / 255.0 * 0.72);
    m
}

/// Where the camera is at `t` seconds into the scene.
pub fn camera(stage: &Stage, t: f32, aspect: f32) -> Camera {
    let fov = 0.72f32;
    let (cx, spread, eye_y) = if stage.figures.is_empty() {
        let xs: Vec<f32> = stage.props.iter().map(|p| prop_x(p.x)).collect();
        let cx = if xs.is_empty() { 0.0 } else { xs.iter().sum::<f32>() / xs.len() as f32 };
        let spread = xs.iter().fold(0.0f32, |a, x| a.max((x - cx).abs() * 2.0));
        (cx, spread, 1.0)
    } else {
        let xs: Vec<f32> = stage.figures.iter().map(|f| f.at).collect();
        let lo = xs.iter().copied().fold(f32::MAX, f32::min);
        let hi = xs.iter().copied().fold(f32::MIN, f32::max);
        let eye = stage.figures.iter().map(|f| figure::eye_height(f.look.kind)).fold(0.0f32, f32::max);
        ((lo + hi) / 2.0, hi - lo, eye)
    };
    let props_only = stage.figures.is_empty();
    let (ty, mut dist): (f32, f32) = match (stage.shot, props_only) {
        (_, true) => (0.62, 1.9),
        (Shot::Close, _) => (eye_y - 0.08, 1.05),
        (Shot::Medium, _) => (eye_y - 0.42, 2.0),
        (Shot::Wide, _) => (0.9, 3.9),
    };
    // Everyone fits across, even in a tall phone frame.
    let hfov = 2.0 * ((fov / 2.0).tan() * aspect).atan();
    let need = (spread / 2.0 + if stage.shot == Shot::Close { 0.3 } else { 0.55 }) / (hfov / 2.0).tan();
    dist = dist.max(need);
    let d = stage.duration.as_seconds() as f32;
    let target = v3(cx, ty, 0.0);
    let mut eye = v3(cx, ty + 0.12, dist);
    match stage.camera {
        CameraMove::Still => {}
        CameraMove::Drift => {
            eye = eye + v3((t * 0.45).sin() * 0.06 * dist, (t * 0.33).sin() * 0.025 * dist, 0.0);
        }
        CameraMove::Orbit => {
            let a = (t * 0.35).sin() * 0.6;
            eye = target + v3(a.sin() * dist, 0.12, a.cos() * dist);
        }
        CameraMove::PushIn => {
            let k = 1.0 - 0.22 * smooth(t / d.max(0.1));
            eye = target + (eye - target) * k;
        }
    }
    Camera { eye, target, fov_y: fov }
}

/// Draws the scene as it is at timeline time `at`.
pub fn render(stage: &Stage, at: Time, width: u32, height: u32, inputs: &Inputs) -> Picture {
    let t = ((at - stage.start).as_seconds() as f32).max(0.0);
    let parts = parts(stage, t, inputs);
    let cam = camera(stage, t, width as f32 / height.max(1) as f32);
    let place = places::place(&stage.place);
    let tint = stage.tint.as_deref().and_then(hex_rgb);
    let backdrop = stage.backdrop.as_ref().and_then(|f| inputs.images.get(f).cloned());
    let aspect = width as f32 / height.max(1) as f32;
    let neon = stage.style == StageStyle::Neon;
    let bg = move |x: f32, y: f32| -> [f32; 4] {
        if let Some(tex) = &backdrop {
            // Cover the frame, cut evenly on the long side.
            let ta = tex.aspect();
            let (u, v) = if ta > aspect { (0.5 + (x - 0.5) * aspect / ta, y) } else { (x, 0.5 + (y - 0.5) * ta / aspect) };
            return tex.sample(u, v);
        }
        match place {
            Some(p) => {
                let c = places::sky(p, tint, x, y);
                if neon {
                    [c[0] * 0.25, c[1] * 0.25, c[2] * 0.3, 1.0]
                } else {
                    c
                }
            }
            None => [0.0; 4],
        }
    };
    draw(&parts, &cam, stage.style, width, height, &bg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::{Figure, FigureLook, Prop};

    pub fn stage(place: &str) -> Stage {
        Stage {
            id: "s".into(),
            start: Time::ZERO,
            duration: Time::from_seconds(4.0),
            style: StageStyle::Cartoon,
            shot: Shot::Medium,
            camera: CameraMove::Drift,
            place: place.into(),
            backdrop: None,
            tint: None,
            figures: vec![Figure { id: "f".into(), name: String::new(), look: FigureLook::default(), at: 0.0, turn: 0.0, voice: None, moves: vec![] }],
            props: vec![],
            x: 0.5,
            y: 0.5,
            size: 1.0,
        }
    }

    #[test]
    fn see_through_without_a_place_and_full_with_one() {
        let pic = render(&stage(""), Time::from_seconds(1.0), 90, 160, &Inputs::default());
        assert_eq!(pic.data[3], 0, "corner see-through");
        let centre = (80 * 90 + 45) * 4;
        assert_eq!(pic.data[centre + 3], 255, "the character is in the middle");
        let pic = render(&stage("office"), Time::from_seconds(1.0), 90, 160, &Inputs::default());
        assert!(pic.data.chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn small_things_go_on_the_table() {
        let mut s = stage("studio");
        s.props = vec![
            Prop { id: "t".into(), kind: "table".into(), x: 0.5, depth: 0.3, scale: 1.0, colour: None, image: None, model: None, spin: false },
            Prop { id: "c".into(), kind: "cup".into(), x: 0.6, depth: 0.9, scale: 1.0, colour: None, image: None, model: None, spin: false },
        ];
        assert_eq!(surface_under(&s, 1).map(|s| s.2), Some(0.74));
        assert_eq!(z_of(&s, &s.props[0]), prop_z(0.3), "nobody stands there");
        assert_eq!(surface_under(&s, 0), None);
    }

    #[test]
    fn everyone_fits_in_a_tall_frame() {
        let mut s = stage("studio");
        s.figures.push(Figure { id: "g".into(), at: 1.2, ..s.figures[0].clone() });
        s.figures[0].at = -1.2;
        let tall = camera(&s, 0.0, 9.0 / 16.0);
        let wide = camera(&s, 0.0, 16.0 / 9.0);
        assert!(tall.eye.z > wide.eye.z, "steps back for a phone frame");
    }
}
