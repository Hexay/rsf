//! `colliders.bin`: a little-endian dump of a `ColliderLibrary`. Rebuilt per game build by
//! `rsf-physics bake`, never edited, so there is no versioning beyond the magic: 02 appends the
//! destruction stages, 03 each part's `excludeLayers`, 04 the `WRLD`/`MATL` sections, 05 the
//! `DSTR`/`SEED` sections; older files still load. A 03+ file may end in trailing sections
//! (`codec_sections`). Readers reject a newer format, so each one gets its own file name
//! (`LIBRARY_FILE`; 03 `colliders.bin`, 04 `colliders4.bin`).

use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use super::{ColliderLibrary, Part, PartShape, Trs};
use crate::math::{Quat, Vec3, quat, v3};
use crate::mesh::TriMesh;

const MAGIC: &[u8; 8] = b"RSFPHY05";
const MAGIC_V4: &[u8; 8] = b"RSFPHY04";
const MAGIC_V3: &[u8; 8] = b"RSFPHY03";
const MAGIC_V2: &[u8; 8] = b"RSFPHY02";
const MAGIC_V1: &[u8; 8] = b"RSFPHY01";

pub(super) fn encode(lib: &ColliderLibrary) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(MAGIC);
    put_str(&mut w, &lib.build);
    put_meshes(&mut w, &lib.meshes[..lib.own_mesh_count()]);
    let mut ids: Vec<&u32> = lib.prefabs.keys().collect();
    ids.sort_unstable();
    put_u32(&mut w, ids.len() as u32);
    for id in ids {
        let parts = &lib.prefabs[id];
        put_u32(&mut w, *id);
        put_parts(&mut w, parts);
    }
    let mut staged: Vec<&u32> = lib.stages.keys().collect();
    staged.sort_unstable();
    put_u32(&mut w, staged.len() as u32);
    for id in staged {
        put_u32(&mut w, *id);
        put_u32(&mut w, lib.stages[id].len() as u32);
        for stage in &lib.stages[id] {
            put_u32(&mut w, stage.len() as u32);
            stage.iter().for_each(|&m| put_u32(&mut w, m));
        }
    }
    super::codec_sections::encode(&mut w, lib);
    w
}

pub(super) fn put_meshes(w: &mut Vec<u8>, meshes: &[Arc<TriMesh>]) {
    put_u32(w, meshes.len() as u32);
    for mesh in meshes {
        put_u32(w, mesh.vertices().len() as u32);
        for v in mesh.vertices() {
            put_v3(w, *v);
        }
        put_u32(w, mesh.triangle_count() as u32);
        for t in 0..mesh.triangle_count() as u32 {
            for i in mesh.triangle_indices(t) {
                put_u32(w, i);
            }
        }
    }
}

pub(super) fn read_meshes(r: &mut Reader) -> io::Result<Vec<Arc<TriMesh>>> {
    let mesh_count = r.u32()? as usize;
    let mut meshes = Vec::with_capacity(mesh_count);
    for _ in 0..mesh_count {
        let nv = r.u32()? as usize;
        let vertices: Vec<Vec3> = r.u32s(nv * 3)?.as_chunks::<3>().0.iter().map(|c| v3(f32::from_bits(c[0]), f32::from_bits(c[1]), f32::from_bits(c[2]))).collect();
        let nt = r.u32()? as usize;
        let indices = r.u32s(nt * 3)?;
        meshes.push(Arc::new(TriMesh::new(vertices, &indices).ok_or_else(|| bad("degenerate mesh"))?));
    }
    Ok(meshes)
}

pub(super) fn put_parts(w: &mut Vec<u8>, parts: &[Part]) {
    put_u32(w, parts.len() as u32);
    for part in parts {
        w.push(part.layer);
        put_u32(w, part.exclude_layers as u32);
        put_chain(w, &part.chain);
        match part.shape {
            PartShape::Box { center, size } => {
                w.push(0);
                put_v3(w, center);
                put_v3(w, size);
            }
            PartShape::Sphere { center, radius } => {
                w.push(1);
                put_v3(w, center);
                put_f32(w, radius);
            }
            PartShape::Capsule { center, radius, height, direction } => {
                w.push(2);
                put_v3(w, center);
                put_f32(w, radius);
                put_f32(w, height);
                w.push(direction);
            }
            PartShape::Mesh { mesh, convex } => {
                w.push(3);
                put_u32(w, mesh);
                w.push(u8::from(convex));
            }
        }
    }
}

pub(super) fn put_chain(w: &mut Vec<u8>, chain: &[Trs]) {
    put_u32(w, chain.len() as u32);
    for trs in chain {
        put_v3(w, trs.position);
        put_quat(w, trs.rotation);
        put_v3(w, trs.scale);
    }
}

pub(super) fn read_chain(r: &mut Reader) -> io::Result<Vec<Trs>> {
    (0..r.u32()?)
        .map(|_| Ok(Trs { position: r.v3()?, rotation: r.quat()?, scale: r.v3()? }))
        .collect()
}

