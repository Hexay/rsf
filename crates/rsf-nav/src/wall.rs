//! The navmesh's nearest wall (`RecastWrapper.FindDistanceToWall`).

use crate::NavMesh;
use crate::ffi::V3;

impl NavMesh {
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.FindDistanceToWall
    /// `hit.position`: the nearest point of a wall within `max_radius` of `center`; `start_ref` 0 searches the poly.
    pub fn distance_to_wall(&self, start_ref: &mut u64, center: [f32; 3], max_radius: f32, npc_doors: bool) -> Option<[f32; 3]> {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.Nav.RustNavmesh.FindDistanceToWall");
        if !self.is_built() {
            return None;
        }
        let c = V3::from(center);
        let (mut distance, mut at, mut normal) = (0.0f32, V3::default(), V3::default());
        // SAFETY: the handle is live; pointers to locals.
        let ok = unsafe { (self.native.api.wall)(*self.handle(), start_ref, &c, max_radius, &mut distance, &mut at, &mut normal, npc_doors.into()) };
        (ok != 0).then(|| at.into())
    }
}
