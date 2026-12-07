//! Drawing particles: every piece's birth, path, spin and colour come from a
//! hash of the effect's seed and the piece's number, so a frame can be drawn
//! on its own at any time, the same in preview and export.
use qassa_media::RgbaFrame;
use qassa_timeline::{ParticleKind, Particles, Time};

/// Pieces at amount 1 (a few at amount 0).
const MOST: f32 = 260.0;

struct Kind {
    /// How long one piece lives, in seconds.
    life: f32,
    /// Speed down the frame, in frame heights a second (negative: rises).
    fall: f32,
    /// How much it sways side to side, as a part of the frame width.
    sway: f32,
    /// Size as a part of the frame's shorter side.
    size: f32,
    colours: &'static [[u8; 3]],
}

fn kind(k: ParticleKind) -> Kind {
    match k {
        ParticleKind::Confetti => {
            Kind { life: 3.0, fall: 0.38, sway: 0.03, size: 0.016, colours: &[[255, 90, 95], [255, 200, 60], [80, 200, 120], [70, 150, 255], [190, 110, 255]] }
        }
        ParticleKind::Snow => Kind { life: 6.0, fall: 0.18, sway: 0.03, size: 0.009, colours: &[[255, 255, 255], [235, 242, 255]] },
        ParticleKind::Sparkles => Kind { life: 1.6, fall: 0.0, sway: 0.0, size: 0.018, colours: &[[255, 245, 200], [255, 255, 255], [255, 220, 120]] },
        ParticleKind::Bubbles => Kind { life: 5.0, fall: -0.16, sway: 0.025, size: 0.03, colours: &[[200, 235, 255], [230, 245, 255]] },
        ParticleKind::Rain => Kind { life: 0.9, fall: 1.4, sway: 0.0, size: 0.03, colours: &[[200, 215, 235]] },
        ParticleKind::Hearts => Kind { life: 3.5, fall: -0.2, sway: 0.03, size: 0.03, colours: &[[255, 70, 110], [255, 120, 160], [240, 40, 80]] },
        ParticleKind::Dust => Kind { life: 8.0, fall: 0.01, sway: 0.015, size: 0.004, colours: &[[255, 240, 220]] },
        ParticleKind::Embers => Kind { life: 3.0, fall: -0.22, sway: 0.02, size: 0.006, colours: &[[255, 140, 40], [255, 90, 20], [255, 190, 80]] },
    }
}

