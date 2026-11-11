//! Scene queries (`cpp/query.cpp`): Unity's `Physics.SphereCast` / `Raycast` closest hit.

use std::ffi::c_void;

use crate::World;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QueryHit {
    pub distance: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub face: u32,
    /// PxHitFlags (eFACE_INDEX 1, ePOSITION 2, eNORMAL 4).
    pub flags: u32,
}

unsafe extern "C" {
    fn rsfpx_sweep_sphere(w: *mut c_void, origin: *const f32, radius: f32, dir: *const f32, max: f32, out: *mut QueryHit) -> i32;
    fn rsfpx_raycast(w: *mut c_void, origin: *const f32, dir: *const f32, max: f32, out: *mut QueryHit) -> i32;
}

impl World {
    /// `PxScene::sweep` of a sphere at `origin` (identity rotation) along unit `dir`.
    pub fn sweep_sphere(&self, origin: [f32; 3], radius: f32, dir: [f32; 3], max: f32) -> Option<QueryHit> {
        let mut h = QueryHit::default();
        let hit = unsafe { rsfpx_sweep_sphere(self.0, origin.as_ptr(), radius, dir.as_ptr(), max, &mut h) };
        (hit != 0).then_some(h)
    }

    pub fn raycast(&self, origin: [f32; 3], dir: [f32; 3], max: f32) -> Option<QueryHit> {
        let mut h = QueryHit::default();
        let hit = unsafe { rsfpx_raycast(self.0, origin.as_ptr(), dir.as_ptr(), max, &mut h) };
        (hit != 0).then_some(h)
    }
}