pub(super) fn read_parts(r: &mut Reader, v3: bool, meshes: usize) -> io::Result<Vec<Part>> {
    let mut parts = Vec::new();
    for _ in 0..r.u32()? {
        let layer = r.u8()?;
        let exclude_layers = if v3 { r.u32()? as i32 } else { 0 };
        let chain = read_chain(r)?;
        let shape = match r.u8()? {
            0 => PartShape::Box { center: r.v3()?, size: r.v3()? },
            1 => PartShape::Sphere { center: r.v3()?, radius: r.f32()? },
            2 => PartShape::Capsule {
                center: r.v3()?,
                radius: r.f32()?,
                height: r.f32()?,
                direction: r.u8()?,
            },
            3 => {
                let mesh = r.u32()?;
                if mesh as usize >= meshes {
                    return Err(bad("mesh index out of range"));
                }
                PartShape::Mesh { mesh, convex: r.u8()? != 0 }
            }
            tag => return Err(bad(&format!("unknown shape tag {tag}"))),
        };
        parts.push(Part { layer, exclude_layers, chain, shape });
    }
    Ok(parts)
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<ColliderLibrary> {
    let mut r = Reader { bytes, at: 0 };
    let (v2, v3) = match r.take(8)? {
        m if m == MAGIC || m == MAGIC_V4 || m == MAGIC_V3 => (true, true),
        m if m == MAGIC_V2 => (true, false),
        m if m == MAGIC_V1 => (false, false),
        _ => return Err(bad("not a colliders.bin (bad magic)")),
    };
    let build = r.string()?;
    let meshes = read_meshes(&mut r)?;
    let mut prefabs = HashMap::new();
    for _ in 0..r.u32()? {
        let id = r.u32()?;
        prefabs.insert(id, read_parts(&mut r, v3, meshes.len())?);
    }
    let mut stages = HashMap::new();
    for _ in 0..if v2 { r.u32()? } else { 0 } {
        let id = r.u32()?;
        let list = (0..r.u32()?)
            .map(|_| {
                (0..r.u32()?)
                    .map(|_| {
                        let m = r.u32()?;
                        if m != super::NO_MESH && m as usize >= meshes.len() {
                            return Err(bad("stage mesh index out of range"));
                        }
                        Ok(m)
                    })
                    .collect::<io::Result<Vec<u32>>>()
            })
            .collect::<io::Result<Vec<_>>>()?;
        stages.insert(id, list);
    }
    let s = if v3 {
        super::codec_sections::decode(&mut r, meshes.len())?
    } else {
        Default::default()
    };
    Ok(ColliderLibrary {
        build,
        prefabs,
        meshes,
        stages,
        ignores: s.ignores,
        prevent: s.prevent,
        materials: s.materials,
        part_materials: s.part_materials,
        world: s.world,
        destroyers: s.destroyers,
        seeds: s.seeds,
        reroots: s.reroots,
        prevent_marks: Default::default(),
        triggers: Default::default(),
        water: Default::default(),
        creation: Default::default(),
        surfaces: Default::default(),
        biomes: Default::default(),
        toggled: HashMap::new(),
        toggled_base: None,
        root_scales: Default::default(),
        doors: Default::default(),
        bones: Default::default(),
        targets: Default::default(),
        sweeps: Default::default(),
        cranes: Default::default(),
    })
}

pub(super) fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

pub(super) fn put_u32(w: &mut Vec<u8>, v: u32) {
    w.extend_from_slice(&v.to_le_bytes());
}

fn put_f32(w: &mut Vec<u8>, v: f32) {
    w.extend_from_slice(&v.to_le_bytes());
}

fn put_v3(w: &mut Vec<u8>, v: Vec3) {
    [v.x, v.y, v.z].into_iter().for_each(|c| put_f32(w, c));
}

fn put_quat(w: &mut Vec<u8>, q: Quat) {
    [q.x, q.y, q.z, q.w].into_iter().for_each(|c| put_f32(w, c));
}

pub(super) fn put_str(w: &mut Vec<u8>, s: &str) {
    put_u32(w, s.len() as u32);
    w.extend_from_slice(s.as_bytes());
}

pub(super) struct Reader<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) at: usize,
}

impl Reader<'_> {
    pub(super) fn take(&mut self, n: usize) -> io::Result<&[u8]> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&e| e <= self.bytes.len())
            .ok_or_else(|| bad("truncated"))?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub(super) fn u32(&mut self) -> io::Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u32s(&mut self, n: usize) -> io::Result<Vec<u32>> {
        let b = self.take(n.checked_mul(4).ok_or_else(|| bad("truncated"))?)?;
        Ok(b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect())
    }
    fn f32(&mut self) -> io::Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn v3(&mut self) -> io::Result<Vec3> {
        Ok(v3(self.f32()?, self.f32()?, self.f32()?))
    }
    fn quat(&mut self) -> io::Result<Quat> {
        Ok(quat(self.f32()?, self.f32()?, self.f32()?, self.f32()?))
    }
    pub(super) fn string(&mut self) -> io::Result<String> {
        let n = self.u32()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| bad("string is not UTF-8"))
    }
}

#[cfg(test)]
#[path = "codec_tests.rs"]
mod tests;
