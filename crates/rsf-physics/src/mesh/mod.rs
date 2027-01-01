//! Triangle meshes as a `MeshCollider` holds them: mesh-local (unscaled vertex space) vertices,
//! a triangle BVH in that space, and the cooking-time `geomEpsilon`.

mod box_cull;
pub mod bv4;
pub mod bv4_map;
pub mod convex_query;
pub mod cooked;
mod frame;
pub mod hull;
mod overlap;
mod ray_capsule;
mod raycast;
mod raycast_convex;
pub(crate) mod sweep;
pub(crate) mod sweep_scaled;
pub(crate) mod sweep_tri;
mod triangle;

pub use overlap::overlap_sphere;
pub use raycast::{MeshHit, raycast_physx, raycast_physx_sided};
pub use raycast_convex::raycast_convex;
pub use sweep::{sweep_sphere_physx, sweep_sphere_scene};
pub(crate) use triangle::intersect_ray_triangle_enlarged;

use std::sync::OnceLock;

use crate::bvh::Bvh;
use crate::math::{Aabb, Vec3};

#[derive(Debug)]
pub struct TriMesh {
    vertices: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    /// Built on first query: a world loads thousands of meshes and a replay touches few.
    bvh: OnceLock<Bvh>,
    /// PhysX's cooked tree, from the library's `.bv4` sidecar: sweeps visit triangles in its order.
    bv4: OnceLock<bv4::Bv4>,
    /// Where [`Self::bv4`] parses `bv4` from on first use (a mapped sidecar's entry).
    bv4_src: OnceLock<bv4_map::Lazy>,
    cooked_bounds: OnceLock<Aabb>,
    /// Built on the first ray at it as a convex collider.
    hull: OnceLock<Vec<hull::Plane>>,
    cooked: OnceLock<cooked::Cooked>,
    local_bounds: Aabb,
    geom_epsilon: f32,
}

impl TriMesh {
    /// `None` for an empty mesh or one whose indices run past its vertices.
    pub fn new(vertices: Vec<Vec3>, indices: &[u32]) -> Option<TriMesh> {
        let triangles: Vec<[u32; 3]> = indices.as_chunks::<3>().0.to_vec();
        if triangles.is_empty()
            || triangles
                .iter()
                .flatten()
                .any(|&i| i as usize >= vertices.len())
        {
            return None;
        }
        // Cooking's mesh cleaning drops degenerate triangles, then every vertex no triangle uses.
        let kept = triangles.iter().map(|t| t.map(|i| vertices[i as usize])).filter(|[a, b, c]| a != b && b != c && a != c);
        let local_bounds = Aabb::of_points(kept.flatten());
        let geom_epsilon = geom_epsilon(&local_bounds);
        Some(TriMesh {
            vertices,
            triangles,
            bvh: OnceLock::new(),
            bv4: OnceLock::new(),
            bv4_src: OnceLock::new(),
            cooked_bounds: OnceLock::new(),
            hull: OnceLock::new(),
            cooked: OnceLock::new(),
            local_bounds,
            geom_epsilon,
        })
    }

    fn build_bvh(&self) -> Bvh {
        let boxes: Vec<Aabb> = self
            .triangles
            .iter()
            .map(|t| Aabb::of_points(t.iter().map(|&i| self.vertices[i as usize])))
            .collect();
        // The enlarged triangle test accepts up to `geomEpsilon * edge` outside a triangle; the
        // `1e-5` relative term covers the slab test's own rounding.
        let longest = boxes
            .iter()
            .map(|b| b.extent().max_element())
            .fold(0.0f32, f32::max);
        let max_abs = self.geom_epsilon * (2.0f32).powi(22);
        Bvh::build(&boxes, self.geom_epsilon * 2.0 * longest + max_abs * 1e-5 + 1e-6)
    }

    pub fn vertices(&self) -> &[Vec3] {
        &self.vertices
    }

    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    pub fn triangle_indices(&self, i: u32) -> [u32; 3] {
        self.triangles[i as usize]
    }

    pub fn triangle(&self, i: u32) -> [Vec3; 3] {
        self.triangles[i as usize].map(|v| self.vertices[v as usize])
    }

    /// The cooked mesh's local AABB (`TriangleMesh::mAABB`): the vertices of its kept triangles.
    pub fn local_bounds(&self) -> Aabb {
        self.cooked_bounds.get().copied().unwrap_or(self.local_bounds)
    }

    pub(crate) fn bvh(&self) -> &Bvh {
        self.bvh.get_or_init(|| self.build_bvh())
    }

    /// The planes of the vertices' convex hull, facing outwards; none for a flat mesh.
    pub fn hull_planes(&self) -> &[hull::Plane] {
        self.hull.get_or_init(|| hull::planes_of(&self.vertices).0)
    }

    pub fn bv4(&self) -> Option<&bv4::Bv4> {
        match self.bv4_src.get() {
            Some(src) => Some(self.bv4.get_or_init(|| src.parse())),
            None => self.bv4.get(),
        }
    }

    /// False when one is already set. Its vertices (cooking keeps only referenced ones) become
    /// the local bounds.
    pub fn set_bv4(&self, tree: bv4::Bv4) -> bool {
        let bounds = Aabb::of_points(tree.vertices.iter().copied());
        self.bv4_src.get().is_none() && self.bv4.set(tree).is_ok() && self.cooked_bounds.set(bounds).is_ok()
    }

    /// [`Self::set_bv4`] parsed on first use; `bounds` = that tree's vertex bounds.
    pub fn set_bv4_lazy(&self, src: bv4_map::Lazy, bounds: Aabb) -> bool {
        self.bv4.get().is_none() && self.bv4_src.set(src).is_ok() && self.cooked_bounds.set(bounds).is_ok()
    }

    /// PhysX's cooked planes in place of our own, and what its GJK reads; false when a ray already built ours.
    pub fn set_hull(&self, planes: Vec<hull::Plane>, gjk: Option<cooked::Cooked>) -> bool {
        self.hull.set(planes).is_ok() && gjk.is_none_or(|g| self.cooked.set(g).is_ok())
    }

    /// What PhysX's GJK reads of it; `None` without a `.hull` sidecar that holds it.
    pub fn cooked(&self) -> Option<&cooked::Cooked> {
        self.cooked.get()
    }

    pub fn memory_bytes(&self) -> usize {
        self.vertices.capacity() * 12 + self.triangles.capacity() * 12 + self.bvh().memory_bytes()
    }
}

/// `MeshBuilder::computeLocalBounds`: the largest absolute local-bound coordinate times 2^-22,
/// serialised into the cooked mesh and handed to `intersectRayTriangle` as `enlarge`.
fn geom_epsilon(bounds: &Aabb) -> f32 {
    let mut e = 0.0f32;
    for c in [bounds.min, bounds.max] {
        e = e.max(c.x.abs()).max(c.y.abs()).max(c.z.abs());
    }
    e * (2.0f32).powi(-22)
}
