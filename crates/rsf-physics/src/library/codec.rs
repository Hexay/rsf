//! `colliders.bin`: a little-endian dump of a `ColliderLibrary`. Rebuilt per game build by
//! `rsf-physics bake`, never edited, so there is no versioning beyond the magic: 02 appends the
//! destruction stages, 03 each part's `excludeLayers`; 01 and 02 files still load. A 03 file may
//! end in an `IGNR` section (terrain-ignore volumes), which pre-volume readers never reach, then a
//! `PRVB` section (Prevent_Building triggers and their monument names), which pre-PRVB readers
//! never reach.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use super::{ColliderLibrary, Part, PartShape, Trs};
use crate::math::{Quat, Vec3, quat, v3};
use crate::mesh::TriMesh;

const MAGIC: &[u8; 8] = b"RSFPHY03";
const MAGIC_V2: &[u8; 8] = b"RSFPHY02";
const MAGIC_V1: &[u8; 8] = b"RSFPHY01";
const IGNORES: &[u8; 4] = b"IGNR";
const PREVENT: &[u8; 4] = b"PRVB";

pub(super) fn encode(lib: &ColliderLibrary) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(MAGIC);
    put_str(&mut w, &lib.build);
    put_u32(&mut w, lib.meshes.len() as u32);
    for mesh in &lib.meshes {
        put_u32(&mut w, mesh.vertices().len() as u32);
        for v in mesh.vertices() {
            put_v3(&mut w, *v);
        }
        put_u32(&mut w, mesh.triangle_count() as u32);
        for t in 0..mesh.triangle_count() as u32 {
            for i in mesh.triangle_indices(t) {
                put_u32(&mut w, i);
            }
        }
    }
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
    // IGNR stays first (even empty) so that pre-PRVB readers, which stop after it, still load.
    if !lib.ignores.is_empty() || !lib.prevent.is_empty() {
        w.extend_from_slice(IGNORES);
        let mut ids: Vec<&u32> = lib.ignores.keys().collect();
        ids.sort_unstable();
        put_u32(&mut w, ids.len() as u32);
        for id in ids {
            put_u32(&mut w, *id);
            put_parts(&mut w, &lib.ignores[id]);
        }
    }
    if !lib.prevent.is_empty() {
        w.extend_from_slice(PREVENT);
        let mut ids: Vec<&u32> = lib.prevent.keys().collect();
        ids.sort_unstable();
        put_u32(&mut w, ids.len() as u32);
        for id in ids {
            let (parts, names): (Vec<Part>, Vec<&String>) =
                lib.prevent[id].iter().map(|(p, n)| (p.clone(), n)).unzip();
            put_u32(&mut w, *id);
            put_parts(&mut w, &parts);
            names.into_iter().for_each(|n| put_str(&mut w, n));
        }
    }
    w
}

fn put_parts(w: &mut Vec<u8>, parts: &[Part]) {
    put_u32(w, parts.len() as u32);
    for part in parts {
        w.push(part.layer);
        put_u32(w, part.exclude_layers as u32);
        put_u32(w, part.chain.len() as u32);
        for trs in &part.chain {
            put_v3(w, trs.position);
            put_quat(w, trs.rotation);
            put_v3(w, trs.scale);
        }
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

fn read_parts(r: &mut Reader, v3: bool, meshes: usize) -> io::Result<Vec<Part>> {
    let mut parts = Vec::new();
    for _ in 0..r.u32()? {
        let layer = r.u8()?;
        let exclude_layers = if v3 { r.u32()? as i32 } else { 0 };
        let chain = (0..r.u32()?)
            .map(|_| {
                Ok(Trs {
                    position: r.v3()?,
                    rotation: r.quat()?,
                    scale: r.v3()?,
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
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
        m if m == MAGIC => (true, true),
        m if m == MAGIC_V2 => (true, false),
        m if m == MAGIC_V1 => (false, false),
        _ => return Err(bad("not a colliders.bin (bad magic)")),
    };
    let build = r.string()?;
    let mesh_count = r.u32()? as usize;
    let mut meshes = Vec::with_capacity(mesh_count);
    for _ in 0..mesh_count {
        let vertices = (0..r.u32()?)
            .map(|_| r.v3())
            .collect::<io::Result<Vec<_>>>()?;
        let indices = (0..r.u32()? * 3)
            .map(|_| r.u32())
            .collect::<io::Result<Vec<_>>>()?;
        meshes.push(Arc::new(
            TriMesh::new(vertices, &indices).ok_or_else(|| bad("degenerate mesh"))?,
        ));
    }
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
    let mut ignores = HashMap::new();
    let mut prevent = HashMap::new();
    while v3 && r.at < r.bytes.len() {
        match r.take(4)? {
            t if t == IGNORES => {
                for _ in 0..r.u32()? {
                    let id = r.u32()?;
                    ignores.insert(id, read_parts(&mut r, true, meshes.len())?);
                }
            }
            t if t == PREVENT => {
                for _ in 0..r.u32()? {
                    let id = r.u32()?;
                    let parts = read_parts(&mut r, true, meshes.len())?;
                    let named = parts
                        .into_iter()
                        .map(|p| Ok((p, r.string()?)))
                        .collect::<io::Result<Vec<_>>>()?;
                    prevent.insert(id, named);
                }
            }
            _ => return Err(bad("unknown trailing section")),
        }
    }
    Ok(ColliderLibrary {
        build,
        prefabs,
        meshes,
        stages,
        ignores,
        prevent,
    })
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

fn put_u32(w: &mut Vec<u8>, v: u32) {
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

fn put_str(w: &mut Vec<u8>, s: &str) {
    put_u32(w, s.len() as u32);
    w.extend_from_slice(s.as_bytes());
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> io::Result<&[u8]> {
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
    fn u32(&mut self) -> io::Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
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
    fn string(&mut self) -> io::Result<String> {
        let n = self.u32()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| bad("build name is not UTF-8"))
    }
}

#[cfg(test)]
#[path = "codec_tests.rs"]
mod tests;
