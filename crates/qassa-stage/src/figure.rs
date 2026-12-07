//! Characters: built from simple rounded shapes (no files to download), in
//! any look (woman, man, girl, boy or robot; skin, hair, hijab, ghutra, cap,
//! glasses, beard, robe), posed for each frame: breathing, blinking, lips
//! moving with the voice, and gestures such as waving or pointing.

use crate::math::{v3, M4, V3};
use crate::mesh::{Builder, Material, Shape};
use qassa_timeline::{FigureKind, FigureLook, HairStyle, HeadCover};

/// The mouth's shape: how open, how wide, how round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mouth {
    pub open: f32,
    pub wide: f32,
}

impl Mouth {
    pub const REST: Mouth = Mouth { open: 0.0, wide: 1.0 };

    pub fn mix(self, o: Mouth, t: f32) -> Mouth {
        Mouth { open: self.open + (o.open - self.open) * t, wide: self.wide + (o.wide - self.wide) * t }
    }
}

/// An arm: lifted forward, lifted out to the side, and the elbow bent (radians).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Arm {
    pub forward: f32,
    pub out: f32,
    pub elbow: f32,
}

impl Arm {
    pub const REST: Arm = Arm { forward: 0.08, out: 0.12, elbow: 0.15 };

    pub fn mix(self, o: Arm, t: f32) -> Arm {
        Arm { forward: self.forward + (o.forward - self.forward) * t, out: self.out + (o.out - self.out) * t, elbow: self.elbow + (o.elbow - self.elbow) * t }
    }
}

/// Everything that moves in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Head nod (down +), turn (left +), tilt, in radians.
    pub head: V3,
    /// 0 open .. 1 shut.
    pub blink: f32,
    pub mouth: Mouth,
    /// Eyebrows up (0 .. 1).
    pub brows: f32,
    /// Leaning sideways (radians) and breathing (0 .. 1).
    pub lean: f32,
    pub breath: f32,
    /// Up and down (a small bounce), in metres.
    pub bob: f32,
    pub shoulders: f32,
    pub left: Arm,
    pub right: Arm,
}

impl Default for Pose {
    fn default() -> Pose {
        Pose {
            head: V3::default(),
            blink: 0.0,
            mouth: Mouth::REST,
            brows: 0.0,
            lean: 0.0,
            breath: 0.0,
            bob: 0.0,
            shoulders: 0.0,
            left: Arm::REST,
            right: Arm::REST,
        }
    }
}

/// Sizes of a character, in metres (stylised: a big friendly head).
struct Body {
    scale: f32,
    head_scale: f32,
    shoulder_y: f32,
    shoulder_x: f32,
    hip_y: f32,
    head_y: f32,
    upper_arm: f32,
    forearm: f32,
}

fn body(kind: FigureKind) -> Body {
    let adult = Body { scale: 1.0, head_scale: 1.0, shoulder_y: 1.31, shoulder_x: 0.21, hip_y: 0.8, head_y: 1.6, upper_arm: 0.28, forearm: 0.27 };
    match kind {
        FigureKind::Girl | FigureKind::Boy => Body { scale: 0.7, head_scale: 1.22, ..adult },
        FigureKind::Man => Body { shoulder_x: 0.23, ..adult },
        _ => adult,
    }
}

/// How tall the character's eyes are, in metres from the floor.
pub fn eye_height(kind: FigureKind) -> f32 {
    let b = body(kind);
    (b.head_y + 0.02) * b.scale
}

fn mat(hex: &str, fallback: [u8; 3]) -> Material {
    Material::hex(hex, fallback)
}

/// Where a point on the front of the head is (head space, radius 1 squashed).
const HEAD_R: V3 = v3(0.19, 0.22, 0.2);

fn face_z(x: f32, y: f32) -> f32 {
    let k = 1.0 - (x / HEAD_R.x).powi(2) - (y / HEAD_R.y).powi(2);
    HEAD_R.z * k.max(0.0).sqrt()
}

