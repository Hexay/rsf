//! `convexhulls.json` (tools/truth ConvexHullDump): vanilla's cooked hull per convex MeshCollider mesh name on a
//! modular car (Gu::ConvexHullData words, f32 bits), and the reference cars `rsf-physx convex-cook` checks the mass
//! port against.

use std::collections::HashMap;

use serde_json::Value;

use crate::Error;

/// One cooked hull, raw words as PhysX 4.1.2 holds them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConvexHull {
    /// mAABB: CenterExtents (centre xyz, extents xyz).
    pub aabb: [u32; 6],
    pub com: [u32; 3],
    /// mNbEdges (bit 15: GRB data).
    pub nb_edges: u16,
    /// mInternal: radius, extents xyz.
    pub internal: [u32; 4],
    /// xyz per hull vertex.
    pub vertices: Vec<[u32; 3]>,
    /// HullPolygonData: plane xyzw, then `vref8 | nbVerts << 16 | minIndex << 24`.
    pub polygons: Vec<[u32; 5]>,
    /// vertexData8: each polygon's hull-vertex indices from its vref8.
    pub index: Vec<u8>,
    /// getMassInformation: unit-density mass, inertia (columns), centre of mass.
    pub mass_info: [u32; 13],
}

impl ConvexHull {
    /// The tools/tap PxShapes.Record words of a kind-4 shape after its mesh scale (word 17 on): centre/extents,
    /// mass information, vertex count, vertices.
    pub fn record_tail(&self) -> Vec<u32> {
        record_tail(&self.aabb, &self.mass_info, self.vertices.as_flattened())
    }
}

/// [`ConvexHull::record_tail`] of loose words (`vertices`: xyz per hull vertex).
pub fn record_tail(aabb: &[u32], mass_info: &[u32], vertices: &[u32]) -> Vec<u32> {
    [aabb, mass_info, &[(vertices.len() / 3) as u32], vertices].concat()
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default, PartialEq)]
pub struct ConvexHulls {
    by_mesh: HashMap<String, ConvexHull>,
}

impl ConvexHulls {
    /// The hull cooked from the mesh named `mesh` (MeshCollider.sharedMesh.name, carbodies.json `mesh`).
    pub fn get(&self, mesh: &str) -> Option<&ConvexHull> {
        self.by_mesh.get(mesh)
    }

    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("convexhulls: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let mut out = ConvexHulls::default();
        for (name, h) in v["hulls"].as_object().ok_or_else(|| bad("no hulls"))? {
            let words = |k: &str| -> Result<Vec<u32>, Error> {
                h[k].as_array()
                    .ok_or_else(|| bad(&format!("{name}: no {k}")))?
                    .iter()
                    .map(|w| w.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).ok_or_else(|| Error::from(bad(&format!("{name}: {k} word")))))
                    .collect()
            };
            let arr = |w: Vec<u32>, k: &str| bad(&format!("{name}: {k} has {} words", w.len()));
            let polygons = h["polygons"]
                .as_array()
                .ok_or_else(|| bad(&format!("{name}: no polygons")))?
                .iter()
                .map(|p| {
                    let w: Vec<u32> = p.as_array().into_iter().flatten().filter_map(|x| x.as_str().and_then(|s| u32::from_str_radix(s, 16).ok())).collect();
                    <[u32; 5]>::try_from(w).map_err(|w| arr(w, "polygon"))
                })
                .collect::<Result<_, _>>()?;
            let vertices = words("vertices")?;
            if vertices.len() % 3 != 0 {
                return Err(arr(vertices, "vertices").into());
            }
            out.by_mesh.insert(
                name.clone(),
                ConvexHull {
                    aabb: words("aabb")?.try_into().map_err(|w| arr(w, "aabb"))?,
                    com: words("com")?.try_into().map_err(|w| arr(w, "com"))?,
                    nb_edges: h["nbEdges"].as_u64().unwrap_or(0) as u16,
                    internal: words("internal")?.try_into().map_err(|w| arr(w, "internal"))?,
                    vertices: vertices.chunks(3).map(|c| [c[0], c[1], c[2]]).collect(),
                    polygons,
                    index: h["index"].as_array().into_iter().flatten().filter_map(|b| b.as_u64().map(|b| b as u8)).collect(),
                    mass_info: words("massInfo")?.try_into().map_err(|w| arr(w, "massInfo"))?,
                },
            );
        }
        Ok(out)
    }
}
