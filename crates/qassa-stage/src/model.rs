//! 3D files in and out. In: glTF, GLB or VRM made in Blender, VRoid Studio
//! or elsewhere, used as an object in the scene (shape, colours and
//! pictures; it does not move its own bones). Out: the scene as one GLB
//! file, to open in Blender or any 3D app.

use crate::math::{v3, M4, V3};
use crate::mesh::{Builder, Material, Mesh, Part, Texture, Vertex};
use std::path::Path;
use std::sync::Arc;

/// A 3D file, ready to place.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub parts: Vec<(Arc<Mesh>, M4, Material)>,
    /// Smallest box around it all.
    pub lo: V3,
    pub hi: V3,
    /// A person (VRM): placed person-sized.
    pub person: bool,
}

#[derive(Debug)]
pub struct ModelError(pub String);

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ModelError {}

/// Most triangles taken from one file, so a heavy file cannot freeze the app.
pub const MAX_TRIANGLES: usize = 400_000;

fn texture_of(img: &gltf::image::Data) -> Option<Texture> {
    use gltf::image::Format;
    let n = (img.width * img.height) as usize;
    let data = match img.format {
        Format::R8G8B8A8 => img.pixels.clone(),
        Format::R8G8B8 => img.pixels.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        Format::R8 => img.pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        Format::R8G8 => img.pixels.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        _ => return None,
    };
    (data.len() == n * 4).then_some(Texture { width: img.width, height: img.height, data })
}

impl Model {
    /// Reads a glTF, GLB or VRM file.
    pub fn open(path: &Path) -> Result<Model, ModelError> {
        let (doc, buffers, images) = gltf::import(path).map_err(|e| ModelError(format!("could not read the 3D file: {e}")))?;
        let textures: Vec<Option<Arc<Texture>>> = images.iter().map(|i| texture_of(i).map(Arc::new)).collect();
        let mut model = Model { person: path.extension().is_some_and(|e| e.eq_ignore_ascii_case("vrm")), ..Model::default() };
        let mut lo = v3(f32::MAX, f32::MAX, f32::MAX);
        let mut hi = v3(f32::MIN, f32::MIN, f32::MIN);
        let mut tris = 0usize;
        let scene = doc.default_scene().or_else(|| doc.scenes().next()).ok_or_else(|| ModelError("the 3D file has no scene".into()))?;
        let mut stack: Vec<(gltf::Node, M4)> = scene.nodes().map(|n| (n, M4::IDENTITY)).collect();
        while let Some((node, parent)) = stack.pop() {
            let m = M4 { m: node.transform().matrix() };
            let xf = parent * m;
            for child in node.children() {
                stack.push((child, xf));
            }
            let Some(mesh) = node.mesh() else { continue };
            for prim in mesh.primitives() {
                if prim.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                }
                let reader = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
                let Some(pos) = reader.read_positions() else { continue };
                let pos: Vec<[f32; 3]> = pos.collect();
                let normals: Vec<[f32; 3]> = reader.read_normals().map(|n| n.collect()).unwrap_or_default();
                let uvs: Vec<[f32; 2]> = reader.read_tex_coords(0).map(|t| t.into_f32().collect()).unwrap_or_default();
                let idx: Vec<u32> = match reader.read_indices() {
                    Some(i) => i.into_u32().collect(),
                    None => (0..pos.len() as u32).collect(),
                };
                tris += idx.len() / 3;
                if tris > MAX_TRIANGLES {
                    return Err(ModelError(format!("the 3D file is too detailed (over {MAX_TRIANGLES} triangles); make a lighter copy")));
                }
                let mut out = Mesh::default();
                for (i, p) in pos.iter().enumerate() {
                    let pv = v3(p[0], p[1], p[2]);
                    let w = xf.point(pv);
                    lo = v3(lo.x.min(w.x), lo.y.min(w.y), lo.z.min(w.z));
                    hi = v3(hi.x.max(w.x), hi.y.max(w.y), hi.z.max(w.z));
                    let n = normals.get(i).map(|n| v3(n[0], n[1], n[2])).unwrap_or(v3(0.0, 1.0, 0.0));
                    out.verts.push(Vertex { p: pv, n, uv: uvs.get(i).copied().unwrap_or([0.0, 0.0]) });
                }
                if normals.is_empty() {
                    flat_normals(&mut out, &idx);
                }
                out.tris = idx.chunks_exact(3).filter(|t| t.iter().all(|&i| (i as usize) < out.verts.len())).map(|t| [t[0], t[1], t[2]]).collect();
                let pbr = prim.material().pbr_metallic_roughness();
                let f = pbr.base_color_factor();
                let mut mat = Material::rgb([(f[0] * 255.0) as u8, (f[1] * 255.0) as u8, (f[2] * 255.0) as u8]);
                mat.shine = (1.0 - pbr.roughness_factor()).clamp(0.0, 1.0) * 0.6;
                if let Some(info) = pbr.base_color_texture() {
                    mat.texture = textures.get(info.texture().source().index()).cloned().flatten();
                }
                model.parts.push((Arc::new(out), xf, mat));
            }
        }
        if model.parts.is_empty() {
            return Err(ModelError("the 3D file has no shapes Qassa can draw".into()));
        }
        model.lo = lo;
        model.hi = hi;
        Ok(model)
    }

    /// Puts it in the scene standing on the floor at `at`, `size` metres at
    /// its longest side (a person: tall as a person).
    pub fn place(&self, b: &mut Builder, at: &M4, size: f32) {
        let ext = self.hi - self.lo;
        let longest = ext.x.max(ext.y).max(ext.z).max(1e-4);
        let k = if self.person { 1.65 * size / ext.y.max(1e-4) } else { size / longest };
        let centre = v3((self.lo.x + self.hi.x) / 2.0, self.lo.y, (self.lo.z + self.hi.z) / 2.0);
        let fit = *at * M4::scale(v3(k, k, k)) * M4::translate(-centre);
        for (mesh, xf, mat) in &self.parts {
            b.add_mesh(mesh.clone(), fit * *xf, mat);
        }
    }
}