/// Builds a character standing at `root` (feet on the floor, facing +z).
pub fn build(b: &mut Builder, root: &M4, look: &FigureLook, pose: &Pose) {
    let k = body(look.kind);
    let skin = mat(&look.skin, [224, 172, 138]);
    let top = mat(&look.top, [61, 123, 224]);
    let bottom = mat(&look.bottom, [43, 47, 58]);
    let hair = mat(&look.hair_colour, [59, 42, 32]);
    let cover = mat(&look.cover_colour, [255, 255, 255]);
    let robot = look.kind == FigureKind::Robot;
    let metal = top.clone().shiny(0.8);
    let shoe = Material::rgb([40, 38, 44]);
    let female = matches!(look.kind, FigureKind::Woman | FigureKind::Girl);
    let covered = look.cover == HeadCover::Hijab;
    let robe = look.robe;

    let root = *root * M4::scale(v3(k.scale, k.scale, k.scale)) * M4::translate(v3(0.0, pose.bob, 0.0));
    // The body leans and breathes from the hips.
    let torso = root * M4::translate(v3(0.0, k.hip_y, 0.0)) * M4::rot_z(pose.lean) * M4::translate(v3(0.0, -k.hip_y, 0.0));

    // Legs and feet.
    if robe {
        let long = &top;
        b.add(Shape::Cylinder, root * M4::translate(v3(0.0, 0.06, 0.0)) * M4::scale(v3(0.2, 0.95, 0.15)), long);
        b.blob(&torso, v3(0.0, 0.95, 0.0), v3(0.2, 0.25, 0.15), V3::default(), long);
        for s in [-1.0f32, 1.0] {
            b.blob(&root, v3(0.08 * s, 0.04, 0.05), v3(0.06, 0.04, 0.1), V3::default(), &shoe);
        }
    } else if !robot {
        for s in [-1.0f32, 1.0] {
            let hip = v3(0.09 * s, k.hip_y, 0.0);
            let knee = v3(0.09 * s, 0.43, 0.01);
            let ankle = v3(0.09 * s, 0.09, 0.0);
            b.limb(&root, hip, knee, 0.075, true, &bottom);
            b.limb(&root, knee, ankle, 0.065, true, &bottom);
            b.blob(&root, v3(0.09 * s, 0.045, 0.05), v3(0.065, 0.045, 0.11), V3::default(), &shoe);
        }
        b.blob(&torso, v3(0.0, k.hip_y - 0.02, 0.0), v3(if female { 0.17 } else { 0.165 }, 0.09, 0.108), V3::default(), &bottom);
    } else {
        for s in [-1.0f32, 1.0] {
            b.limb(&root, v3(0.1 * s, k.hip_y, 0.0), v3(0.1 * s, 0.1, 0.0), 0.06, true, &Material::rgb([120, 125, 135]).shiny(0.7));
            b.block(&root, v3(0.1 * s, 0.05, 0.03), v3(0.07, 0.05, 0.1), V3::default(), &Material::rgb([70, 72, 80]).shiny(0.5));
        }
    }

    // Chest.
    let breathe = 1.0 + pose.breath * 0.015;
    b.next_group();
    if robot {
        b.block(&torso, v3(0.0, 1.07, 0.0), v3(0.21, 0.27, 0.13), V3::default(), &metal);
        b.blob(&torso, v3(0.0, 1.12, 0.13), v3(0.06, 0.06, 0.02), V3::default(), &Material::rgb([80, 220, 255]).glowing(0.8).plain());
    } else {
        let w = if female { 0.185 } else { 0.205 };
        // Shirt: a short tube for the belly, a rounder chest on top.
        b.add(Shape::Cylinder, torso * M4::trs(v3(0.0, k.hip_y - 0.03, 0.0), V3::default(), v3(w - 0.01, 0.36, 0.118 * breathe)), &top);
        b.blob(&torso, v3(0.0, 1.13, 0.0), v3(w + 0.005, 0.2 * breathe, 0.13 * breathe), V3::default(), &top);
        for s in [-1.0f32, 1.0] {
            b.blob(&torso, v3((k.shoulder_x - 0.035) * s, k.shoulder_y - 0.025 + pose.shoulders * 0.04, 0.0), v3(0.062, 0.055, 0.068), V3::default(), &top);
        }
    }

    // Arms: shoulder, elbow, hand.
    for (s, arm) in [(1.0f32, pose.left), (-1.0f32, pose.right)] {
        let shoulder = v3(k.shoulder_x * s, k.shoulder_y + pose.shoulders * 0.04, 0.0);
        let frame = torso * M4::translate(shoulder) * M4::rot_z(arm.out * s) * M4::rot_x(-arm.forward);
        let elbow_frame = frame * M4::translate(v3(0.0, -k.upper_arm, 0.0)) * M4::rot_x(-arm.elbow);
        let e = frame.point(v3(0.0, -k.upper_arm, 0.0));
        let h = elbow_frame.point(v3(0.0, -k.forearm, 0.0));
        let a = frame.point(V3::default());
        let id = M4::IDENTITY;
        if robot {
            let joint = Material::rgb([120, 125, 135]).shiny(0.7);
            b.limb(&id, a, e, 0.045, true, &joint);
            b.limb(&id, e, h, 0.04, true, &joint);
            b.add(Shape::Sphere, M4::trs(h, V3::default(), v3(0.055, 0.055, 0.055)), &metal);
        } else {
            let long_sleeve = covered || robe || look.cover == HeadCover::Ghutra;
            b.limb(&id, a, e, 0.052, true, &top);
            b.limb(&id, e, h, 0.044, true, if long_sleeve { &top } else { &skin });
            b.add(Shape::Sphere, M4::trs(h + (h - e).norm() * 0.03, V3::default(), v3(0.05, 0.055, 0.045)), &skin);
        }
    }

    // Neck and head.
    b.next_group();
    let head_at = torso * M4::translate(v3(0.0, k.shoulder_y + 0.04, 0.0)) * M4::rot_y(pose.head.y) * M4::rot_x(pose.head.x) * M4::rot_z(pose.head.z);
    if !robot && !covered {
        b.limb(&torso, v3(0.0, k.shoulder_y - 0.06, 0.0), v3(0.0, k.shoulder_y + 0.12, 0.0), 0.055, false, &skin);
    }
    let hs = k.head_scale;
    let head = head_at * M4::translate(v3(0.0, (k.head_y - k.shoulder_y - 0.04) * hs, 0.0)) * M4::scale(v3(hs, hs, hs));
    if robot {
        build_robot_head(b, &head, &metal, pose);
        return;
    }
    b.blob(&head, V3::default(), HEAD_R, V3::default(), &skin);
    // Ears (hidden under a hijab or ghutra).
    if look.cover == HeadCover::None || look.cover == HeadCover::Cap {
        for s in [-1.0f32, 1.0] {
            b.blob(&head, v3(0.185 * s, 0.0, -0.01), v3(0.03, 0.05, 0.03), V3::default(), &skin);
        }
    }
    face(b, &head, look, pose, &skin, &hair);
    head_top(b, &head, look, &hair, &cover);
}

