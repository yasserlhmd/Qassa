//! Shapes the scenes are built from: spheres, boxes, cylinders, cones,
//! capsules, rings and flat cards, each made once and reused.

use crate::math::{v3, M4, V3};
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, Default)]
pub struct Vertex {
    pub p: V3,
    pub n: V3,
    pub uv: [f32; 2],
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub verts: Vec<Vertex>,
    pub tris: Vec<[u32; 3]>,
}

impl Mesh {
    fn push(&mut self, p: V3, n: V3, uv: [f32; 2]) -> u32 {
        self.verts.push(Vertex { p, n, uv });
        (self.verts.len() - 1) as u32
    }

    /// The smallest box around it.
    pub fn bounds(&self) -> (V3, V3) {
        let mut lo = v3(f32::MAX, f32::MAX, f32::MAX);
        let mut hi = v3(f32::MIN, f32::MIN, f32::MIN);
        for v in &self.verts {
            lo = v3(lo.x.min(v.p.x), lo.y.min(v.p.y), lo.z.min(v.p.z));
            hi = v3(hi.x.max(v.p.x), hi.y.max(v.p.y), hi.z.max(v.p.z));
        }
        (lo, hi)
    }
}

/// A sphere of radius 1.
fn make_sphere(seg: u32, rings: u32) -> Mesh {
    let mut m = Mesh::default();
    for r in 0..=rings {
        let phi = PI * r as f32 / rings as f32;
        for s in 0..=seg {
            let th = TAU * s as f32 / seg as f32;
            let n = v3(phi.sin() * th.sin(), phi.cos(), phi.sin() * th.cos());
            m.push(n, n, [s as f32 / seg as f32, r as f32 / rings as f32]);
        }
    }
    let row = seg + 1;
    for r in 0..rings {
        for s in 0..seg {
            let a = r * row + s;
            let b = a + row;
            if r != 0 {
                m.tris.push([a, b, a + 1]);
            }
            if r != rings - 1 {
                m.tris.push([a + 1, b, b + 1]);
            }
        }
    }
    m
}

/// A box from -1 to 1 on each side, with a picture's full width on each face.
fn make_cube() -> Mesh {
    let mut m = Mesh::default();
    let faces = [
        (v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)),
        (v3(0.0, 0.0, -1.0), v3(-1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)),
        (v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0), v3(0.0, 1.0, 0.0)),
        (v3(-1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0)),
        (v3(0.0, 1.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0)),
        (v3(0.0, -1.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0)),
    ];
    for (n, u, w) in faces {
        let base = m.verts.len() as u32;
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            m.push(n + u * a + w * b, n, [(a + 1.0) / 2.0, 1.0 - (b + 1.0) / 2.0]);
        }
        m.tris.push([base, base + 1, base + 2]);
        m.tris.push([base, base + 2, base + 3]);
    }
    m
}

/// A cylinder of radius 1 from y=0 to y=1, `top` the top radius (0 makes a cone).
fn make_cylinder(seg: u32, top: f32, caps: bool) -> Mesh {
    let mut m = Mesh::default();
    let slope = 1.0 - top;
    for s in 0..=seg {
        let th = TAU * s as f32 / seg as f32;
        let (sn, cs) = th.sin_cos();
        let n = v3(sn, slope, cs).norm();
        m.push(v3(sn, 0.0, cs), n, [s as f32 / seg as f32, 1.0]);
        m.push(v3(sn * top, 1.0, cs * top), n, [s as f32 / seg as f32, 0.0]);
    }
    for s in 0..seg {
        let a = s * 2;
        m.tris.push([a, a + 2, a + 1]);
        m.tris.push([a + 1, a + 2, a + 3]);
    }
    if caps {
        for (y, r, up) in [(0.0, 1.0, false), (1.0, top, true)] {
            if r <= 0.0 {
                continue;
            }
            let n = v3(0.0, if up { 1.0 } else { -1.0 }, 0.0);
            let c = m.push(v3(0.0, y, 0.0), n, [0.5, 0.5]);
            let first = m.verts.len() as u32;
            for s in 0..=seg {
                let th = TAU * s as f32 / seg as f32;
                let (sn, cs) = th.sin_cos();
                m.push(v3(sn * r, y, cs * r), n, [0.5 + sn / 2.0, 0.5 + cs / 2.0]);
            }
            for s in 0..seg {
                let (a, b) = (first + s, first + s + 1);
                m.tris.push(if up { [c, a, b] } else { [c, b, a] });
            }
        }
    }
    m
}

