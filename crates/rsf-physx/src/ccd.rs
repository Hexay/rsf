//! A body's `Rigidbody.collisionDetectionMode` (`cpp/ccd.cpp`).

use std::ffi::c_void;

use crate::World;

unsafe extern "C" {
    fn rsfpx_body_flags(w: *mut c_void, id: u32) -> u32;
}

impl World {
    /// Body `id`'s PxRigidBodyFlags.
    pub fn body_flags(&self, id: u32) -> u32 {
        unsafe { rsfpx_body_flags(self.0, id) }
    }
}

#[cfg(test)]
mod tests {
    use crate::dropped::scene_cfg;
    use crate::{Body, Shape, World, body_flag::*};

    const AT: [f32; 7] = [0.0, 50.0, 0.0, 0.0, 0.0, 0.0, 1.0];

    fn wall() -> [Shape<'static>; 1] {
        [Shape::new(Shape::BOX, 0.05, 5.0, 5.0)]
    }

    /// A ball of `flags` shot at 200 m/s, 5 m off a 0.1 m wall: whether it ever moves on past it.
    fn passes(w: &mut World, flags: u32, kinematic_first: bool) -> bool {
        let body = Body { body_flags: flags, compute_mass: 1, linear_damping: 0.0, ..Body::kinematic() };
        let ball = w.add_dynamic([-5.0, 50.0, 0.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::SPHERE, 0.1, 0.0, 0.0)], &body).unwrap();
        if kinematic_first {
            w.set_kinematic(ball, true);
            assert_eq!(w.body_flags(ball), KINEMATIC);
            w.set_kinematic(ball, false);
        }
        w.set_velocity(ball, [200.0, 0.0, 0.0], [0.0; 3]);
        w.wake(ball);
        for _ in 0..4 {
            w.step(0.0625);
        }
        w.state(ball).p[0] > 1.0
    }

    fn passes_wall(flags: u32, dynamic_wall: bool, kinematic_first: bool) -> bool {
        let mut w = World::new(&scene_cfg([u32::MAX; 32])).unwrap();
        if dynamic_wall {
            let heavy = Body { body_flags: 0, compute_mass: 1, mass: 1e6, ..Body::kinematic() };
            w.add_dynamic(AT, &wall(), &heavy).unwrap();
        } else {
            w.add_static(AT, &wall()).unwrap();
        }
        passes(&mut w, flags, kinematic_first)
    }

    /// Unity's shader (0x15b68a0): `Continuous` is swept against statics, `ContinuousDynamic` against bodies too.
    #[test]
    fn continuous_sweeps_statics_and_continuous_dynamic_bodies_too() {
        let _one = crate::one_world();
        let continuous = ENABLE_CCD | CCD_STATICS_ONLY;
        assert_eq!([0, continuous, ENABLE_CCD].map(|f| passes_wall(f, false, false)), [true, false, false], "static");
        assert_eq!([0, continuous, ENABLE_CCD].map(|f| passes_wall(f, true, false)), [true, true, false], "body");
    }

    /// BaseVehicle.SetToKinematic / SetToNonKinematic: the mode comes back with the body.
    #[test]
    fn a_body_made_dynamic_again_keeps_its_mode() {
        let _one = crate::one_world();
        assert!(!passes_wall(ENABLE_CCD, false, true));
    }
}
