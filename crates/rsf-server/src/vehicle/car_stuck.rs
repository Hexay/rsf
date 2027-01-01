//! `ModularCar.VehicleFixedUpdate`'s way out of something solid: a fast car whose chassis overlaps the world goes back
//! to where it last stood free, at rest.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, QueryFilter, Vec3, quat, v3};
use rsf_vehicle::Vehicle;

use super::car_body_live::data;
use super::conditionals::body_data::BodyShape;
use super::engine::env::WorldEnv;
use crate::item_physics::physx::{actor_pose, cars};
use crate::physics::Physics;

/// Default, Deployed, World, Construction, Terrain and Tree.
const SOLID: i32 = 1_084_293_377;
/// `mainChassisCollider` (truth fieldposes.json).
const CHASSIS: &str = "ServerOnly/WorldColliders/Main";

/// port: ModularCar.VehicleFixedUpdate — `lastPosWasBad`, `lastGoodPos`, `lastGoodRot`; `speed`: `GetSpeed()` before
/// `carPhysics.FixedUpdate`, none for a car the scene doesn't hold.
#[crate::probe::hit]
pub fn put_back(env: &mut WorldEnv, v: &mut Vehicle, speed: Option<f32>) {
    let (Some(speed), Some(st)) = (speed, cars::state(env.world, env.e)) else { return };
    let (p, q) = (v3(st.p[0], st.p[1], st.p[2]), quat(st.q[0], st.q[1], st.q[2], st.q[3]));
    v.car.last_pos_was_bad = (v.car.last_pos_was_bad || speed.abs() > 15.0) && chassis_blocked(env.world, env.e, p, q);
    if !v.car.last_pos_was_bad {
        v.car.last_good = (st.p, st.q);
        return;
    }
    let (p, q) = v.car.last_good;
    cars::with_car(env.world, env.e, |px, c| {
        px.set_body_pose(c.id, [p[0], p[1], p[2], q[0], q[1], q[2], q[3]], true);
        px.set_velocity(c.id, [0.0; 3], [0.0; 3]);
    });
    (v.car.body.lin_vel, v.car.body.ang_vel) = (Vec3::ZERO, Vec3::ZERO);
    if let Some(pose) = actor_pose::write(env.world, env.e, v3(p[0], p[1], p[2]), quat(q[0], q[1], q[2], q[3])) {
        cars::with_car(env.world, env.e, |_, c| c.pose = pose);
    }
}

/// `GamePhysics.CheckOBB(new OBB(mainChassisCollider.transform, collisionCheckBounds), SOLID, Ignore)`; the collider's
/// GameObjects all stand at the root's origin, unscaled.
fn chassis_blocked(world: &World, e: Entity, p: Vec3, q: Quat) -> bool {
    let (Some((_, prefab, _)), Some(phys)) = (data(world, e), world.get_resource::<Physics>()) else { return false };
    let Some(&BodyShape::Box { center, size }) = prefab.colliders.iter().find(|c| c.path == CHASSIS).map(|c| &c.shape) else { return false };
    let at = p + rsf_unity::unity::rotate(q, center);
    let half = v3((size.x - 0.5) * 0.5, 0.05 * 0.5, (size.z - 0.5) * 0.5);
    let mask = phys.game().handle_ignore_collision(at, SOLID);
    phys.world.check_box(at, half, q, &QueryFilter::mask(mask))
}
