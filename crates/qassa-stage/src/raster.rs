//! The drawing: a small software renderer (z-buffer, perspective-correct,
//! shaded once per pixel after all shapes are placed), with the outlines and
//! glows that give each style its look. It runs on any processor, phones
//! included, and the same frame comes out in the preview and the export.

use crate::math::{v3, M4, V3};
use crate::mesh::Part;
use qassa_timeline::StageStyle;

/// Where the camera is and what it sees.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: V3,
    pub target: V3,
    pub fov_y: f32,
}

impl Camera {
    fn view(&self) -> M4 {
        M4::look_at(self.eye, self.target, v3(0.0, 1.0, 0.0))
    }
}

/// A finished picture, straight (not premultiplied) RGBA.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

const NONE: u32 = u32::MAX;

struct GBuf {
    w: usize,
    h: usize,
    /// The whole picture's height, and the first row this buffer holds.
    full_h: usize,
    y0: usize,
    depth: Vec<f32>,
    part: Vec<u32>,
    tri: Vec<u32>,
    bary: Vec<[f32; 2]>,
}

/// A vertex after the camera: clip position and its index in the triangle.
#[derive(Clone, Copy)]
struct Cv {
    c: [f32; 4],
    b: [f32; 3],
}

fn lerp_cv(a: Cv, b: Cv, t: f32) -> Cv {
    let mut c = [0.0; 4];
    for i in 0..4 {
        c[i] = a.c[i] + (b.c[i] - a.c[i]) * t;
    }
    let mut w = [0.0; 3];
    for i in 0..3 {
        w[i] = a.b[i] + (b.b[i] - a.b[i]) * t;
    }
    Cv { c, b: w }
}

const NEAR_W: f32 = 0.02;

/// Clips a triangle to in front of the camera.
fn clip_near(tri: [Cv; 3]) -> Vec<Cv> {
    let mut out = Vec::with_capacity(4);
    for i in 0..3 {
        let a = tri[i];
        let b = tri[(i + 1) % 3];
        let ina = a.c[3] > NEAR_W;
        let inb = b.c[3] > NEAR_W;
        if ina {
            out.push(a);
        }
        if ina != inb {
            let t = (NEAR_W - a.c[3]) / (b.c[3] - a.c[3]);
            out.push(lerp_cv(a, b, t));
        }
    }
    out
}

impl GBuf {
    fn new(w: usize, h: usize) -> GBuf {
        GBuf::band(w, h, 0, h)
    }

    fn band(w: usize, full_h: usize, y0: usize, y1: usize) -> GBuf {
        let h = y1 - y0;
        GBuf { w, h, full_h, y0, depth: vec![f32::INFINITY; w * h], part: vec![NONE; w * h], tri: vec![NONE; w * h], bary: vec![[0.0; 2]; w * h] }
    }

    fn raster(&mut self, parts: &[Part], vp: &M4) {
        let (wf, hf) = (self.w as f32, self.full_h as f32);
        for (pi, part) in parts.iter().enumerate() {
            let m = *vp * part.xf;
            let clip: Vec<[f32; 4]> = part.mesh.verts.iter().map(|v| m.point4(v.p)).collect();
            for (ti, t) in part.mesh.tris.iter().enumerate() {
                let corners = [
                    Cv { c: clip[t[0] as usize], b: [1.0, 0.0, 0.0] },
                    Cv { c: clip[t[1] as usize], b: [0.0, 1.0, 0.0] },
                    Cv { c: clip[t[2] as usize], b: [0.0, 0.0, 1.0] },
                ];
                // Quick reject: all outside one side of the view.
                let outside = |f: &dyn Fn(&[f32; 4]) -> bool| corners.iter().all(|c| f(&c.c));
                if outside(&|c| c[0] > c[3])
                    || outside(&|c| c[0] < -c[3])
                    || outside(&|c| c[1] > c[3])
                    || outside(&|c| c[1] < -c[3])
                    || outside(&|c| c[3] <= NEAR_W)
                {
                    continue;
                }
                let poly = if corners.iter().all(|c| c.c[3] > NEAR_W) { corners.to_vec() } else { clip_near(corners) };
                if poly.len() < 3 {
                    continue;
                }
                // To the screen: x right, y down; keep 1/w for perspective.
                let sv: Vec<([f32; 4], [f32; 3])> = poly
                    .iter()
                    .map(|v| {
                        let iw = 1.0 / v.c[3];
                        ([(v.c[0] * iw * 0.5 + 0.5) * wf, (0.5 - v.c[1] * iw * 0.5) * hf, v.c[2] * iw, iw], v.b)
                    })
                    .collect();
                for k in 1..sv.len() - 1 {
                    self.fill(&sv[0], &sv[k], &sv[k + 1], pi as u32, ti as u32);
                }
            }
        }
    }

