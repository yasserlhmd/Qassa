//! A character's pose at a moment: always a little alive (breathing,
//! blinking, a small sway), moving the head and eyebrows while talking, and
//! making the gestures asked for at their moments.

use crate::figure::{Arm, Mouth, Pose};
use crate::lipsync::VoiceTrack;
use crate::math::{hash01, seed_of, smooth, v3};
use qassa_timeline::{Figure, Gesture};

/// How long each gesture takes, in seconds.
pub fn gesture_length(g: Gesture) -> f32 {
    match g {
        Gesture::Wave => 1.8,
        Gesture::Point => 1.6,
        Gesture::Nod => 1.0,
        Gesture::Shrug => 1.3,
        Gesture::Think => 2.2,
        Gesture::Cheer => 1.6,
        Gesture::ThumbsUp => 1.6,
    }
}

/// The voice heard by a character right now: its track and the time in it.
#[derive(Clone, Debug)]
pub struct VoiceNow<'a> {
    pub track: &'a VoiceTrack,
    pub at: f64,
}

/// The pose at `t` seconds into the scene.
pub fn pose_at(fig: &Figure, t: f32, voice: Option<&VoiceNow>) -> Pose {
    let seed = seed_of(&fig.id.0);
    let phase = hash01(seed) * 10.0;
    let tt = t + phase;
    let mut p = Pose { breath: (tt * 1.6).sin() * 0.5 + 0.5, lean: (tt * 0.45).sin() * 0.018, ..Pose::default() };
    p.head = v3((tt * 0.7).sin() * 0.02, (tt * 0.31).sin() * 0.06, (tt * 0.53).sin() * 0.02);
    p.left.forward += (tt * 0.9).sin() * 0.03;
    p.right.forward += (tt * 0.8 + 1.0).sin() * 0.03;

    // Blinks every 2.5 to 5 seconds, each a sixth of a second.
    let mut k = 0u64;
    let mut at = hash01(seed ^ 77) * 2.0;
    while at < t + 0.2 && k < 10_000 {
        let d = t - at;
        if (0.0..0.17).contains(&d) {
            p.blink = 1.0 - ((d / 0.17) * 2.0 - 1.0).abs();
        }
        k += 1;
        at += 2.5 + hash01(seed ^ k) * 2.5;
    }

    // Talking: lips, small nods and eyebrows.
    if let Some(v) = voice {
        p.mouth = v.track.mouth(v.at);
        let talk = v.track.speaking(v.at);
        let loud = v.track.loudness(v.at);
        p.head.x += talk * ((t * 3.1).sin() * 0.035 + loud * 0.03);
        p.head.z += talk * (t * 1.7).sin() * 0.03;
        p.brows = (talk * loud * 0.8).min(1.0);
        // Hands move a little while speaking.
        p.right.forward += talk * (0.25 + (t * 1.3).sin() * 0.12);
        p.right.elbow += talk * (0.5 + (t * 1.9).sin() * 0.2);
        p.left.forward += talk * (0.15 + (t * 1.1 + 2.0).sin() * 0.1);
        p.left.elbow += talk * 0.35;
    }

    // Gestures: each eases in, holds and eases out.
    for m in &fig.moves {
        let start = m.at.as_seconds() as f32;
        let len = gesture_length(m.gesture);
        let d = t - start;
        if !(0.0..len).contains(&d) {
            continue;
        }
        let w = smooth(d / 0.3) * smooth((len - d) / 0.35);
        apply(&mut p, m.gesture, d, w);
    }
    p
}

fn apply(p: &mut Pose, g: Gesture, d: f32, w: f32) {
    match g {
        Gesture::Wave => {
            let wave = Arm { forward: 0.25, out: 2.55, elbow: 0.55 + (d * 9.0).sin() * 0.35 };
            p.right = p.right.mix(wave, w);
            p.head.z += 0.06 * w;
            p.brows = p.brows.max(0.6 * w);
            if p.mouth == Mouth::REST {
                p.mouth = Mouth { open: 0.12 * w, wide: 1.0 + 0.3 * w };
            }
        }
        Gesture::Point => {
            p.right = p.right.mix(Arm { forward: 1.35, out: 0.55, elbow: 0.1 }, w);
            p.head.y -= 0.18 * w;
        }
        Gesture::Nod => {
            p.head.x += (d * 12.0).sin().max(-0.3) * 0.16 * w;
        }
        Gesture::Shrug => {
            p.shoulders = w;
            let up = Arm { forward: 0.55, out: 0.55, elbow: 1.3 };
            p.left = p.left.mix(up, w);
            p.right = p.right.mix(up, w);
            p.head.z += 0.12 * w;
            p.brows = p.brows.max(w);
        }
        Gesture::Think => {
            p.right = p.right.mix(Arm { forward: 0.75, out: 0.1, elbow: 2.35 }, w);
            p.left = p.left.mix(Arm { forward: 0.6, out: -0.15, elbow: 1.5 }, w);
            p.head = p.head.lerp(v3(-0.08, 0.2, 0.12), w);
        }
        Gesture::Cheer => {
            let up = Arm { forward: 0.3, out: 2.75, elbow: 0.15 };
            p.left = p.left.mix(up, w);
            p.right = p.right.mix(up, w);
            p.bob += ((d * 8.0).sin().abs()) * 0.05 * w;
            p.brows = p.brows.max(w);
            if p.mouth == Mouth::REST {
                p.mouth = Mouth { open: 0.6 * w, wide: 1.2 };
            }
        }
        Gesture::ThumbsUp => {
            p.right = p.right.mix(Arm { forward: 1.15, out: 0.25, elbow: 1.35 }, w);
            p.head.z += 0.08 * w;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qassa_timeline::{FigureLook, Move, Time};

    fn fig(moves: Vec<Move>) -> Figure {
        Figure { id: "f".into(), name: String::new(), look: FigureLook::default(), at: 0.0, turn: 0.0, voice: None, moves }
    }

    #[test]
    fn a_wave_lifts_the_right_arm_then_lets_it_down() {
        let f = fig(vec![Move { at: Time::from_seconds(1.0), gesture: Gesture::Wave }]);
        assert!(pose_at(&f, 0.5, None).right.out < 0.5);
        assert!(pose_at(&f, 1.9, None).right.out > 2.0);
        assert!(pose_at(&f, 3.5, None).right.out < 0.5);
    }

    #[test]
    fn it_blinks_now_and_then() {
        let f = fig(vec![]);
        let blinks = (0..600).filter(|i| pose_at(&f, *i as f32 / 60.0, None).blink > 0.5).count();
        assert!(blinks > 0 && blinks < 60, "{blinks}");
    }

    #[test]
    fn a_voice_opens_the_mouth() {
        let track = VoiceTrack { words: vec![(0.0, 1.0, "aaaa".into())], envelope: vec![] };
        let p = pose_at(&fig(vec![]), 0.5, Some(&VoiceNow { track: &track, at: 0.5 }));
        assert!(p.mouth.open > 0.5);
    }
}
