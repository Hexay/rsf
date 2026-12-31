//! Constraint ids given in place of the scene's own (`cpp/given_ids.cpp`): the server's `ConstraintPool` holds
//! vanilla's, whose order is the solve order.

use std::ffi::c_void;

use crate::World;
use crate::vehicle::Vehicle;

unsafe extern "C" {
    fn rsfpx_vehicle_set_constraint_ids(v: *mut c_void, ids: *const u32);
    fn rsfpx_vehicle_pass(w: *mut c_void, vehicle_body: u32, id: u32);
    fn rsfpx_row_new(w: *mut c_void, body: u32, other: u32, id: u32) -> *mut c_void;
    fn rsfpx_row_free(r: *mut c_void);
}

/// One constraint of one row between a body and another or the world; drop it before a body of it leaves the scene.
pub struct Row(*mut c_void);

impl Drop for Row {
    fn drop(&mut self) {
        unsafe { rsfpx_row_free(self.0) }
    }
}

impl Vehicle {
    /// One id per block of four wheels. The vehicle must then be dropped before its body leaves the scene.
    pub fn set_constraint_ids(&mut self, ids: &[u32]) {
        assert_eq!(ids.len(), self.n.div_ceil(4), "one id per block");
        unsafe { rsfpx_vehicle_set_constraint_ids(self.raw, ids.as_ptr()) }
    }
}

impl World {
    /// The rays of the vehicle on `vehicle_body` pass through body `id`'s shapes, as through its own.
    pub fn vehicle_pass(&mut self, vehicle_body: u32, id: u32) {
        unsafe { rsfpx_vehicle_pass(self.0, vehicle_body, id) }
    }

