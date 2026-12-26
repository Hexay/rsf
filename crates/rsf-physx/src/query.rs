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
    fn rsfpx_check_sphere(w: *mut c_void, center: *const f32, radius: f32) -> i32;
    fn rsfpx_overlap_boxes(first: *const f32, second: *const f32) -> i32;
    fn rsfpx_check_box(w: *mut c_void, query: *const f32) -> i32;
}

/// Half extents, position, rotation xyzw.
pub type BoxAt = [f32; 10];

/// `PxGeometryQuery::overlap` of two boxes; a scene query passes its own box as `first`.
pub fn overlap_boxes(first: &BoxAt, second: &BoxAt) -> bool {
    unsafe { rsfpx_overlap_boxes(first.as_ptr(), second.as_ptr()) != 0 }
}

impl World {
    /// `Physics.CheckBox`.
    pub fn check_box(&self, query: &BoxAt) -> bool {
        unsafe { rsfpx_check_box(self.0, query.as_ptr()) != 0 }
    }

    /// `Physics.CheckSphere`.
    pub fn check_sphere(&self, center: [f32; 3], radius: f32) -> bool {
        unsafe { rsfpx_check_sphere(self.0, center.as_ptr(), radius) != 0 }
    }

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

unsafe extern "C" {
    fn rsfpx_static_info(w: *mut c_void, id: u32, out: *mut f32) -> i32;
}

impl World {
    /// Static `id`'s first shape (`static_info.cpp`): global pose (p, q xyzw), the cooked triangle
    /// mesh's local bounds (min, max; empty otherwise), world bounds at inflation 1 (min, max), that mesh's scale
    /// (0 otherwise).
    pub fn static_info(&self, id: u32) -> Option<[f32; 22]> {
        let mut o = [0f32; 22];
        (unsafe { rsfpx_static_info(self.0, id, o.as_mut_ptr()) } != 0).then_some(o)
    }
}
