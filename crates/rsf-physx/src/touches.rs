//! Touch-found pairs of two dynamic bodies (`cpp/events.cpp`): what Unity turns into
//! `OnCollisionEnter` on both.

use std::ffi::c_void;

use super::World;

unsafe extern "C" {
    fn rsfpx_touches(w: *mut c_void, out: *mut u32, cap: u32) -> u32;
}

impl World {
    /// The body pairs (actor 0, actor 1) that began touching in the steps since the last call,
    /// in PhysX's report order.
    pub fn touches(&mut self) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        let mut buf = [0u32; 512];
        loop {
            let n = unsafe { rsfpx_touches(self.0, buf.as_mut_ptr(), (buf.len() / 2) as u32) } as usize;
            out.extend(buf[..2 * n].chunks_exact(2).map(|p| (p[0], p[1])));
            if n < buf.len() / 2 {
                return out;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::dropped::{DROPPED_LAYER, scene_cfg};
    use crate::{Body, Shape, World};

    fn cube(half: f32) -> Shape<'static> {
        let mut s = Shape::new(Shape::BOX, half, half, half);
        s.layer = DROPPED_LAYER;
        s
    }

    #[test]
    fn a_body_landing_on_another_is_one_touch_and_the_ground_none() {
        let _one = crate::one_world();
        let mut w = World::new(&scene_cfg([u32::MAX; 32])).unwrap();
        let mut ground = Shape::new(Shape::BOX, 10.0, 0.5, 10.0);
        ground.layer = DROPPED_LAYER;
        w.add_static([0.0, -0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[ground]).unwrap();
        let body = Body { body_flags: 0, compute_mass: 1, linear_damping: 0.1, angular_damping: 0.1, ..Body::kinematic() };
        let below = w.add_dynamic([0.0, 0.1, 0.0, 0.0, 0.0, 0.0, 1.0], &[cube(0.1)], &body).unwrap();
        let above = w.add_dynamic([0.0, 0.8, 0.0, 0.0, 0.0, 0.0, 1.0], &[cube(0.1)], &body).unwrap();
        let mut all = Vec::new();
        for _ in 0..32 {
            w.step(0.0625);
            all.extend(w.touches());
        }
        assert_eq!(all.len(), 1, "{all:?}");
        let (a, b) = all[0];
        assert!((a, b) == (below, above) || (a, b) == (above, below));
    }
}
