//! PhysX's RigidSim ID pool (`cpp/ids.cpp`; docs/archive/physx/physx-stage11.md). A dynamic pair's body
//! order follows these IDs (higher first), and vanilla's come from its whole actor history, so a
//! body can be given vanilla's recorded ID instead.

use std::ffi::c_void;

use crate::World;

unsafe extern "C" {
    fn rsfpx_rigid_id(w: *mut c_void, id: u32, stat: u32) -> u32;
    fn rsfpx_rigid_pool(w: *mut c_void, out: *mut u32, cap: u32) -> u32;
    fn rsfpx_force_rigid_id(w: *mut c_void, id: u32) -> u32;
    fn rsfpx_rigid_base(w: *mut c_void, base: u32);
    fn rsfpx_ids_layout(w: *mut c_void, id: u32, sid: u32, out: *mut i64) -> u32;
}

/// The pool: next fresh ID, the free list (top = next reused first) and the pending count
/// (released this step, reusable after the next).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    pub current: u32,
    pub free: Vec<u32>,
    pub pending: u32,
}

impl World {
    /// RigidSim ID of dynamic `id` (or static `id` with `stat`); None when removed.
    pub fn rigid_id(&self, id: u32, stat: bool) -> Option<u32> {
        let r = unsafe { rsfpx_rigid_id(self.0, id, stat as u32) };
        (r != u32::MAX).then_some(r)
    }

    /// The pool, with at most `top` free IDs.
    pub fn rigid_pool(&self, top: usize) -> Pool {
        let mut buf = vec![0u32; top + 3];
        let n = unsafe { rsfpx_rigid_pool(self.0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        let free_len = buf[1] as usize;
        Pool { current: buf[0], pending: buf[2], free: buf[3..n].to_vec().into_iter().take(free_len).collect() }
    }

    /// The next added actor gets RigidSim ID `id`; false when a live dynamic holds it.
    pub fn force_rigid_id(&mut self, id: u32) -> bool {
        unsafe { rsfpx_force_rigid_id(self.0, id) != 0 }
    }

    /// Unforced actors draw IDs from `base` up, so forced (vanilla's) IDs below it stay unique.
    pub fn rigid_base(&mut self, base: u32) {
        unsafe { rsfpx_rigid_base(self.0, base) }
    }

    /// Field offsets for tools/truth/src/PxIds.cs (order: cpp/ids.cpp `rsfpx_ids_layout`).
    pub fn ids_layout(&self, dynamic: u32, stat: u32) -> Vec<i64> {
        let mut out = [0i64; 32];
        let n = unsafe { rsfpx_ids_layout(self.0, dynamic, stat, out.as_mut_ptr()) } as usize;
        out[..n].to_vec()
    }
}

/// Where unforced actors' IDs start once a scene forces vanilla's (`World::rigid_base`).
pub const UNFORCED_BASE: u32 = 1 << 24;

/// With `setup.vanilla_ids`, the next body added to a case's scene takes vanilla's ID for body
/// `i` (0 = the case's own, i = extra i), if the oracle recorded one.
pub fn force_vanilla(world: &mut World, case: &crate::oracle::Case, i: usize, setup: &crate::replay::Setup) {
    let Some(&(_, id)) = case.rigid_ids.iter().find(|(b, _)| *b == i).filter(|_| setup.vanilla_ids) else { return };
    if !world.force_rigid_id(id) {
        println!("  body {i}: vanilla's RigidSim ID {id} is held by another of ours");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Body, SceneCfg, Shape};

    #[test]
    fn forced_ids_stay_apart_from_unforced() {
        let _one = crate::one_world();
        let mut w = World::new(&SceneCfg::default()).unwrap();
        w.rigid_base(UNFORCED_BASE);
        let shape = [Shape::new(Shape::BOX, 0.5, 0.5, 0.5)];
        let s = w.add_static([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0], &shape).unwrap();
        assert_eq!(w.rigid_id(s, true), Some(UNFORCED_BASE));
        assert!(w.force_rigid_id(42466));
        let a = w.add_dynamic([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0], &shape, &Body::kinematic()).unwrap();
        assert_eq!(w.rigid_id(a, false), Some(42466));
        assert!(!w.force_rigid_id(42466), "a live body holds it");
        w.remove_dynamic(a);
        w.step(1.0 / 16.0);
        w.rigid_base(UNFORCED_BASE);
        assert!(w.rigid_pool(8).free.iter().all(|&id| id >= UNFORCED_BASE));
        let b = w.add_dynamic([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0], &shape, &Body::kinematic()).unwrap();
        assert_eq!(w.rigid_id(b, false), Some(UNFORCED_BASE + 1));
    }
}

/// `ids_layout` from a throwaway scene (one static box, one kinematic box).
pub fn layout() -> Vec<i64> {
    let mut w = World::new(&crate::SceneCfg::default()).expect("scene");
    let shape = [crate::Shape::new(crate::Shape::BOX, 0.5, 0.5, 0.5)];
    let s = w.add_static([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0], &shape).expect("static");
    let d = w.add_dynamic([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0], &shape, &crate::Body::kinematic()).expect("dynamic");
    w.ids_layout(d, s)
}
