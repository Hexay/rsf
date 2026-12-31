//! Touches found on a reporting body's shapes, statics included (`cpp/events.cpp`): what Unity
//! turns into `OnCollisionEnter` on a script that hears its collisions. Also its lock flags.

use std::ffi::c_void;

use super::World;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Raw {
    a: i32,
    b: i32,
    sa: u32,
    sb: u32,
    p: [f32; 3],
    n: [f32; 3],
    impulse: [f32; 3],
    velocity: [f32; 3],
    layers: [u32; 2],
}

unsafe extern "C" {
    fn rsfpx_reports(w: *mut c_void, out: *mut Raw, cap: u32) -> u32;
    fn rsfpx_set_reports(w: *mut c_void, id: u32);
    fn rsfpx_set_lock_flags(w: *mut c_void, id: u32, flags: u32);
    fn rsfpx_partners(w: *mut c_void, id: u32, out: *mut i32, cap: u32) -> u32;
}

/// An actor of a report: a dynamic's index, or a static's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    Dynamic(u32),
    Static(u32),
    /// Released since the report.
    Gone,
}

impl Actor {
    fn of(id: i32) -> Actor {
        match id {
            i if i >= 0 => Actor::Dynamic(i as u32),
            -1_000_000 => Actor::Gone,
            i => Actor::Static((-i - 1) as u32),
        }
    }
}

/// One shape pair that began touching: each actor with its shape's index in it, the pair's first
/// contact point and its normal, which points from `b`'s shape to `a`'s.
#[derive(Debug, Clone, Copy)]
pub struct Report {
    pub a: (Actor, u32),
    pub b: (Actor, u32),
    pub point: [f32; 3],
    pub normal: [f32; 3],
    /// port: Collision.impulse — the pair's point impulses, summed in point order.
    pub impulse: [f32; 3],
    /// port: Collision.relativeVelocity — `b`'s linear velocity less `a`'s, before the solver.
    pub relative_velocity: [f32; 3],
    /// Each shape's GameObject layer.
    pub layers: [u32; 2],
}

impl World {
    /// Body `id`'s touches are reported (`reports`). Call before its first step.
    pub fn set_reports(&mut self, id: u32) {
        unsafe { rsfpx_set_reports(self.0, id) }
    }

    /// `PxRigidDynamicLockFlags` bits: linear x, y, z = 1, 2, 4; angular x, y, z = 8, 16, 32.
    pub fn set_lock_flags(&mut self, id: u32, flags: u8) {
        unsafe { rsfpx_set_lock_flags(self.0, id, u32::from(flags)) }
    }

    /// The other actor of each of body `id`'s contact pairs, asleep or not.
    pub fn partners(&self, id: u32) -> Vec<Actor> {
        let mut buf = vec![0i32; 64];
        loop {
            let n = unsafe { rsfpx_partners(self.0, id, buf.as_mut_ptr(), buf.len() as u32) } as usize;
            if n <= buf.len() {
                return buf[..n].iter().map(|&i| Actor::of(i)).collect();
            }
            buf.resize(n, 0);
        }
    }

    /// The reports of the steps since the last call, in PhysX's report order.
    pub fn reports(&mut self) -> Vec<Report> {
        let mut out = Vec::new();
        let mut buf = [Raw::default(); 256];
        loop {
            let n = unsafe { rsfpx_reports(self.0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
            out.extend(buf[..n].iter().map(|r| Report { a: (Actor::of(r.a), r.sa), b: (Actor::of(r.b), r.sb), point: r.p, normal: r.n, impulse: r.impulse, relative_velocity: r.velocity, layers: r.layers }));
            if n < buf.len() {
                return out;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Actor;
    use crate::dropped::{DROPPED_LAYER, scene_cfg};
    use crate::{Body, Shape, World};

    fn cube(half: f32) -> Shape<'static> {
        let mut s = Shape::new(Shape::BOX, half, half, half);
        s.layer = DROPPED_LAYER;
        s
    }

    fn body() -> Body {
        Body { body_flags: 0, compute_mass: 1, linear_damping: 0.0, angular_damping: 0.05, ..Body::kinematic() }
    }

    #[test]
    fn a_reporting_body_landing_on_a_static_is_one_report_with_the_normal_out_of_the_ground() {
        let _one = crate::one_world();
        let mut w = World::new(&scene_cfg([u32::MAX; 32])).unwrap();
        let mut ground = cube(10.0);
        ground.b = 0.5;
        let floor = w.add_static([0.0, -0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[ground]).unwrap();
        // a body that doesn't report lands too
        w.add_dynamic([3.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[cube(0.1)], &body()).unwrap();
        let id = w.add_dynamic([0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[cube(0.1)], &body()).unwrap();
        w.set_reports(id);
        let mut all = Vec::new();
        for _ in 0..32 {
            w.step(0.0625);
            all.extend(w.reports());
        }
        assert_eq!(all.len(), 1, "{all:?}");
        let r = all[0];
        let (me, other, n) = if r.a.0 == Actor::Dynamic(id) { (r.a, r.b, r.normal) } else { (r.b, r.a, r.normal.map(|x| -x)) };
        assert_eq!((me.0, other.0), (Actor::Dynamic(id), Actor::Static(floor)));
        assert!(n[1] > 0.99, "{n:?}");
        assert!(r.point[1].abs() < 0.05, "{r:?}");
        // 0.4 m of fall
        let speed = r.relative_velocity[1].abs();
        assert!((2.0..3.2).contains(&speed), "{r:?}");
    }

    /// Vanilla's minicopter let go 12 m up is told 12.47 m/s, its velocity as the step began (rides-v1).
    #[test]
    fn a_swept_touch_reports_the_speed_the_step_began_with() {
        let _one = crate::one_world();
        let mut w = World::new(&scene_cfg([u32::MAX; 32])).unwrap();
        w.add_static([0.0, -0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[Shape { b: 0.5, ..cube(10.0) }]).unwrap();
        let fast = Body { body_flags: crate::body_flag::ENABLE_CCD, ..body() };
        let id = w.add_dynamic([0.0, 12.0, 0.0, 0.0, 0.0, 0.0, 1.0], &[cube(0.1)], &fast).unwrap();
        w.set_reports(id);
        let first = (0..64).find_map(|_| {
            let before = w.state(id).v;
            w.step(0.0625);
            w.reports().first().map(|r| (before, *r))
        });
        let (before, r) = first.unwrap();
        let sign = if r.a.0 == Actor::Dynamic(id) { -1.0 } else { 1.0 };
        assert!(before[1] < -10.0, "{before:?}");
        assert_eq!(r.relative_velocity.map(|x| x * sign), before, "{r:?}");
    }

    #[test]
    fn locked_rotation_keeps_a_spun_body_from_turning() {
        let _one = crate::one_world();
        let mut w = World::new(&scene_cfg([u32::MAX; 32])).unwrap();
        let spun = Body { ang_vel: [3.0, 2.0, 1.0], ..body() };
        let id = w.add_dynamic([0.0, 5.0, 0.0, 0.0, 0.0, 0.0, 1.0], &[cube(0.1)], &spun).unwrap();
        w.set_lock_flags(id, 8 | 16 | 32);
        w.step(0.0625);
        assert_eq!(w.state(id).q, [0.0, 0.0, 0.0, 1.0]);
    }
}