fn face(b: &mut Builder, head: &M4, look: &FigureLook, pose: &Pose, skin: &Material, hair: &Material) {
    let eye_white = Material::rgb([250, 250, 250]).plain();
    let pupil = Material::rgb([35, 28, 26]).plain();
    let shine = Material::rgb([255, 255, 255]).plain();
    let open = (1.0 - pose.blink).max(0.08);
    for s in [-1.0f32, 1.0] {
        let (x, y) = (0.072 * s, 0.025);
        let z = face_z(x, y) - 0.012;
        b.blob(head, v3(x, y, z), v3(0.04, 0.05 * open, 0.026), V3::default(), &eye_white);
        b.blob(head, v3(x, y - 0.004, z + 0.017), v3(0.026, 0.032 * open, 0.014), V3::default(), &pupil);
        if open > 0.5 {
            b.blob(head, v3(x + 0.01, y + 0.013, z + 0.029), v3(0.008, 0.008, 0.004), V3::default(), &shine);
        }
        // Eyebrows.
        let by = y + 0.07 + pose.brows * 0.02;
        b.block(head, v3(x, by, face_z(x, by) + 0.004), v3(0.035, 0.007, 0.006), v3(0.0, 0.0, -0.12 * s * (1.0 - pose.brows)), hair);
        if look.glasses {
            let frame = Material::rgb([30, 30, 34]).shiny(0.5);
            b.add(Shape::RingThin, *head * M4::trs(v3(x, y, z + 0.035), v3(std::f32::consts::FRAC_PI_2, 0.0, 0.0), v3(0.052, 0.052, 0.052)), &frame);
        }
    }
    if look.glasses {
        let frame = Material::rgb([30, 30, 34]).shiny(0.5);
        b.block(head, v3(0.0, 0.03, face_z(0.0, 0.03) + 0.025), v3(0.022, 0.004, 0.004), V3::default(), &frame);
    }
    // Nose and cheeks.
    b.blob(head, v3(0.0, -0.035, face_z(0.0, -0.035) + 0.004), v3(0.022, 0.026, 0.02), V3::default(), &skin.darker(0.93));
    let blush = Material::rgb([240, 140, 140]).plain();
    for s in [-1.0f32, 1.0] {
        let (x, y) = (0.11 * s, -0.045);
        b.blob(head, v3(x, y, face_z(x, y) - 0.008), v3(0.028, 0.016, 0.012), V3::default(), &blush.darker(0.97));
    }
    // Beard (behind the mouth).
    let mut mouth_z = face_z(0.0, -0.105);
    if look.beard {
        b.blob(head, v3(0.0, -0.13, 0.08), v3(0.165, 0.115, 0.125), V3::default(), hair);
        b.blob(head, v3(0.0, -0.075, face_z(0.0, -0.075) + 0.004), v3(0.06, 0.014, 0.012), V3::default(), hair);
        mouth_z = mouth_z.max(0.08 + 0.125 * (1.0 - (0.025f32 / 0.115).powi(2)).sqrt());
    }
    // Mouth: a dark opening that changes with each sound, lips around it.
    let m = pose.mouth;
    let lip = Material::rgb([170, 80, 80]).plain();
    let inside = Material::rgb([80, 22, 30]).plain();
    let w = 0.048 * m.wide;
    let h = 0.006 + 0.036 * m.open.clamp(0.0, 1.2);
    b.blob(head, v3(0.0, -0.105, mouth_z + 0.002), v3(w + 0.006, h + 0.006, 0.012), V3::default(), &lip);
    b.blob(head, v3(0.0, -0.105, mouth_z + 0.008), v3(w, h, 0.01), V3::default(), &inside);
    if m.open > 0.35 {
        // Teeth showing at the top.
        b.blob(head, v3(0.0, -0.105 + h * 0.6, mouth_z + 0.014), v3(w * 0.75, h * 0.28, 0.006), V3::default(), &Material::rgb([250, 250, 245]).plain());
    }
}