/// A number from 0 to 1 for (seed, piece, what).
fn rnd(seed: u32, i: u32, what: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ i.wrapping_mul(0x85EB_CA6B) ^ what.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn hex(c: &str) -> Option<[u8; 3]> {
    let h = c.strip_prefix('#').unwrap_or(c);
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Draws `p` onto the frame at timeline time `t`. `accent` (the brand
/// colour) joins confetti's colours.
pub fn paint(frame: &mut RgbaFrame, p: &Particles, t: Time, accent: Option<[u8; 3]>) {
    if !p.shows_at(t) || frame.width < 4 || frame.height < 4 {
        return;
    }
    let k = kind(p.kind);
    let (fw, fh) = (frame.width as f32, frame.height as f32);
    let m = fw.min(fh);
    let [ax, ay, aw, ah] = p.area.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let since = (t - p.start).as_seconds() as f32;
    let left = (p.end() - t).as_seconds() as f32;
    // The whole effect fades in and out over a third of a second.
    let whole = (since / 0.35).min(left / 0.35).clamp(0.0, 1.0);
    let n = (6.0 + p.amount * MOST * aw.max(ah)).round() as u32;
    let fixed = p.colour.as_deref().and_then(hex);
    for i in 0..n {
        let life = k.life * (0.7 + 0.6 * rnd(p.seed, i, 1));
        // Each piece is born at its own moment and lives again and again.
        let phase = rnd(p.seed, i, 2) * life;
        let age_all = since + phase;
        let age = age_all % life;
        let round = (age_all / life).floor() as u32;
        let born_before_start = age_all - age < phase - 1e-3 && round == 0 && p.kind != ParticleKind::Sparkles;
        let r = |w: u32| rnd(p.seed.wrapping_add(round.wrapping_mul(7919)), i, w);
        let u = age / life;
        // Start: spread across the area, from above it when falling, below when rising.
        let x0 = ax + aw * r(3);
        let (y0, dy) = if k.fall > 0.0 {
            (ay - 0.05 * ah + r(4) * if born_before_start { ah } else { 0.0 }, k.fall * (0.75 + 0.5 * r(5)))
        } else if k.fall < 0.0 {
            (ay + ah + 0.05 * ah - r(4) * if born_before_start { ah } else { 0.0 }, k.fall * (0.75 + 0.5 * r(5)))
        } else {
            (ay + ah * r(4), 0.0)
        };
        let sway = k.sway * (age * (1.2 + r(6) * 1.5) + r(7) * std::f32::consts::TAU).sin();
        let x = x0 + sway + p.wind * 0.15 * age;
        let y = y0 + dy * age * (aw.max(ah)).max(0.3);
        if x < ax - 0.1 || x > ax + aw + 0.1 || y < ay - 0.1 || y > ay + ah + 0.1 {
            continue;
        }
        let colour = fixed.unwrap_or_else(|| {
            let pool = k.colours;
            let pick = (r(8) * (pool.len() + accent.is_some() as usize) as f32) as usize;
            if pick >= pool.len() {
                accent.unwrap_or(pool[0])
            } else {
                pool[pick]
            }
        });
        let size = k.size * p.size * (0.6 + 0.8 * r(9)) * m;
        // Fade at birth and death; sparkles twinkle.
        let mut a = (u / 0.12).min((1.0 - u) / 0.2).clamp(0.0, 1.0) * whole;
        if p.kind == ParticleKind::Sparkles {
            a *= (u * std::f32::consts::PI).sin();
        }
        let (px, py) = (x * fw, y * fh);
        let spin = r(10) * std::f32::consts::TAU + age * (r(11) - 0.5) * 8.0;
        match p.kind {
            ParticleKind::Confetti => rect(frame, px, py, size, size * 0.5 * (0.3 + 0.7 * (spin * 1.7).cos().abs()), spin, colour, a),
            ParticleKind::Rain => streak(frame, px, py, size * 0.08, size, p.wind * 0.3, colour, a * 0.6),
            ParticleKind::Sparkles => star(frame, px, py, size, colour, a),
            ParticleKind::Bubbles => ring(frame, px, py, size * 0.5, colour, a * 0.8),
            ParticleKind::Hearts => heart(frame, px, py, size, colour, a),
            ParticleKind::Snow | ParticleKind::Dust | ParticleKind::Embers => {
                dot(frame, px, py, size * 0.5, colour, a * if p.kind == ParticleKind::Dust { 0.6 } else { 1.0 })
            }
        }
    }
}

fn put(frame: &mut RgbaFrame, x: i64, y: i64, c: [u8; 3], a: f32) {
    if a <= 0.0 || x < 0 || y < 0 || x >= frame.width as i64 || y >= frame.height as i64 {
        return;
    }
    let o = ((y as u32 * frame.width + x as u32) * 4) as usize;
    let a = a.min(1.0);
    for i in 0..3 {
        let d = frame.data[o + i] as f32;
        frame.data[o + i] = (d + (c[i] as f32 - d) * a).round() as u8;
    }
    frame.data[o + 3] = frame.data[o + 3].max((a * 255.0) as u8);
}

/// Runs `f(dx, dy)` for every pixel in a box `r` around (cx, cy), giving the
/// coverage it returns.
fn each(frame: &mut RgbaFrame, cx: f32, cy: f32, r: f32, c: [u8; 3], a: f32, f: impl Fn(f32, f32) -> f32) {
    let r = r.max(0.5) + 1.0;
    for y in (cy - r).floor() as i64..=(cy + r).ceil() as i64 {
        for x in (cx - r).floor() as i64..=(cx + r).ceil() as i64 {
            let cov = f(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if cov > 0.0 {
                put(frame, x, y, c, a * cov.min(1.0));
            }
        }
    }
}

fn dot(frame: &mut RgbaFrame, cx: f32, cy: f32, r: f32, c: [u8; 3], a: f32) {
    let r = r.max(0.6);
    each(frame, cx, cy, r * 1.6, c, a, |dx, dy| {
        let d = (dx * dx + dy * dy).sqrt();
        // A soft glow round a solid middle.
        if d < r {
            1.0
        } else {
            (1.0 - (d - r) / (r * 0.6)).max(0.0) * 0.6
        }
    });
}

fn ring(frame: &mut RgbaFrame, cx: f32, cy: f32, r: f32, c: [u8; 3], a: f32) {
    let width = (r * 0.12).max(0.8);
    each(frame, cx, cy, r + width, c, a, |dx, dy| {
        let d = (dx * dx + dy * dy).sqrt();
        let edge = 1.0 - ((d - r).abs() / width).min(1.0);
        // A little shine inside the bubble.
        let shine = if ((dx + r * 0.35).powi(2) + (dy + r * 0.35).powi(2)).sqrt() < r * 0.18 { 0.8 } else { 0.0 };
        edge.max(shine).max(if d < r { 0.08 } else { 0.0 })
    });
}

#[allow(clippy::too_many_arguments)]
fn rect(frame: &mut RgbaFrame, cx: f32, cy: f32, w: f32, h: f32, angle: f32, c: [u8; 3], a: f32) {
    let (s, k) = angle.sin_cos();
    each(frame, cx, cy, w.max(h), c, a, |dx, dy| {
        let (u, v) = (dx * k + dy * s, -dx * s + dy * k);
        let cu = (w / 2.0 - u.abs() + 0.5).clamp(0.0, 1.0);
        let cv = (h / 2.0 - v.abs() + 0.5).clamp(0.0, 1.0);
        cu * cv
    });
}

#[allow(clippy::too_many_arguments)]
fn streak(frame: &mut RgbaFrame, cx: f32, cy: f32, w: f32, len: f32, lean: f32, c: [u8; 3], a: f32) {
    each(frame, cx, cy, len, c, a, |dx, dy| {
        let along = dy.clamp(-len / 2.0, len / 2.0);
        let off = dx - along * lean;
        let cov = (w.max(0.6) - off.abs() + 0.5).clamp(0.0, 1.0);
        if dy.abs() > len / 2.0 {
            0.0
        } else {
            cov * (0.4 + 0.6 * (dy / len + 0.5))
        }
    });
}

fn star(frame: &mut RgbaFrame, cx: f32, cy: f32, size: f32, c: [u8; 3], a: f32) {
    let r = size / 2.0;
    each(frame, cx, cy, r, c, a, |dx, dy| {
        // Four thin points and a bright middle.
        let (ax, ay) = (dx.abs(), dy.abs());
        let arm = |along: f32, across: f32| if along < r { (1.0 - along / r) * (1.0 - (across / (r * 0.12 + 0.6)).min(1.0)) } else { 0.0 };
        let core = (1.0 - (dx * dx + dy * dy).sqrt() / (r * 0.3)).max(0.0);
        arm(ax, ay).max(arm(ay, ax)).max(core)
    });
}

fn heart(frame: &mut RgbaFrame, cx: f32, cy: f32, size: f32, c: [u8; 3], a: f32) {
    let s = size / 2.0;
    each(frame, cx, cy, s * 1.3, c, a, |dx, dy| {
        // The classic implicit heart (x² + y² - 1)³ - x² y³ ≤ 0, y up.
        let (x, y) = (dx / s, -dy / s + 0.25);
        let q = x * x + y * y - 1.0;
        let v = q * q * q - x * x * y * y * y;
        (-v * 6.0 + 0.5).clamp(0.0, 1.0)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn black(w: u32, h: u32) -> RgbaFrame {
        RgbaFrame { width: w, height: h, data: [0, 0, 0, 255].repeat((w * h) as usize), time: Time::ZERO }
    }

    #[test]
    fn every_kind_draws_something_and_the_same_frame_twice() {
        for k in ParticleKind::ALL {
            let p = Particles { amount: 1.0, ..Particles::new("p", k, Time::ZERO, Time::from_seconds(10.0)) };
            let mut a = black(160, 280);
            paint(&mut a, &p, Time::from_seconds(2.0), None);
            let lit = a.data.chunks(4).filter(|px| px[0] > 20 || px[1] > 20 || px[2] > 20).count();
            assert!(lit > 20, "{k:?} drew {lit} pixels");
            let mut b = black(160, 280);
            paint(&mut b, &p, Time::from_seconds(2.0), None);
            assert_eq!(a.data, b.data, "{k:?} is not the same twice");
        }
    }

    #[test]
    fn nothing_outside_its_time_and_area() {
        let p = Particles {
            amount: 1.0,
            area: Some([0.0, 0.0, 0.3, 1.0]),
            ..Particles::new("p", ParticleKind::Snow, Time::from_seconds(1.0), Time::from_seconds(3.0))
        };
        let mut f = black(200, 200);
        paint(&mut f, &p, Time::from_seconds(0.5), None);
        assert!(f.data.chunks(4).all(|px| px[0] == 0));
        paint(&mut f, &p, Time::from_seconds(2.5), None);
        let right = (0..200).flat_map(|y| (110..200).map(move |x| (x, y))).filter(|&(x, y)| f.data[((y * 200 + x) * 4) as usize] > 0).count();
        assert_eq!(right, 0, "snow stays in its area");
    }
}
