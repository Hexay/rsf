//! The `.hull` sidecar: each convex mesh's hull as PhysX cooks it (`rsf-physx hull-bake`; docs/physics/ORACLE.md
//! § Convex cooking), by the mesh's hash. A mesh without an entry keeps `mesh::hull`'s own.

use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::codec::{Reader, bad, put_str, put_u32};
use super::{ColliderLibrary, NO_MESH, Part, PartShape};
use crate::math::Vec3;
use crate::mesh::TriMesh;
use crate::mesh::bv4::mesh_hash;
use crate::mesh::hull::Plane;

const MAGIC: &[u8; 8] = b"RSFHUL\x00\x01";

/// PhysX's `Gu::ConvexHullData`, in its order, less what no ray reads (box, centre of mass, `mInternal`, edges).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CookedHull {
    pub planes: Vec<Plane>,
    /// Per plane, `vref8 | nbVerts << 16 | minIndex << 24`.
    pub polygons: Vec<u32>,
    pub vertices: Vec<Vec3>,
    /// The polygons' vertices (`vertexData8`).
    pub index: Vec<u8>,
}

pub type CookedHulls = HashMap<u64, CookedHull>;

pub fn encode(build: &str, hulls: &CookedHulls) -> Vec<u8> {
    let mut w = MAGIC.to_vec();
    put_str(&mut w, build);
    put_u32(&mut w, hulls.len() as u32);
    let mut hashes: Vec<&u64> = hulls.keys().collect();
    hashes.sort_unstable();
    for hash in hashes {
        let h = &hulls[hash];
        w.extend_from_slice(&hash.to_le_bytes());
        put_u32(&mut w, h.planes.len() as u32);
        put_u32(&mut w, h.vertices.len() as u32);
        put_u32(&mut w, h.index.len() as u32);
        for (p, polygon) in h.planes.iter().zip(&h.polygons) {
            [p.n.x, p.n.y, p.n.z, p.d].into_iter().for_each(|c| put_u32(&mut w, c.to_bits()));
            put_u32(&mut w, *polygon);
        }
        h.vertices.iter().flat_map(|v| [v.x, v.y, v.z]).for_each(|c| put_u32(&mut w, c.to_bits()));
        w.extend_from_slice(&h.index);
    }
    w
}

pub fn decode(bytes: &[u8]) -> io::Result<(String, CookedHulls)> {
    let mut r = Reader { bytes, at: 0 };
    if r.take(8)? != MAGIC {
        return Err(bad("not a hull sidecar (bad magic)"));
    }
    let build = r.string()?;
    let mut hulls = CookedHulls::new();
    for _ in 0..r.u32()? {
        let hash = u64::from(r.u32()?) | u64::from(r.u32()?) << 32;
        let (planes, vertices, index) = (r.u32()?, r.u32()?, r.u32()?);
        let mut h = CookedHull::default();
        for _ in 0..planes {
            h.planes.push(Plane { n: vec3(&mut r)?, d: f32::from_bits(r.u32()?) });
            h.polygons.push(r.u32()?);
        }
        for _ in 0..vertices {
            h.vertices.push(vec3(&mut r)?);
        }
        h.index = r.take(index as usize)?.to_vec();
        hulls.insert(hash, h);
    }
    Ok((build, hulls))
}

fn vec3(r: &mut Reader<'_>) -> io::Result<Vec3> {
    let mut f = || r.u32().map(f32::from_bits);
    Ok(Vec3 { x: f()?, y: f()?, z: f()? })
}

fn convex_of<'p>(parts: impl IntoIterator<Item = &'p Part>) -> impl Iterator<Item = u32> {
    parts.into_iter().filter_map(|p| match p.shape {
        PartShape::Mesh { mesh, convex: true } => Some(mesh),
        _ => None,
    })
}

impl ColliderLibrary {
    pub fn hulls_path(colliders: &Path) -> PathBuf {
        colliders.with_extension("hull")
    }

    /// Every mesh some collider holds as a convex one.
    pub fn convex_meshes(&self) -> Vec<&Arc<TriMesh>> {
        let asleep = self.toggled.values().flatten().flat_map(|n| &n.asleep);
        let variants = self.biomes.switches.values().flatten().flat_map(|s| &s.variants).flat_map(|v| &v.parts);
        let lists = self.prefabs.values().chain(self.ignores.values()).flatten();
        let prevent = self.prevent.values().flatten().map(|(p, _)| p);
        let world = self.world.iter().map(|w| &w.part);
        let mut own: BTreeSet<u32> = convex_of(lists.chain(asleep).chain(variants).chain(prevent).chain(world)).collect();
        // a stage swaps the mesh of the prefab's own collider, which stays convex
        for (id, stages) in &self.stages {
            if convex_of(self.prefab(*id).into_iter().flatten()).next().is_some() {
                own.extend(stages.iter().flatten().filter(|&&m| m != NO_MESH));
            }
        }
        let triggers = [&self.triggers, &self.water].into_iter().flat_map(|t| {
            let ids: BTreeSet<u32> = convex_of(t.parts.values().flatten()).collect();
            ids.into_iter().filter_map(|m| t.meshes.get(m as usize))
        });
        own.into_iter().filter_map(|m| self.meshes.get(m as usize)).chain(triggers).collect()
    }

    /// Gives every convex mesh its cooked hull; how many have none, and how many there are.
    pub fn adopt_hulls(&self, hulls: &CookedHulls) -> (usize, usize) {
        let meshes = self.convex_meshes();
        let missing = meshes.iter().filter(|m| hulls.get(&mesh_hash(m)).is_none_or(|h| !m.set_hull(h.planes.clone()))).count();
        (missing, meshes.len())
    }

    /// Without the sidecar every hull stays our own.
    pub(super) fn read_hulls(&self, path: &Path) -> io::Result<()> {
        let path = Self::hulls_path(path);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let (build, hulls) = decode(&bytes)?;
        if build != self.build {
            return Err(bad(&format!("hull sidecar is build {build}, colliders {}", self.build)));
        }
        let (missing, of) = self.adopt_hulls(&hulls);
        if missing > 0 {
            eprintln!("warning: {}: {missing} of {of} convex meshes have no cooked hull: stale sidecar? rebake with `task physics:hulls`", path.display());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "hulls_tests.rs"]
mod tests;