fn head_top(b: &mut Builder, head: &M4, look: &FigureLook, hair: &Material, cover: &Material) {
    use std::f32::consts::FRAC_PI_2;
    match look.cover {
        HeadCover::Hijab => {
            // Around the head and under the chin, the face left open.
            b.blob(head, v3(0.0, 0.015, -0.055), v3(0.236, 0.262, 0.22), V3::default(), cover);
            b.add(Shape::Ring, *head * M4::trs(v3(0.0, -0.005, 0.105), v3(FRAC_PI_2, 0.0, 0.0), v3(0.19, 0.19, 0.235)), cover);
            b.blob(head, v3(0.0, -0.33, -0.03), v3(0.27, 0.2, 0.19), V3::default(), cover);
            b.blob(head, v3(0.0, -0.24, 0.035), v3(0.2, 0.09, 0.14), V3::default(), cover);
            return;
        }
        HeadCover::Ghutra => {
            b.blob(head, v3(0.0, 0.035, -0.045), v3(0.24, 0.25, 0.225), V3::default(), cover);
            b.add(Shape::Ring, *head * M4::trs(v3(0.0, 0.02, 0.1), v3(FRAC_PI_2, 0.0, 0.0), v3(0.2, 0.2, 0.25)), cover);
            for s in [-1.0f32, 1.0] {
                b.blob(head, v3(0.19 * s, -0.25, -0.03), v3(0.08, 0.26, 0.13), v3(0.0, 0.0, 0.08 * s), cover);
            }
            b.blob(head, v3(0.0, -0.24, -0.15), v3(0.22, 0.26, 0.09), V3::default(), cover);
            let agal = Material::rgb([25, 25, 28]);
            b.add(Shape::Ring, *head * M4::trs(v3(0.0, 0.17, -0.03), v3(-0.25, 0.0, 0.0), v3(0.205, 0.5, 0.215)), &agal);
            return;
        }
        HeadCover::Cap => {
            b.blob(head, v3(0.0, 0.07, -0.01), v3(0.205, 0.17, 0.215), V3::default(), cover);
            b.block(head, v3(0.0, 0.12, 0.22), v3(0.15, 0.012, 0.09), v3(-0.15, 0.0, 0.0), cover);
        }
        HeadCover::None => {}
    }
    let capped = look.cover == HeadCover::Cap;
    match look.hair {
        HairStyle::Bald => {}
        style => {
            if !capped {
                b.blob(head, v3(0.0, 0.07, -0.035), v3(0.205, 0.19, 0.205), V3::default(), hair);
                // Fringe over the forehead.
                b.blob(head, v3(0.03, 0.155, 0.085), v3(0.16, 0.065, 0.1), v3(-0.35, 0.0, -0.12), hair);
            }
            for s in [-1.0f32, 1.0] {
                b.blob(head, v3(0.17 * s, 0.02, -0.03), v3(0.045, 0.1, 0.12), V3::default(), hair);
            }
            match style {
                HairStyle::Long => {
                    b.blob(head, v3(0.0, -0.13, -0.09), v3(0.21, 0.3, 0.12), V3::default(), hair);
                    for s in [-1.0f32, 1.0] {
                        b.blob(head, v3(0.175 * s, -0.12, -0.0), v3(0.055, 0.22, 0.09), V3::default(), hair);
                    }
                }
                HairStyle::Bun => b.blob(head, v3(0.0, 0.2, -0.15), v3(0.095, 0.09, 0.09), V3::default(), hair),
                HairStyle::Ponytail => {
                    b.blob(head, v3(0.0, 0.1, -0.2), v3(0.05, 0.05, 0.05), V3::default(), hair);
                    b.blob(head, v3(0.0, -0.05, -0.25), v3(0.06, 0.17, 0.06), v3(0.35, 0.0, 0.0), hair);
                }
                HairStyle::Curly => {
                    for i in 0..9 {
                        let a = i as f32 / 8.0 * std::f32::consts::PI;
                        b.blob(head, v3(0.19 * a.cos(), 0.08 + 0.13 * a.sin(), -0.03 + 0.02 * (i % 2) as f32), v3(0.08, 0.08, 0.1), V3::default(), hair);
                    }
                    b.blob(head, v3(0.0, 0.12, -0.12), v3(0.18, 0.15, 0.12), V3::default(), hair);
                }
                HairStyle::Short | HairStyle::Bald => {}
            }
        }
    }
}

