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
    fn rsfpx_constraints(w: *mut c_void, out: *mut u32, cap: u32) -> u32;
    fn rsfpx_constraint_pool(w: *mut c_void, out: *mut u32, cap: u32) -> u32;
    fn rsfpx_constraint_layout(w: *mut c_void, out: *mut i64) -> u32;
}

/// A scene constraint (vehicle block, joint): its Dy::Constraint::index, the solve-order key
/// (research/vehicles/wheelcollider.md § Solve order), and its bodies' RigidSim IDs (None: static or world).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstraintId {
    pub id: u32,
    pub bodies: [Option<u32>; 2],
}

fn pool_of(buf: &[u32], n: usize) -> Pool {
    Pool { current: buf[0], pending: buf[2], free: buf[3..n].iter().copied().take(buf[1] as usize).collect() }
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

    /// The next body added takes an ID from the top of the range under `UNFORCED_BASE` that no live body holds: the
    /// pool the other actors draw from never sees it. Only for a body without shapes: PhysX reads the ID for shape
    /// pairs and queries alone. Call `rigid_base` after the add, so that an ID left over by a failed one is dropped.
    pub fn reserve_rigid_id(&mut self) {
        let mut id = UNFORCED_BASE - 1;
        while !self.force_rigid_id(id) {
            id -= 1;
        }
    }

    /// The pool, with at most `top` free IDs.
    pub fn rigid_pool(&self, top: usize) -> Pool {
        let mut buf = vec![0u32; top + 3];
        let n = unsafe { rsfpx_rigid_pool(self.0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        pool_of(&buf, n)
    }

    /// Every scene constraint, in Sc::Scene's hash-set order.
    pub fn constraints(&self) -> Vec<ConstraintId> {
        let mut buf = vec![0u32; 3 * 4096];
        let n = unsafe { rsfpx_constraints(self.0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        let body = |r: u32| (r != u32::MAX).then_some(r);
        buf[..n].chunks(3).map(|c| ConstraintId { id: c[0], bodies: [body(c[1]), body(c[2])] }).collect()
    }

    /// The constraint ID pool, with at most `top` free IDs.
    pub fn constraint_pool(&self, top: usize) -> Pool {
        let mut buf = vec![0u32; top + 3];
        let n = unsafe { rsfpx_constraint_pool(self.0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        pool_of(&buf, n)
    }

    /// Constraint field offsets for tools/truth/src/PxIds.cs (order: cpp/constraint_ids.cpp).
    pub fn constraint_layout(&self) -> Vec<i64> {
        let mut out = [0i64; 16];
        let n = unsafe { rsfpx_constraint_layout(self.0, out.as_mut_ptr()) } as usize;
        out[..n].to_vec()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Body, SceneCfg, Shape};

    #[test]
    fn constraint_ids_come_back_lifo() {
        let _one = crate::one_world();
        let (mut w, car, wheels) = vehicle_scene();
        let rid = w.rigid_id(car, false);
        let a = w.vehicle(car, &wheels, 0, 0).expect("vehicle");
        let b = w.vehicle(car, &wheels, 0, 0).expect("vehicle");
        let ids = |w: &World| { let mut v: Vec<u32> = w.constraints().iter().map(|c| c.id).collect(); v.sort(); v };
        assert_eq!(ids(&w), vec![0, 1]);
        assert!(w.constraints().iter().all(|c| c.bodies == [rid, None]));
        assert!(w.constraint_layout()[6] >= 0, "ConstraintSim::mCore found");
        drop(a);
        w.step(1.0 / 16.0);
        assert_eq!(w.constraint_pool(8), Pool { current: 2, free: vec![0], pending: 0 });
        let c = w.vehicle(car, &wheels, 0, 0).expect("vehicle");
        assert_eq!(ids(&w), vec![0, 1], "the freed ID comes back first");
        drop((b, c));
    }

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

    /// Adds and removes over several steps; every actor's ID as it joins, `reserved`: with shapeless bodies among them.
    fn joining_ids(reserved: bool) -> Vec<Option<u32>> {
        let mut w = World::new(&SceneCfg::default()).unwrap();
        w.rigid_base(UNFORCED_BASE);
        let shape = [Shape::new(Shape::BOX, 0.5, 0.5, 0.5)];
        let (mut got, mut live, mut held) = (Vec::new(), Vec::new(), Vec::new());
        for step in 0..6u8 {
            let at = [f32::from(step) * 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0];
            for _ in 0..2 {
                if reserved {
                    w.reserve_rigid_id();
                    let s = w.add_dynamic(at, &[], &Body { body_flags: 0, ..Body::kinematic() }).unwrap();
                    w.rigid_base(UNFORCED_BASE);
                    held.push(s);
                }
                let d = w.add_dynamic(at, &shape, &Body::kinematic()).unwrap();
                live.push(d);
                got.push(w.rigid_id(d, false));
            }
            if reserved {
                let mut ids: Vec<u32> = held.iter().map(|&s| w.rigid_id(s, false).unwrap()).collect();
                assert!(ids.iter().all(|id| *id < UNFORCED_BASE));
                ids.sort_unstable();
                ids.dedup();
                assert_eq!(ids.len(), held.len(), "no two hold one id");
                w.remove_dynamic(held.remove(0));
            }
            if step % 2 == 1 {
                w.remove_dynamic(live.remove(1));
            }
            w.step(1.0 / 16.0);
            w.rigid_base(UNFORCED_BASE);
        }
        got
    }

    #[test]
    fn a_reserved_id_leaves_every_other_actors_id_alone() {
        let _one = crate::one_world();
        let without = joining_ids(false);
        assert_eq!(without.len(), 12);
        assert_eq!(without, joining_ids(true));
    }

    #[test]
    fn a_reserved_id_skips_one_a_recorded_body_holds() {
        let _one = crate::one_world();
        let mut w = World::new(&SceneCfg::default()).unwrap();
        w.rigid_base(UNFORCED_BASE);
        let add = |w: &mut World| w.add_dynamic([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0], &[], &Body::kinematic()).unwrap();
        assert!(w.force_rigid_id(UNFORCED_BASE - 1));
        let recorded = add(&mut w);
        w.reserve_rigid_id();
        let ours = add(&mut w);
        assert_eq!((w.rigid_id(recorded, false), w.rigid_id(ours, false)), (Some(UNFORCED_BASE - 1), Some(UNFORCED_BASE - 2)));
    }
}

/// A scene with one box car and its 4 wheels (no vehicle yet).
fn vehicle_scene() -> (World, u32, [crate::vehicle::Wheel; 4]) {
    let mut w = World::new(&crate::SceneCfg::default()).expect("scene");
    let shape = [crate::Shape::new(crate::Shape::BOX, 1.0, 0.5, 2.0)];
    let body = crate::Body { mass: 100.0, inertia: [50.0; 3], body_flags: 0, ..crate::Body::kinematic() };
    let car = w.add_dynamic([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0], &shape, &body).expect("car");
    let wheel = |x: f32, z: f32| crate::vehicle::Wheel {
        radius: 0.4, width: 0.1, mass: 20.0, moi: 1.6, damping: 0.25, spring: 3e4, damper: 4e3, max_compression: 0.3,
        max_droop: 0.1, sprung_mass: 25.0, centre: [x, -0.5, z], susp_dir: [0.0, -1.0, 0.0], susp_app: [x, -0.5, z],
        tire_app: [x, -0.5, z], layer_mask: u32::MAX,
    };
    (w, car, [wheel(-1.0, 1.5), wheel(1.0, 1.5), wheel(-1.0, -1.5), wheel(1.0, -1.5)])
}

/// `constraint_layout` from a throwaway scene with one vehicle (its constraint finds ConstraintSim::mCore).
pub fn constraint_layout() -> Vec<i64> {
    let (mut w, car, wheels) = vehicle_scene();
    let veh = w.vehicle(car, &wheels, 0, 0).expect("vehicle");
    let l = w.constraint_layout();
    drop(veh);
    l
}

/// `ids_layout` from a throwaway scene (one static box, one kinematic box).
pub fn layout() -> Vec<i64> {
    let mut w = World::new(&crate::SceneCfg::default()).expect("scene");
    let shape = [crate::Shape::new(crate::Shape::BOX, 0.5, 0.5, 0.5)];
    let s = w.add_static([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0], &shape).expect("static");
    let d = w.add_dynamic([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0], &shape, &crate::Body::kinematic()).expect("dynamic");
    w.ids_layout(d, s)
}
