//! `colliders.bin`: a little-endian dump of a `ColliderLibrary`. Rebuilt per game build by
//! `rsf-physics bake`, never edited, so there is no versioning beyond the magic.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use super::{ColliderLibrary, Part, PartShape, Trs};
use crate::math::{Quat, Vec3, quat, v3};
use crate::mesh::TriMesh;

const MAGIC: &[u8; 8] = b"RSFPHY01";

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
        put_u32(&mut w, parts.len() as u32);
        for part in parts {
            w.push(part.layer);
            put_u32(&mut w, part.chain.len() as u32);
            for trs in &part.chain {
                put_v3(&mut w, trs.position);
                put_quat(&mut w, trs.rotation);
                put_v3(&mut w, trs.scale);
            }
            match part.shape {
                PartShape::Box { center, size } => {
                    w.push(0);
                    put_v3(&mut w, center);
                    put_v3(&mut w, size);
                }
                PartShape::Sphere { center, radius } => {
                    w.push(1);
                    put_v3(&mut w, center);
                    put_f32(&mut w, radius);
                }
                PartShape::Capsule {
                    center,
                    radius,
                    height,
                    direction,
                } => {
                    w.push(2);
                    put_v3(&mut w, center);
                    put_f32(&mut w, radius);
                    put_f32(&mut w, height);
                    w.push(direction);
                }
                PartShape::Mesh { mesh, convex } => {
                    w.push(3);
                    put_u32(&mut w, mesh);
                    w.push(u8::from(convex));
                }
            }
        }
    }
    w
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<ColliderLibrary> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a colliders.bin (bad magic)"));
    }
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
        let mut parts = Vec::new();
        for _ in 0..r.u32()? {
            let layer = r.u8()?;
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
                0 => PartShape::Box {
                    center: r.v3()?,
                    size: r.v3()?,
                },
                1 => PartShape::Sphere {
                    center: r.v3()?,
                    radius: r.f32()?,
                },
                2 => PartShape::Capsule {
                    center: r.v3()?,
                    radius: r.f32()?,
                    height: r.f32()?,
                    direction: r.u8()?,
                },
                3 => {
                    let mesh = r.u32()?;
                    if mesh as usize >= meshes.len() {
                        return Err(bad("mesh index out of range"));
                    }
                    PartShape::Mesh {
                        mesh,
                        convex: r.u8()? != 0,
                    }
                }
                tag => return Err(bad(&format!("unknown shape tag {tag}"))),
            };
            parts.push(Part {
                layer,
                chain,
                shape,
            });
        }
        prefabs.insert(id, parts);
    }
    Ok(ColliderLibrary {
        build,
        prefabs,
        meshes,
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
mod tests {
    use super::*;

    #[test]
    fn a_library_round_trips() {
        let mesh = Arc::new(
            TriMesh::new(
                vec![v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)],
                &[0, 1, 2],
            )
            .unwrap_or_else(|| panic!("mesh")),
        );
        let trs = Trs {
            position: v3(1.0, 2.0, 3.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        let parts = vec![
            Part {
                layer: 16,
                chain: vec![],
                shape: PartShape::Mesh {
                    mesh: 0,
                    convex: false,
                },
            },
            Part {
                layer: 0,
                chain: vec![trs],
                shape: PartShape::Box {
                    center: v3(0.5, 0.0, 0.0),
                    size: Vec3::ONE,
                },
            },
            Part {
                layer: 30,
                chain: vec![trs, trs],
                shape: PartShape::Capsule {
                    center: Vec3::ZERO,
                    radius: 0.5,
                    height: 3.0,
                    direction: 1,
                },
            },
            Part {
                layer: 8,
                chain: vec![],
                shape: PartShape::Sphere {
                    center: Vec3::ZERO,
                    radius: 2.0,
                },
            },
        ];
        let lib = ColliderLibrary::new(
            "25675327".into(),
            HashMap::from([(42, parts.clone())]),
            vec![mesh],
        );
        let back = decode(&encode(&lib)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back.build, "25675327");
        assert_eq!(back.prefab(42), Some(parts.as_slice()));
        assert_eq!(back.meshes()[0].vertices(), lib.meshes()[0].vertices());
        assert!(decode(&encode(&lib)[..20]).is_err());
    }
}
