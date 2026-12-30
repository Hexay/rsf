//! `item_physics::pose_sync`: whether a body moved off the origin keeps its spot until its first fixed step.

use super::harness::Harness;
use crate::item_physics::{FIXED_DT, PhysicsClock, pose_sync};
use crate::math::Vec3;

const AT: Vec3 = Vec3::new(10.0, 5.0, 10.0);

/// The body's height after a frame per entry of `steps` (whether the frame has a fixed step), moved by an invoke of
/// the frame before them, or (`rpc`) by a message of the first.
fn height(steps: &[bool]) -> f32 {
    let mut h = Harness::new();
    h.advance(crate::sim::frame_period(h.sim.world()));
    let w = h.sim.world_mut();
    let Some(prefab) = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/weapons/rock/rock.entity.prefab") else { panic!("synthetic truth has the rock") };
    let e = crate::entity::spawn::create_prefab(w, prefab, AT, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    pose_sync::moved_from_origin(w, e, true);
    for &step in steps {
        let w = h.sim.world_mut();
        let now = crate::determinism::start::time(w);
        w.insert_resource(PhysicsClock(if step { now - FIXED_DT } else { now }));
        h.advance(crate::sim::frame_period(h.sim.world()));
    }
    h.sim.world().get::<crate::entity::Transform>(e).unwrap().position.y
}

#[test]
fn a_fixed_step_in_the_next_frame_takes_the_body_back_to_the_origin() {
    assert_eq!(height(&[true]), 0.0);
}

#[test]
fn a_frame_without_a_fixed_step_syncs_the_move_in_its_server_cycle() {
    assert_eq!(height(&[false, true]), AT.y);
}