    fn fill(&mut self, a: &([f32; 4], [f32; 3]), b: &([f32; 4], [f32; 3]), c: &([f32; 4], [f32; 3]), part: u32, tri: u32) {
        let (pa, pb, pc) = (a.0, b.0, c.0);
        let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]);
        // Facing away (counter-clockwise on a y-down screen is the front).
        if area >= -1e-6 {
            return;
        }
        let inv = 1.0 / area;
        let x0 = pa[0].min(pb[0]).min(pc[0]).floor().max(0.0) as usize;
        let x1 = (pa[0].max(pb[0]).max(pc[0]).ceil() as usize).min(self.w);
        let y0 = (pa[1].min(pb[1]).min(pc[1]).floor().max(0.0) as usize).max(self.y0);
        let y1 = (pa[1].max(pb[1]).max(pc[1]).ceil() as usize).min(self.y0 + self.h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let w0 = ((pb[0] - px) * (pc[1] - py) - (pb[1] - py) * (pc[0] - px)) * inv;
                let w1 = ((pc[0] - px) * (pa[1] - py) - (pc[1] - py) * (pa[0] - px)) * inv;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * pa[2] + w1 * pb[2] + w2 * pc[2];
                let i = (y - self.y0) * self.w + x;
                if z < self.depth[i] && z > -1.0 {
                    // Perspective-correct weights of the original corners.
                    let q0 = w0 * pa[3];
                    let q1 = w1 * pb[3];
                    let q2 = w2 * pc[3];
                    let s = 1.0 / (q0 + q1 + q2);
                    let mut bw = [0.0f32; 3];
                    for k in 0..3 {
                        bw[k] = (q0 * a.1[k] + q1 * b.1[k] + q2 * c.1[k]) * s;
                    }
                    self.depth[i] = z;
                    self.part[i] = part;
                    self.tri[i] = tri;
                    self.bary[i] = [bw[0], bw[1]];
                }
            }
        }
    }
}

/// How the light falls, the same in every scene so styles stay consistent.
fn light_dir() -> V3 {
    v3(-0.45, 0.8, 0.55).norm()
}

/// Shades one surface point. `n` is unit, facing the camera; `v` points to the camera.
fn shade(style: StageStyle, base: [f32; 3], shine: f32, glow: f32, n: V3, v: V3) -> [f32; 3] {
    let l = light_dir();
    let ndl = n.dot(l);
    let half = (l + v).norm();
    let spec = n.dot(half).max(0.0);
    let rim = (1.0 - n.dot(v).max(0.0)).powi(2);
    let k: [f32; 3] = match style {
        StageStyle::Cartoon => {
            let band = if ndl > 0.45 {
                1.0
            } else if ndl > -0.05 {
                0.8
            } else {
                0.62
            };
            let hi = if shine > 0.0 && spec > 0.97 { 0.35 } else { 0.0 };
            base.map(|c| c * band + hi)
        }
        StageStyle::Clay => {
            let wrap = ((ndl * 0.5 + 0.5).max(0.0)).powf(1.4);
            let d = 0.38 + 0.68 * wrap;
            base.map(|c| c * d * 0.96 + 0.02)
        }
        StageStyle::LowPoly => {
            let d = 0.42 + 0.62 * ndl.max(0.0);
            base.map(|c| c * d)
        }
        StageStyle::Flat => base,
        StageStyle::Glossy => {
            let d = 0.35 + 0.7 * ndl.max(0.0);
            let s = spec.powf(48.0) * (0.5 + shine * 0.5) + rim * 0.18;
            base.map(|c| c * d + s)
        }
        StageStyle::Neon => {
            let d = 0.12 + 0.18 * ndl.max(0.0);
            base.map(|c| c * d + c * rim * 2.2)
        }
    };
    [k[0] + base[0] * glow, k[1] + base[1] * glow, k[2] + base[2] * glow]
}