    /// `other` None: the world.
    pub fn row(&mut self, body: u32, other: Option<u32>, id: u32) -> Option<Row> {
        let r = unsafe { rsfpx_row_new(self.0, body, other.unwrap_or(u32::MAX), id) };
        (!r.is_null()).then_some(Row(r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::Wheel;
    use crate::{Body, SceneCfg, Shape};

    fn car(w: &mut World, i: usize, id: u32) -> (u32, Vehicle) {
        let x = 40.0 * i as f32;
        let k = 1.0 + 0.137 * i as f32;
        w.add_static([x, -0.5, 0.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 10.0, 0.5, 10.0)]).expect("ground");
        let body = Body { mass: 1234.567 * k, inertia: [811.3 * k, 1033.7, 402.9 * k], body_flags: 0, ..Body::kinematic() };
        let car = w.add_dynamic([x, 0.8, 0.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 0.9, 0.2, 2.0)], &body).expect("car");
        let wheel = |x: f32, z: f32| Wheel {
            radius: 0.4, width: 0.1, mass: 20.0, moi: 1.6, damping: 0.25, spring: 3e4, damper: 4e3, max_compression: 0.3,
            max_droop: 0.1, sprung_mass: 308.6, centre: [x, -0.35, z], susp_dir: [0.0, -1.0, 0.0], susp_app: [x, -0.35, z],
            tire_app: [x, -0.35, z], layer_mask: u32::MAX,
        };
        let mut v = w.vehicle(car, &[wheel(-0.83, 1.51), wheel(0.79, 1.47), wheel(-0.81, -1.49), wheel(0.77, -1.53)], 0, 0).expect("vehicle");
        v.set_constraint_ids(&[id]);
        (car, v)
    }

    /// Velocities (bits) of the cars with `ids` after one solve; `lane`: a one-row constraint's id and its body's speed.
    fn solve(ids: &[u32], lane: Option<(u32, f32)>) -> Vec<[u32; 6]> {
        solve_joined(ids, lane, &[])
    }

    /// `joints`: rows between two of the cars, or one and the world, with their ids.
    fn solve_joined(ids: &[u32], lane: Option<(u32, f32)>, joints: &[(usize, Option<usize>, u32)]) -> Vec<[u32; 6]> {
        let mut w = World::new(&SceneCfg::default()).expect("scene");
        let mut cars: Vec<_> = ids.iter().enumerate().map(|(i, &id)| car(&mut w, i, id)).collect();
        let row = lane.map(|(id, speed)| {
            let b = w.add_dynamic([0.0, 500.0, 0.0, 0.0, 0.0, 0.0, 1.0], &[], &Body { body_flags: 0, ..Body::kinematic() }).expect("body");
            w.set_velocity(b, [speed, -speed, 0.3 * speed], [0.0, speed, 0.0]);
            w.row(b, None, id).expect("row")
        });
        let rows: Vec<Row> = joints.iter().map(|&(a, b, id)| w.row(cars[a].0, b.map(|b| cars[b].0), id).expect("row")).collect();
        for (i, (c, v)) in cars.iter_mut().enumerate() {
            v.controls(&[(0.0, 10000.0, 0.0); 4]);
            // the sticky-tyre rows appear once a wheel has been slow for a second
            for _ in 0..32 {
                let k = 1.0 + 0.137 * i as f32;
                w.set_velocity(*c, [0.0131 * k, -0.0071, 0.0173 * k], [0.0021, 0.0113 * k, -0.0037]);
                let (_, out) = w.vehicle_step(v, 0.0625, [0.0, -9.81, 0.0], None);
                assert!(out.iter().all(|o| o.in_air == 0), "on the ground");
            }
        }
        w.step(0.0625);
        let got = cars.iter().map(|(c, _)| { let s = w.state(*c); [s.v[0], s.v[1], s.v[2], s.w[0], s.w[1], s.w[2]].map(f32::to_bits) }).collect();
        drop((row, rows, cars));
        got
    }

    /// A body's second constraint is solved a partition after its first, as are the wheels of both bodies of a joint: a
    /// crane's second block of wheels shares a block with the sidecar bikes' (research/vehicles/wheelcollider.md).
    #[test]
    fn a_second_constraint_shares_a_block_with_jointed_cars() {
        let _one = crate::one_world();
        let crane = |hinges: &[(usize, Option<usize>, u32)]| solve_joined(&[9, 1, 2, 3, 4], None, &[&[(0, None, 10)], hinges].concat())[0];
        let bikes = crane(&[(1, Some(2), 5), (3, Some(4), 6)]);
        assert_ne!(bikes, crane(&[(1, None, 5), (3, None, 6)]), "a row to the world leaves the second car in the first partition");
        assert_ne!(bikes, crane(&[]), "alone in its partition");
    }

    #[test]
    fn a_lane_beside_a_car_counts_by_its_presence_only() {
        let _one = crate::one_world();
        let alone = solve(&[0, 1, 2], None);
        let still = solve(&[0, 1, 2], Some((3, 0.0)));
        assert_ne!(alone, still, "three constraints are solved one by one, four as a block");
        assert_eq!(still, solve(&[0, 1, 2], Some((3, 7.3))), "its values reach no other lane");
        assert_eq!(still, solve(&[1, 2, 3], Some((0, -2.9))), "nor does its place in the block");
    }

    #[test]
    fn the_highest_ids_share_the_block() {
        let _one = crate::one_world();
        let (block, single) = (solve(&[0, 1, 2, 3], None), solve(&[0, 1, 2], None));
        assert_ne!(block[..3], single[..], "a block rounds differently");
        let last = solve(&[1, 2, 3, 4, 0], None);
        assert_eq!(last[..4], block[..]);
        let first_out = solve(&[0, 1, 2, 3, 4], None);
        assert_eq!(first_out[1..4], block[1..]);
        assert_eq!(first_out[0], single[0], "the lowest id is left over");
    }

    /// `ids`' cars and a last one with id `last`, solved once together; the last one then leaves the scene (`gone`) or loses its
    /// vehicle and sleeps. The others after the next solve.
    fn solve_after_the_last_stops(ids: &[u32], last: u32, gone: bool) -> Vec<[u32; 6]> {
        let mut w = World::new(&SceneCfg::default()).expect("scene");
        let mut cars: Vec<_> = ids.iter().chain([&last]).enumerate().map(|(i, &id)| car(&mut w, i, id)).collect();
        let slow = |w: &mut World, cars: &mut [(u32, Vehicle)], times: u32| {
            for (i, (c, v)) in cars.iter_mut().enumerate() {
                v.controls(&[(0.0, 10000.0, 0.0); 4]);
                for _ in 0..times {
                    let k = 1.0 + 0.137 * i as f32;
                    w.set_velocity(*c, [0.0131 * k, -0.0071, 0.0173 * k], [0.0021, 0.0113 * k, -0.0037]);
                    w.vehicle_step(v, 0.0625, [0.0, -9.81, 0.0], None);
                }
            }
        };
        slow(&mut w, &mut cars, 32);
        w.step(0.0625);
        let (body, mut veh) = cars.pop().expect("the last");
        let veh = if gone {
            drop(veh);
            w.remove_dynamic(body);
            None
        } else {
            veh.free_state();
            w.sleep(body);
            Some(veh)
        };
        slow(&mut w, &mut cars, 1);
        w.step(0.0625);
        let got = cars.iter().map(|(c, _)| { let s = w.state(*c); [s.v[0], s.v[1], s.v[2], s.w[0], s.w[1], s.w[2]].map(f32::to_bits) }).collect();
        drop((veh, cars));
        got
    }

    /// The solver still holds a body in the step after its `Sleep`: a constraint without rows left on it takes a lane.
    #[test]
    fn a_vehicle_freed_as_its_body_falls_asleep_leaves_its_block_at_once() {
        let _one = crate::one_world();
        for ids in [&[0, 1, 2, 3][..], &[0, 1, 2]] {
            assert_eq!(solve_after_the_last_stops(ids, 4, false), solve_after_the_last_stops(ids, 4, true), "{ids:?}");
        }
    }

    #[test]
    fn a_vehicle_made_again_has_its_constraint_back_under_its_id() {
        let _one = crate::one_world();
        let mut w = World::new(&SceneCfg::default()).expect("scene");
        let (a, mut va) = car(&mut w, 0, 48);
        va.free_state();
        assert_eq!(w.constraints().len(), 0);
        va.renew();
        va.set_constraint_ids(&[9]);
        assert_eq!(w.constraints().iter().map(|c| c.id).collect::<Vec<_>>(), [9]);
        drop(va);
        w.remove_dynamic(a);
        w.step(0.0625);
        assert_eq!(w.constraints().len(), 0);
    }

    #[test]
    fn a_freed_vehicle_leaves_the_scenes_own_pool_whole() {
        let _one = crate::one_world();
        let mut w = World::new(&SceneCfg::default()).expect("scene");
        let (a, va) = car(&mut w, 0, 48);
        let (_b, vb) = car(&mut w, 1, 7);
        let mut ids: Vec<u32> = w.constraints().iter().map(|c| c.id).collect();
        ids.sort_unstable();
        assert_eq!(ids, [7, 48]);
        drop(va);
        w.remove_dynamic(a);
        w.step(0.0625);
        assert_eq!(w.constraint_pool(8).free, [0]);
        drop(vb);
        w.step(0.0625);
        assert_eq!(w.constraint_pool(8), crate::ids::Pool { current: 1, free: vec![0], pending: 0 });
    }
}