/// A ring (torus) of radius 1 with a tube of radius `tube`, lying flat (around y).
fn make_torus(seg: u32, sides: u32, tube: f32) -> Mesh {
    let mut m = Mesh::default();
    for i in 0..=seg {
        let u = TAU * i as f32 / seg as f32;
        for j in 0..=sides {
            let w = TAU * j as f32 / sides as f32;
            let centre = v3(u.sin(), 0.0, u.cos());
            let n = centre * w.cos() + v3(0.0, w.sin(), 0.0);
            m.push(centre + n * tube, n, [i as f32 / seg as f32, j as f32 / sides as f32]);
        }
    }
    let row = sides + 1;
    for i in 0..seg {
        for j in 0..sides {
            let a = i * row + j;
            let b = a + row;
            m.tris.push([a, a + 1, b]);
            m.tris.push([a + 1, b + 1, b]);
        }
    }
    m
}

/// A flat card from -1 to 1 in x and y, facing +z, both sides.
fn make_card() -> Mesh {
    let mut m = Mesh::default();
    for (z, n) in [(0.0f32, 1.0f32), (-0.0, -1.0)] {
        let base = m.verts.len() as u32;
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let u = if n > 0.0 { (a + 1.0) / 2.0 } else { 1.0 - (a + 1.0) / 2.0 };
            m.push(v3(a, b, z), v3(0.0, 0.0, n), [u, 1.0 - (b + 1.0) / 2.0]);
        }
        if n > 0.0 {
            m.tris.push([base, base + 1, base + 2]);
            m.tris.push([base, base + 2, base + 3]);
        } else {
            m.tris.push([base, base + 2, base + 1]);
            m.tris.push([base, base + 3, base + 2]);
        }
    }
    m
}

macro_rules! cached {
    ($name:ident, $make:expr) => {
        pub fn $name() -> Arc<Mesh> {
            static M: OnceLock<Arc<Mesh>> = OnceLock::new();
            M.get_or_init(|| Arc::new($make)).clone()
        }
    };
}

cached!(sphere, make_sphere(28, 18));
cached!(sphere_low, make_sphere(9, 6));
cached!(cube, make_cube());
cached!(cylinder, make_cylinder(24, 1.0, true));
cached!(cylinder_low, make_cylinder(7, 1.0, true));
cached!(cone, make_cylinder(24, 0.0, true));
cached!(cone_low, make_cylinder(6, 0.0, true));
cached!(tube, make_cylinder(24, 1.0, false));
cached!(card, make_card());
cached!(ring, make_torus(28, 10, 0.18));
cached!(ring_thin, make_torus(28, 8, 0.07));

/// Low-poly style uses fewer, flatter faces.
pub fn shape(kind: Shape, low: bool) -> Arc<Mesh> {
    match (kind, low) {
        (Shape::Sphere, false) => sphere(),
        (Shape::Sphere, true) => sphere_low(),
        (Shape::Cube, _) => cube(),
        (Shape::Cylinder, false) => cylinder(),
        (Shape::Cylinder, true) => cylinder_low(),
        (Shape::Cone, false) => cone(),
        (Shape::Cone, true) => cone_low(),
        (Shape::Tube, _) => tube(),
        (Shape::Card, _) => card(),
        (Shape::Ring, _) => ring(),
        (Shape::RingThin, _) => ring_thin(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Sphere,
    Cube,
    Cylinder,
    Cone,
    Tube,
    Card,
    Ring,
    RingThin,
}

/// A picture to paint on a shape, straight (not premultiplied) RGBA.
#[derive(Clone, Debug)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Texture {
    pub fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        if self.width == 0 || self.height == 0 {
            return [1.0, 0.0, 1.0, 1.0];
        }
        let x = ((u.clamp(0.0, 1.0)) * (self.width - 1) as f32).round() as usize;
        let y = ((v.clamp(0.0, 1.0)) * (self.height - 1) as f32).round() as usize;
        let i = (y * self.width as usize + x) * 4;
        let p = &self.data[i..i + 4];
        [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0]
    }

    pub fn aspect(&self) -> f32 {
        self.width.max(1) as f32 / self.height.max(1) as f32
    }
}

