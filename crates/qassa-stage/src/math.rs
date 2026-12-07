//! Small 3D maths: vectors and 4x4 matrices (column vectors, right-handed,
//! y up, the camera looking down -z).

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-9 {
            self * (1.0 / l)
        } else {
            v3(0.0, 1.0, 0.0)
        }
    }
    pub fn mul_each(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    pub fn lerp(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, s: f32) -> V3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

/// Column-major 4x4 matrix: `m[col][row]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M4 {
    pub m: [[f32; 4]; 4],
}

impl Default for M4 {
    fn default() -> M4 {
        M4::IDENTITY
    }
}

impl M4 {
    pub const IDENTITY: M4 = M4 { m: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] };

    pub fn translate(t: V3) -> M4 {
        let mut r = M4::IDENTITY;
        r.m[3] = [t.x, t.y, t.z, 1.0];
        r
    }
    pub fn scale(s: V3) -> M4 {
        let mut r = M4::IDENTITY;
        r.m[0][0] = s.x;
        r.m[1][1] = s.y;
        r.m[2][2] = s.z;
        r
    }
    pub fn rot_x(a: f32) -> M4 {
        let (s, c) = a.sin_cos();
        M4 { m: [[1.0, 0.0, 0.0, 0.0], [0.0, c, s, 0.0], [0.0, -s, c, 0.0], [0.0, 0.0, 0.0, 1.0]] }
    }
    pub fn rot_y(a: f32) -> M4 {
        let (s, c) = a.sin_cos();
        M4 { m: [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]] }
    }
    pub fn rot_z(a: f32) -> M4 {
        let (s, c) = a.sin_cos();
        M4 { m: [[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] }
    }
    /// Translate, then rotate (y, x, z order applied as z·x·y), then scale.
    pub fn trs(t: V3, rot: V3, s: V3) -> M4 {
        M4::translate(t) * M4::rot_y(rot.y) * M4::rot_x(rot.x) * M4::rot_z(rot.z) * M4::scale(s)
    }
    pub fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> M4 {
        let f = 1.0 / (fov_y / 2.0).tan();
        let mut r = M4 { m: [[0.0; 4]; 4] };
        r.m[0][0] = f / aspect;
        r.m[1][1] = f;
        r.m[2][2] = (far + near) / (near - far);
        r.m[2][3] = -1.0;
        r.m[3][2] = 2.0 * far * near / (near - far);
        r
    }
    pub fn look_at(eye: V3, target: V3, up: V3) -> M4 {
        let f = (target - eye).norm();
        let s = f.cross(up).norm();
        let u = s.cross(f);
        M4 { m: [[s.x, u.x, -f.x, 0.0], [s.y, u.y, -f.y, 0.0], [s.z, u.z, -f.z, 0.0], [-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0]] }
    }
    pub fn point(&self, p: V3) -> V3 {
        let m = &self.m;
        v3(
            m[0][0] * p.x + m[1][0] * p.y + m[2][0] * p.z + m[3][0],
            m[0][1] * p.x + m[1][1] * p.y + m[2][1] * p.z + m[3][1],
            m[0][2] * p.x + m[1][2] * p.y + m[2][2] * p.z + m[3][2],
        )
    }
    pub fn point4(&self, p: V3) -> [f32; 4] {
        let m = &self.m;
        let mut o = [0.0; 4];
        for (r, v) in o.iter_mut().enumerate() {
            *v = m[0][r] * p.x + m[1][r] * p.y + m[2][r] * p.z + m[3][r];
        }
        o
    }
    /// A direction (no translation).
    pub fn dir(&self, d: V3) -> V3 {
        let m = &self.m;
        v3(m[0][0] * d.x + m[1][0] * d.y + m[2][0] * d.z, m[0][1] * d.x + m[1][1] * d.y + m[2][1] * d.z, m[0][2] * d.x + m[1][2] * d.y + m[2][2] * d.z)
    }
    /// For normals under non-uniform scale: the inverse transpose of the 3x3 part.
    pub fn normal_matrix(&self) -> M4 {
        let a = &self.m;
        let (a00, a01, a02) = (a[0][0], a[1][0], a[2][0]);
        let (a10, a11, a12) = (a[0][1], a[1][1], a[2][1]);
        let (a20, a21, a22) = (a[0][2], a[1][2], a[2][2]);
        let c00 = a11 * a22 - a12 * a21;
        let c01 = -(a10 * a22 - a12 * a20);
        let c02 = a10 * a21 - a11 * a20;
        let c10 = -(a01 * a22 - a02 * a21);
        let c11 = a00 * a22 - a02 * a20;
        let c12 = -(a00 * a21 - a01 * a20);
        let c20 = a01 * a12 - a02 * a11;
        let c21 = -(a00 * a12 - a02 * a10);
        let c22 = a00 * a11 - a01 * a10;
        // Cofactor matrix = det * inverse transpose; the scale does not matter for normals.
        M4 { m: [[c00, c01, c02, 0.0], [c10, c11, c12, 0.0], [c20, c21, c22, 0.0], [0.0, 0.0, 0.0, 1.0]] }
    }
}

impl Mul for M4 {
    type Output = M4;
    fn mul(self, o: M4) -> M4 {
        let mut r = [[0.0f32; 4]; 4];
        for (c, col) in r.iter_mut().enumerate() {
            for (row, v) in col.iter_mut().enumerate() {
                *v = (0..4).map(|k| self.m[k][row] * o.m[c][k]).sum();
            }
        }
        M4 { m: r }
    }
}

/// Smooth 0..1 ease.
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A stable pseudo-random number in 0..1 from a seed.
pub fn hash01(seed: u64) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

pub fn seed_of(s: &str) -> u64 {
    s.bytes().fold(1469598103934665603u64, |h, b| (h ^ b as u64).wrapping_mul(1099511628211))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrices_compose() {
        let m = M4::translate(v3(1.0, 2.0, 3.0)) * M4::scale(v3(2.0, 2.0, 2.0));
        assert_eq!(m.point(v3(1.0, 1.0, 1.0)), v3(3.0, 4.0, 5.0));
        let r = M4::rot_y(std::f32::consts::FRAC_PI_2).point(v3(1.0, 0.0, 0.0));
        assert!((r.z + 1.0).abs() < 1e-5, "{r:?}");
        let v = M4::look_at(v3(0.0, 0.0, 5.0), V3::default(), v3(0.0, 1.0, 0.0)).point(V3::default());
        assert!((v.z + 5.0).abs() < 1e-5);
    }

    #[test]
    fn normals_stay_perpendicular_under_squash() {
        let m = M4::scale(v3(1.0, 0.25, 1.0));
        let n = m.normal_matrix().dir(v3(0.0, 1.0, 1.0).norm()).norm();
        let tangent = m.dir(v3(0.0, 1.0, -1.0));
        assert!(n.dot(tangent).abs() < 1e-5);
    }
}