/// Draws the parts seen by `cam` into a `width` by `height` picture over
/// `background` (x and y from 0 to 1, top left; alpha 0 leaves it see-through).
pub fn draw(parts: &[Part], cam: &Camera, style: StageStyle, width: u32, height: u32, background: &(dyn Fn(f32, f32) -> [f32; 4] + Sync)) -> Picture {
    let (width, height) = (width.max(1), height.max(1));
    // Smooth edges: draw twice as big and shrink, while that stays quick.
    let ss: usize = if (width as u64 * height as u64) <= 800_000 { 2 } else { 1 };
    let (w, h) = (width as usize * ss, height as usize * ss);
    let aspect = w as f32 / h as f32;
    let proj = M4::perspective(cam.fov_y, aspect, 0.05, 200.0);
    let view = cam.view();
    let vp = proj * view;
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 8);
    let rows = h.div_ceil(threads);
    // Each band of rows is drawn on its own processor core.
    let bands: Vec<GBuf> = std::thread::scope(|sc| {
        let handles: Vec<_> = (0..threads)
            .map(|k| (k * rows, ((k + 1) * rows).min(h)))
            .filter(|(a, b)| a < b)
            .map(|(a, b)| {
                sc.spawn(move || {
                    let mut g = GBuf::band(w, h, a, b);
                    g.raster(parts, &vp);
                    g
                })
            })
            .collect();
        handles.into_iter().map(|j| j.join().unwrap_or_else(|_| GBuf::band(w, h, 0, 0))).collect()
    });
    let mut g = GBuf::new(w, 0);
    g.full_h = h;
    for band in bands {
        g.depth.extend(band.depth);
        g.part.extend(band.part);
        g.tri.extend(band.tri);
        g.bary.extend(band.bary);
        g.h += band.h;
    }
    if g.h != h {
        // A band failed: draw it all on one core instead.
        g = GBuf::new(w, h);
        g.raster(parts, &vp);
    }

    let normals: Vec<M4> = parts.iter().map(|p| p.xf.normal_matrix()).collect();
    let flat = style == StageStyle::LowPoly;
    let mut colour = vec![[0.0f32; 4]; w * h];
    let g_ref = &g;
    let normals = &normals;
    std::thread::scope(|sc| {
        for (k, chunk) in colour.chunks_mut(rows * w).enumerate() {
            sc.spawn(move || {
                for (j, out) in chunk.iter_mut().enumerate() {
                    let i = k * rows * w + j;
                    let (x, y) = (i % w, i / w);
                    *out = shade_pixel(g_ref, parts, normals, cam, style, flat, background, x, y, w, h, i);
                }
            });
        }
    });
    outline(&mut colour, &g, parts, style, ss, height as usize);
    // Shrink back, averaging see-through edges properly.
    let mut data = vec![0u8; width as usize * height as usize * 4];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let mut acc = [0.0f32; 4];
            for dy in 0..ss {
                for dx in 0..ss {
                    let c = colour[(y * ss + dy) * w + x * ss + dx];
                    for k in 0..3 {
                        acc[k] += c[k] * c[3];
                    }
                    acc[3] += c[3];
                }
            }
            let n = (ss * ss) as f32;
            let a = acc[3] / n;
            let o = (y * width as usize + x) * 4;
            if a > 0.0 {
                for k in 0..3 {
                    data[o + k] = (to_srgb(acc[k] / acc[3]) * 255.0).round() as u8;
                }
            }
            data[o + 3] = (a * 255.0).round() as u8;
        }
    }
    Picture { width, height, data }
}

