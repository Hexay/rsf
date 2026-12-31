//! The end of `ModularCar.VehicleFixedUpdate` on a car the PhysX scene simulates: the centre of mass sinks while it drives.

use rsf_vehicle::Vehicle;

use super::car_body_live::com_multiplier;
use super::engine::env::WorldEnv;
use crate::item_physics::physx::cars;

/// `if (IsMoving())`: a changed `GetCOMMultiplier()` re-assigns `rigidBody.centerOfMass`.
/// TODO(exact): the CheckOBB past 15 m/s before it, which puts a car stuck in something back (`rsf_vehicle::car_tick`).
pub fn refresh(env: &mut WorldEnv, v: &mut Vehicle) {
    if v.flags & crate::base::flags::RESERVED7 != 0 || cars::state(env.world, env.e).is_none() {
        return;
    }
    let grounded = v.car.physics.as_ref().is_some_and(rsf_vehicle::car_physics_update::is_grounded);
    let m = com_multiplier(grounded && v.flags & crate::base::flags::ON != 0);
    if m == v.car.prev_com_multiplier {
        return;
    }
    let (c, had) = (v.car.real_local_com, v.car.body.unity_com);
    match v.car.body.unity_set_center_of_mass(rsf_physics::v3(c[0] * m[0], c[1] * m[1], c[2] * m[2])) {
        // Gotcha: the setter ignores an equal value (a parked car's first step); a store alone already moves the body
        Ok(()) if v.car.body.unity_com == had => {}
        Ok(()) => cars::store_mass(env.world, env.e, &v.car.body, true),
        Err(why) => return tracing::debug!("car centre of mass: {why}"),
    }
    v.car.prev_com_multiplier = m;
}
