//! What `Kayak` does to its Rigidbody beyond a boat's Buoyancy: the paddlers' strokes, the drag its riders set and
//! `Buoyancy.LowPriorityCheck`.

use bevy_ecs::prelude::*;
use rsf_physics::rigid::force_at_position;
use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::arr::{V3, add, arr, lerp, magnitude, normalized, rotate, scale, sub, vec3};
use rsf_unity::unity::transform::{Local, store, transform_point};

use super::{PhysxBody, Scene};
use crate::truth::Prefabs;

/// `PxForceMode`
const IMPULSE: u32 = 1;
/// TODO(exact): `server.lowprioritybuoyancyrange`, at its default.
const LOW_PRIORITY_RANGE: f32 = 30.0;

fn body(world: &World, e: Entity) -> Option<u32> {
    match world.get::<PhysxBody>(e) {
        Some(&PhysxBody::Live { id, .. }) => Some(id),
        _ => None,
    }
}

fn axes(q: Quat) -> impl Fn(V3) -> V3 {
    let q = store(q);
    move |v| rotate([q.x, q.y, q.z, q.w], v)
}

/// `Kayak.DriverInput`'s impulse at the paddle point and its kick to the spin; `dir` as `OnPaddled` sends it (0 left,
/// 1 right, 2 left back, 3 right back).
pub fn stroke(world: &mut World, e: Entity, seat: usize, dir: i32, mounted: i32) {
    let Some(id) = body(world, e) else { return };
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(fields) = world.resource::<Prefabs>().get(prefab).and_then(|p| p.fields.vehicle.as_ref()) else { return };
    let (Some(paddle), Some(pos)) = (fields.boat.map(|b| b.paddle), fields.mount_points.get(seat).map(|m| m.pos)) else { return };
    let Some(frame) = super::boat_forces::frame(world, id) else { return };
    let (left, back) = (dir % 2 == 0, dir >= 2);
    let axis = axes(frame.q);
    let forward = axis([0.0, 0.0, 1.0]);
    let force = if mounted >= 2 { paddle.forward * paddle.shared } else { paddle.forward };
    let side = if left { pos[0] - 1.0 } else { pos[0] + 1.0 };
    let hull = Local { position: frame.p, rotation: store(frame.q), scale: Vec3::ONE };
    let at = transform_point(&[hull], v3(side, pos[1] - 0.2, pos[2]));
    let push = force_at_position(&frame, vec3(scale(if back { scale(forward, -1.0) } else { forward }, force)), at);
    let up = axis([0.0, 1.0, 0.0]);
    let kick = scale(if left { scale(up, -1.0) } else { up }, paddle.rotate);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    if let Some(f) = push {
        s.world.add_force_torque(id, arr(f.force), arr(f.torque), IMPULSE);
    }
    let st = s.world.state(id);
    s.world.set_velocity(id, st.v, add(st.w, kick));
}

/// A forward stroke turns the kayak's way 40 % towards its bow.
pub fn steer(world: &mut World, e: Entity) {
    let Some(id) = body(world, e) else { return };
    let Some(frame) = super::boat_forces::frame(world, id) else { return };
    let forward = axes(frame.q)([0.0, 0.0, 1.0]);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let st = s.world.state(id);
    s.world.set_velocity(id, lerp(st.v, scale(forward, magnitude(st.v)), 0.4), st.w);
}

/// `rigidBody.linearDamping = fixedDragUpdate.Get()`
pub fn set_drag(world: &mut World, e: Entity, drag: f32) {
    let Some(id) = body(world, e) else { return };
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Some(angular) = s.buoyancy.get(&e).map(|b| b.damping.1) else { return };
    super::buoyancy_defs::set_damping(&mut s, e, id, drag, angular);
}

/// `buoyancy.BuoyancyPriority == Low`, or no body to update.
pub fn skips_boat_update(world: &World, e: Entity) -> bool {
    body(world, e).is_none() || world.get_non_send::<Scene>().is_none_or(|s| s.low_priority.contains(&e))
}

/// port: Buoyancy.LowPriorityCheck — Low without a player within 30 m: levelled as it goes Low, stopped at each change.
#[crate::probe::hit]
pub fn low_priority_check(world: &mut World, e: Entity, force_high: bool) {
    // TODO(exact): the first check, 0 s after ServerInit, finds the body not yet in the scene and is lost
    let Some(id) = body(world, e) else { return };
    let Some(pos) = world.get::<crate::entity::Transform>(e).map(|t| t.position) else { return };
    let low = !force_high && !crate::entity::close_connections::has_close_connections(world, pos, LOW_PRIORITY_RANGE);
    let Some(frame) = super::boat_forces::frame(world, id) else { return };
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    if low == s.low_priority.contains(&e) {
        return;
    }
    if low {
        let hull = Local { position: frame.p, rotation: store(frame.q), scale: Vec3::ONE };
        let mut ahead = transform_point(&[hull], v3(0.0, 0.0, 2.0));
        ahead.y = frame.p.y;
        let q = rsf_unity::rot::look_rotation(vec3(normalized(sub(arr(ahead), arr(frame.p)))), Vec3::UP);
        s.world.set_body_pose(id, [frame.p.x, frame.p.y, frame.p.z, q.x, q.y, q.z, q.w], true);
        s.low_priority.insert(e);
    } else {
        s.low_priority.remove(&e);
    }
    s.world.set_velocity(id, [0.0; 3], [0.0; 3]);
    let asleep = s.world.state(id).sleeping == 1;
    world.entity_mut(e).insert(PhysxBody::Live { id, asleep });
}