fn flat_normals(m: &mut Mesh, idx: &[u32]) {
    for t in idx.chunks_exact(3) {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        if a.max(b).max(c) >= m.verts.len() {
            continue;
        }
        let n = (m.verts[b].p - m.verts[a].p).cross(m.verts[c].p - m.verts[a].p).norm();
        for i in [a, b, c] {
            m.verts[i].n = n;
        }
    }
}

/// The scene's shapes as one GLB file (metres, y up), each colour its own material.
pub fn to_glb(parts: &[Part]) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut materials = Vec::new();
    let mut prims = Vec::new();
    for part in parts {
        let nm = part.xf.normal_matrix();
        let base = views.len();
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        let start = bin.len();
        for v in &part.mesh.verts {
            let p = part.xf.point(v.p);
            for (k, c) in [p.x, p.y, p.z].iter().enumerate() {
                lo[k] = lo[k].min(*c);
                hi[k] = hi[k].max(*c);
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        views.push(serde_json::json!({"buffer": 0, "byteOffset": start, "byteLength": bin.len() - start, "target": 34962}));
        let start = bin.len();
        for v in &part.mesh.verts {
            let n = nm.dir(v.n).norm();
            for c in [n.x, n.y, n.z] {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        views.push(serde_json::json!({"buffer": 0, "byteOffset": start, "byteLength": bin.len() - start, "target": 34962}));
        let start = bin.len();
        for t in &part.mesh.tris {
            for i in t {
                bin.extend_from_slice(&i.to_le_bytes());
            }
        }
        views.push(serde_json::json!({"buffer": 0, "byteOffset": start, "byteLength": bin.len() - start, "target": 34963}));
        let n = part.mesh.verts.len();
        let a = accessors.len();
        accessors.push(serde_json::json!({"bufferView": base, "componentType": 5126, "count": n, "type": "VEC3", "min": lo, "max": hi}));
        accessors.push(serde_json::json!({"bufferView": base + 1, "componentType": 5126, "count": n, "type": "VEC3"}));
        accessors.push(serde_json::json!({"bufferView": base + 2, "componentType": 5125, "count": part.mesh.tris.len() * 3, "type": "SCALAR"}));
        let c = part.mat.colour;
        let mi = materials.len();
        materials.push(serde_json::json!({"pbrMetallicRoughness": {"baseColorFactor": [c[0], c[1], c[2], 1.0], "metallicFactor": 0.0, "roughnessFactor": 1.0 - part.mat.shine * 0.8}}));
        prims.push(serde_json::json!({"attributes": {"POSITION": a, "NORMAL": a + 1}, "indices": a + 2, "material": mi}));
    }
    let json = serde_json::json!({
        "asset": {"version": "2.0", "generator": "Qassa"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": "Qassa scene"}],
        "meshes": [{"primitives": prims}],
        "materials": materials,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": bin.len()}],
    });
    let mut js = serde_json::to_vec(&json).unwrap_or_default();
    while !js.len().is_multiple_of(4) {
        js.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + js.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(js.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&js);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Shape;

    #[test]
    fn a_scene_goes_out_and_comes_back() {
        let mut b = Builder::new(false);
        b.add(Shape::Cube, M4::translate(v3(0.0, 1.0, 0.0)), &Material::rgb([200, 20, 20]));
        b.add(Shape::Sphere, M4::translate(v3(2.0, 1.0, 0.0)), &Material::rgb([20, 200, 20]));
        let glb = to_glb(&b.parts);
        let dir = std::env::temp_dir().join(format!("qassa-stage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("scene.glb");
        std::fs::write(&file, glb).unwrap();
        let m = Model::open(&file).unwrap();
        assert_eq!(m.parts.len(), 2);
        assert!((m.hi.x - 3.0).abs() < 1e-3 && (m.lo.y - 0.0).abs() < 1e-3, "{:?} {:?}", m.lo, m.hi);
        assert!(m.parts[0].2.colour[0] > 0.7, "colours kept");
        let mut b2 = Builder::new(false);
        m.place(&mut b2, &M4::IDENTITY, 1.0);
        assert_eq!(b2.parts.len(), 2);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_broken_file_says_so() {
        let dir = std::env::temp_dir().join(format!("qassa-stage-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bad.glb");
        std::fs::write(&file, b"not a model").unwrap();
        assert!(Model::open(&file).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