/// How a part's surface looks.
#[derive(Clone, Debug)]
pub struct Material {
    /// Linear 0..1 colour.
    pub colour: [f32; 3],
    /// 0 matte .. 1 very shiny.
    pub shine: f32,
    /// Glows on its own (lamps, screens, neon edges).
    pub glow: f32,
    pub texture: Option<Arc<Texture>>,
    /// Drawn without outlines (eyes' shine, tiny details).
    pub no_outline: bool,
}

impl Material {
    pub fn rgb(c: [u8; 3]) -> Material {
        Material { colour: [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0], shine: 0.0, glow: 0.0, texture: None, no_outline: false }
    }
    pub fn hex(s: &str, fallback: [u8; 3]) -> Material {
        Material::rgb(qassa_timeline::hex_rgb(s).unwrap_or(fallback))
    }
    pub fn shiny(mut self, s: f32) -> Material {
        self.shine = s;
        self
    }
    pub fn glowing(mut self, g: f32) -> Material {
        self.glow = g;
        self
    }
    pub fn plain(mut self) -> Material {
        self.no_outline = true;
        self
    }
    pub fn darker(&self, k: f32) -> Material {
        let mut m = self.clone();
        m.colour = m.colour.map(|c| c * k);
        m
    }
}

/// One shape placed in the scene.
#[derive(Clone, Debug)]
pub struct Part {
    pub mesh: Arc<Mesh>,
    pub xf: M4,
    pub mat: Material,
    /// Which thing it belongs to (outlines are drawn between things).
    pub group: u32,
}

/// Collects parts while building a scene.
#[derive(Default)]
pub struct Builder {
    pub parts: Vec<Part>,
    pub low: bool,
    pub group: u32,
}

impl Builder {
    pub fn new(low: bool) -> Builder {
        Builder { parts: Vec::new(), low, group: 1 }
    }
    pub fn next_group(&mut self) {
        self.group += 1;
    }
    pub fn add(&mut self, shape: Shape, xf: M4, mat: &Material) {
        self.parts.push(Part { mesh: crate::mesh::shape(shape, self.low), xf, mat: mat.clone(), group: self.group });
    }
    pub fn add_mesh(&mut self, mesh: Arc<Mesh>, xf: M4, mat: &Material) {
        self.parts.push(Part { mesh, xf, mat: mat.clone(), group: self.group });
    }
    /// An ellipsoid at `c` with half-sizes `r`, turned by `rot`.
    pub fn blob(&mut self, at: &M4, c: V3, r: V3, rot: V3, mat: &Material) {
        self.add(Shape::Sphere, *at * M4::trs(c, rot, r), mat);
    }
    /// A box at `c` with half-sizes `r`.
    pub fn block(&mut self, at: &M4, c: V3, r: V3, rot: V3, mat: &Material) {
        self.add(Shape::Cube, *at * M4::trs(c, rot, r), mat);
    }
    /// A round pole from `a` to `b` with radius `r` (a capsule with `round`).
    pub fn limb(&mut self, at: &M4, a: V3, b: V3, r: f32, round: bool, mat: &Material) {
        let d = b - a;
        let len = d.len().max(1e-4);
        let dir = d * (1.0 / len);
        // Turn y onto `dir`.
        let yaw = dir.x.atan2(dir.z);
        let pitch = (dir.x * dir.x + dir.z * dir.z).sqrt().atan2(dir.y);
        let rot = M4::rot_y(yaw) * M4::rot_x(pitch);
        self.add(Shape::Tube, *at * M4::translate(a) * rot * M4::scale(v3(r, len, r)), mat);
        if round {
            self.add(Shape::Sphere, *at * M4::trs(a, V3::default(), v3(r, r, r)), mat);
            self.add(Shape::Sphere, *at * M4::trs(b, V3::default(), v3(r, r, r)), mat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_closed_and_sized() {
        for m in [sphere(), cube(), cylinder(), cone(), ring(), card()] {
            assert!(!m.tris.is_empty());
            assert!(m.tris.iter().flatten().all(|&i| (i as usize) < m.verts.len()));
        }
        let (lo, hi) = sphere().bounds();
        assert!((hi.y - 1.0).abs() < 1e-5 && (lo.y + 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_limb_reaches_its_end() {
        let mut b = Builder::new(false);
        b.limb(&M4::IDENTITY, v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 0.0), 0.1, false, &Material::rgb([1, 1, 1]));
        let p = &b.parts[0];
        let top = p.xf.point(v3(0.0, 1.0, 0.0));
        assert!((top - v3(1.0, 1.0, 0.0)).len() < 1e-4, "{top:?}");
    }
}