fn build_robot_head(b: &mut Builder, head: &M4, metal: &Material, pose: &Pose) {
    b.block(head, V3::default(), v3(0.19, 0.17, 0.17), V3::default(), metal);
    let screen = Material::rgb([20, 24, 34]).shiny(0.9);
    b.block(head, v3(0.0, 0.0, 0.16), v3(0.16, 0.13, 0.02), V3::default(), &screen);
    let glow = Material::rgb([90, 230, 255]).glowing(1.0).plain();
    let open = (1.0 - pose.blink).max(0.1);
    for s in [-1.0f32, 1.0] {
        b.blob(head, v3(0.065 * s, 0.035, 0.185), v3(0.03, 0.03 * open, 0.008), V3::default(), &glow);
    }
    let m = pose.mouth;
    b.block(head, v3(0.0, -0.06, 0.185), v3(0.05 * m.wide, 0.006 + 0.025 * m.open, 0.006), V3::default(), &glow);
    b.limb(head, v3(0.0, 0.17, 0.0), v3(0.0, 0.27, 0.0), 0.01, false, metal);
    b.add(Shape::Sphere, *head * M4::trs(v3(0.0, 0.28, 0.0), V3::default(), v3(0.025, 0.025, 0.025)), &Material::rgb([255, 90, 90]).glowing(0.8));
    for s in [-1.0f32, 1.0] {
        b.add(Shape::Cylinder, *head * M4::trs(v3(0.19 * s, 0.0, 0.0), v3(0.0, 0.0, std::f32::consts::FRAC_PI_2 * s), v3(0.05, 0.03, 0.05)), metal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::{FigureKind, HeadCover};

    #[test]
    fn every_look_builds() {
        for kind in [FigureKind::Woman, FigureKind::Man, FigureKind::Girl, FigureKind::Boy, FigureKind::Robot] {
            for cover in [HeadCover::None, HeadCover::Hijab, HeadCover::Ghutra, HeadCover::Cap] {
                let look = FigureLook { kind, cover, glasses: true, beard: kind == FigureKind::Man, ..FigureLook::default() };
                let mut b = Builder::new(false);
                build(&mut b, &M4::IDENTITY, &look, &Pose::default());
                assert!(b.parts.len() > 10, "{kind:?} {cover:?}");
            }
        }
    }

    #[test]
    fn kids_are_shorter() {
        assert!(eye_height(FigureKind::Girl) < eye_height(FigureKind::Woman) * 0.8);
    }
}