#[allow(clippy::too_many_arguments)]
fn shade_pixel(
    g: &GBuf,
    parts: &[Part],
    normals: &[M4],
    cam: &Camera,
    style: StageStyle,
    flat: bool,
    background: &(dyn Fn(f32, f32) -> [f32; 4] + Sync),
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    i: usize,
) -> [f32; 4] {
    let pi = g.part[i];
    if pi == NONE {
        return background((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
    }
    let part = &parts[pi as usize];
    let t = part.mesh.tris[g.tri[i] as usize];
    let [b0, b1] = g.bary[i];
    let b2 = 1.0 - b0 - b1;
    let (va, vb, vc) = (&part.mesh.verts[t[0] as usize], &part.mesh.verts[t[1] as usize], &part.mesh.verts[t[2] as usize]);
    let p_local = va.p * b0 + vb.p * b1 + vc.p * b2;
    let p_world = part.xf.point(p_local);
    let nm = &normals[pi as usize];
    let mut n = if flat {
        let e = (part.xf.point(vb.p) - part.xf.point(va.p)).cross(part.xf.point(vc.p) - part.xf.point(va.p));
        e.norm()
    } else {
        nm.dir(va.n * b0 + vb.n * b1 + vc.n * b2).norm()
    };
    let v = (cam.eye - p_world).norm();
    if n.dot(v) < 0.0 {
        n = -n;
    }
    let mut base = part.mat.colour;
    let mut alpha = 1.0;
    if let Some(tex) = &part.mat.texture {
        let u = va.uv[0] * b0 + vb.uv[0] * b1 + vc.uv[0] * b2;
        let vv = va.uv[1] * b0 + vb.uv[1] * b1 + vc.uv[1] * b2;
        let s = tex.sample(u, vv);
        // Pictures keep their own colours, a little lit.
        base = [s[0], s[1], s[2]];
        alpha = s[3];
    }
    let mut c = if part.mat.texture.is_some() {
        let d = if style == StageStyle::Flat { 1.0 } else { 0.82 + 0.22 * n.dot(light_dir()).max(0.0) };
        base.map(|x| x * d)
    } else {
        shade(style, base, part.mat.shine, part.mat.glow, n, v)
    };
    if alpha < 1.0 {
        let bg = background((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        for k in 0..3 {
            c[k] = c[k] * alpha + bg[k] * (1.0 - alpha);
        }
        alpha = alpha.max(bg[3]);
    }
    [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0), alpha]
}

/// Colours are picked in display values already; keep them as they are.
fn to_srgb(c: f32) -> f32 {
    c.clamp(0.0, 1.0)
}

/// Dark lines where one thing meets another or an edge folds away: the
/// cartoon, flat and clay looks. Neon gets glowing lines in the thing's colour.
fn outline(colour: &mut [[f32; 4]], g: &GBuf, parts: &[Part], style: StageStyle, ss: usize, out_h: usize) {
    let (strength, glow) = match style {
        StageStyle::Cartoon => (0.85, false),
        StageStyle::Flat => (0.7, false),
        StageStyle::Clay => (0.25, false),
        StageStyle::Neon => (1.0, true),
        StageStyle::LowPoly | StageStyle::Glossy => return,
    };
    let (w, h) = (g.w, g.h);
    let r = ((out_h as f32 / 700.0).round() as usize).max(1) * ss;
    let group = |i: usize| if g.part[i] == NONE { 0 } else { parts[g.part[i] as usize].group };
    let plain = |i: usize| g.part[i] != NONE && parts[g.part[i] as usize].mat.no_outline;
    let mut edge = vec![false; w * h];
    let mut edge_colour = vec![[0.0f32; 3]; if glow { w * h } else { 0 }];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if plain(i) {
                continue;
            }
            let gi = group(i);
            let di = g.depth[i];
            let mut hit = false;
            let mut col = [0.0; 3];
            for (dx, dy) in [(r as isize, 0isize), (-(r as isize), 0), (0, r as isize), (0, -(r as isize))] {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    continue;
                }
                let j = ny as usize * w + nx as usize;
                let gj = group(j);
                if plain(j) && gj == gi {
                    continue;
                }
                // Only the nearer side draws the line, so it is one line thick.
                let nearer = di < g.depth[j];
                let between_things = gj != gi && (nearer || gj == 0);
                let fold = gj == gi && (g.depth[j] - di) > 0.004 && nearer;
                if gi != 0 && (between_things || fold) {
                    hit = true;
                }
                if hit && glow {
                    let p = &parts[g.part[i] as usize].mat.colour;
                    col = *p;
                }
            }
            if hit {
                edge[i] = true;
                if glow {
                    edge_colour[i] = col;
                }
            }
        }
    }
    for i in 0..w * h {
        if edge[i] {
            let c = &mut colour[i];
            if glow {
                let e = edge_colour[i];
                for k in 0..3 {
                    c[k] = (e[k] * 1.6 + 0.15).min(1.0);
                }
            } else {
                for k in 0..3 {
                    c[k] *= 1.0 - strength;
                }
                c[3] = c[3].max(strength);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{Builder, Material, Shape};

    fn cam() -> Camera {
        Camera { eye: v3(0.0, 0.0, 4.0), target: V3::default(), fov_y: 0.8 }
    }

    #[test]
    fn a_ball_is_drawn_in_the_middle_over_see_through() {
        let mut b = Builder::new(false);
        b.add(Shape::Sphere, M4::IDENTITY, &Material::rgb([200, 40, 40]));
        let pic = draw(&b.parts, &cam(), StageStyle::Clay, 64, 64, &|_, _| [0.0; 4]);
        let px = |x: usize, y: usize| &pic.data[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        assert_eq!(px(32, 32)[3], 255);
        assert!(px(32, 32)[0] > px(32, 32)[2], "red ball");
        assert_eq!(px(1, 1)[3], 0, "corners stay see-through");
    }

    #[test]
    fn the_nearer_thing_hides_the_farther() {
        let mut b = Builder::new(false);
        b.add(Shape::Sphere, M4::translate(v3(0.0, 0.0, -1.0)), &Material::rgb([0, 0, 250]));
        b.next_group();
        b.add(Shape::Sphere, M4::scale(v3(0.5, 0.5, 0.5)) * M4::translate(v3(0.0, 0.0, 2.0)), &Material::rgb([250, 0, 0]));
        let pic = draw(&b.parts, &cam(), StageStyle::Flat, 64, 64, &|_, _| [1.0, 1.0, 1.0, 1.0]);
        let i = (32 * 64 + 32) * 4;
        assert!(pic.data[i] > 200 && pic.data[i + 2] < 50, "red is in front: {:?}", &pic.data[i..i + 4]);
    }

    #[test]
    fn every_style_draws_and_cartoon_has_outlines() {
        let mut b = Builder::new(false);
        b.add(Shape::Cube, M4::rot_y(0.6) * M4::rot_x(0.4), &Material::rgb([230, 230, 230]));
        for style in StageStyle::ALL {
            let pic = draw(&b.parts, &cam(), style, 80, 80, &|_, _| [0.5, 0.5, 0.5, 1.0]);
            assert!(pic.data.chunks(4).all(|p| p[3] == 255), "{style:?}");
        }
        let cartoon = draw(&b.parts, &cam(), StageStyle::Cartoon, 80, 80, &|_, _| [1.0, 1.0, 1.0, 1.0]);
        assert!(cartoon.data.chunks(4).any(|p| p[0] < 60), "dark outline somewhere");
    }

    #[test]
    fn a_camera_inside_a_wall_does_not_break() {
        let mut b = Builder::new(false);
        b.add(Shape::Cube, M4::scale(v3(10.0, 10.0, 10.0)), &Material::rgb([100, 100, 100]));
        let pic = draw(&b.parts, &cam(), StageStyle::Cartoon, 32, 32, &|_, _| [0.0; 4]);
        assert_eq!(pic.data.len(), 32 * 32 * 4);
    }
}
