//! `Bike.VehicleFixedUpdate` on a bike the PhysX scene simulates (item_physics/physx/cars): the ride model's halves
//! around `carPhysics.FixedUpdate`, then `AwakeBikePhysicsTick` and the sleep constraint on the actor.

use bevy_ecs::prelude::*;
use rsf_physics::math::physx::{rotate, rotate_inv};
use rsf_physics::{Quat, Vec3};
use rsf_vehicle::Vehicle;
use rsf_vehicle::bike_port::BikeTune;
use rsf_vehicle::bike_stab_port::BikeBodyEnv;
use rsf_vehicle::math::V3;

use super::engine::env::WorldEnv;
use crate::item_physics::physx::{car_door, cars};

/// `RigidbodyConstraints.FreezeRotationZ` as PxRigidDynamicLockFlag `eLOCK_ANGULAR_Z`.
const FREEZE_ROTATION_Z: u8 = 32;

/// Whether the scene simulates `e` as a bike (`cars`, kind Bike).
pub fn simulated(world: &World, e: Entity) -> bool {
    cars::state(world, e).is_some()
}

pub fn fixed_update(env: &mut WorldEnv, v: &mut Vehicle) {
    let Some(tune) = super::car_px::fields(env.world, env.e).and_then(|f| f.bike) else {
        return rsf_vehicle::ride::fixed_update(env, v);
    };
    rsf_vehicle::ride::fixed_update_head(env, v);
    let speed = rsf_vehicle::env::get_speed(env, "GroundVehicle.GetSpeed", v.id);
    super::car_px::fixed_update(env, v);
    rsf_vehicle::ride::fixed_update_tail(env, v);
    let asleep = cars::state(env.world, env.e).is_some_and(|s| s.sleeping == 1);
    if !asleep {
        let grounded = v.car.physics.as_ref().is_some_and(rsf_vehicle::car_physics_update::is_grounded);
        let steer_angle = v.car.physics.as_ref().map_or(0.0, |s| s.steer_angle);
        let mut benv = BikeEnv { world: env.world, e: env.e, body: &mut v.car.body, grounded, steer_angle };
        let dt = crate::item_physics::FIXED_DT;
        rsf_vehicle::bike_stab_port::awake_bike_physics_tick(&mut benv, v.id, &tune, &mut v.ride.stab, v.flags, speed, steer_angle, dt);
    }
    // TODO(exact): None re-assigns `inertiaTensor = customInertiaTensor`: unchanged unless a shape change re-derived it
    let lock = if asleep { FREEZE_ROTATION_Z } else { 0 };
    cars::with_car(env.world, env.e, |px, c| {
        if c.lock != lock {
            px.set_lock_flags(c.id, lock);
            c.lock = lock;
        }
    });
    car_door::follow_state(env.world, env.e);
    rsf_vehicle::hop::end_bunny_hop(env, v);
}

pub fn push_up(world: &mut World, e: Entity, velocity: f32) {
    cars::with_car(world, e, |px, c| {
        let q = px.state(c.id).q;
        let up = rotate(rsf_physics::quat(q[0], q[1], q[2], q[3]), rsf_physics::v3(0.0, velocity, 0.0));
        px.add_force_torque(c.id, arr(up), [0.0; 3], VELOCITY_CHANGE);
    });
}

struct BikeEnv<'w> {
    world: &'w mut World,
    e: Entity,
    body: &'w mut rsf_physics::rigid::body::Body,
    grounded: bool,
    steer_angle: f32,
}

impl BikeEnv<'_> {
    fn state(&self) -> rsf_physx::State {
        cars::state(self.world, self.e).unwrap_or_default()
    }

    fn rotation(&self) -> Quat {
        let q = self.state().q;
        rsf_physics::quat(q[0], q[1], q[2], q[3])
    }
}

fn arr(v: Vec3) -> V3 {
    [v.x, v.y, v.z]
}

fn vec(v: V3) -> Vec3 {
    rsf_physics::v3(v[0], v[1], v[2])
}

/// PxForceMode
const FORCE: u32 = 0;
const VELOCITY_CHANGE: u32 = 2;

impl BikeBodyEnv for BikeEnv<'_> {
    fn local_euler_angles(&mut self, _ent: u64) -> V3 {
        self.world.get::<crate::entity::Transform>(self.e).map_or([0.0; 3], |t| [t.rotation.x, t.rotation.y, t.rotation.z])
    }
    fn add_relative_torque(&mut self, _ent: u64, t: V3, velocity_change: bool) {
        let world_t = arr(rotate(self.rotation(), vec(t)));
        let mode = if velocity_change { VELOCITY_CHANGE } else { FORCE };
        cars::with_car(self.world, self.e, |px, c| px.add_force_torque(c.id, [0.0; 3], world_t, mode));
    }
    fn is_kinematic(&mut self, _ent: u64) -> bool {
        false
    }
    fn grounded(&mut self, _ent: u64) -> bool {
        self.grounded
    }
    fn pd_direction_stab(&mut self, _ent: u64) {
        let st = self.state();
        let mut w = st.w;
        rsf_vehicle::ground_parts::bike_clamp_yaw_rate(&mut w, self.grounded, self.steer_angle);
        cars::with_car(self.world, self.e, |px, c| px.set_velocity(c.id, st.v, w));
    }
    fn sync_sidecar_capsule(&mut self, _ent: u64) {
        super::crane_body::sync_sidecar_capsule(self.world, self.e, self.body);
    }
    // TODO(exact): Unity's mask 1218511105 and QueryTriggerInteraction.Ignore; the scene raycast takes neither
    fn raycast_down_normal(&mut self, _ent: u64) -> Option<V3> {
        let p = self.world.get::<crate::entity::Transform>(self.e)?.position;
        let s = self.world.get_non_send::<crate::item_physics::physx::Scene>()?;
        s.world.raycast([p.x, p.y, p.z], [0.0, -1.0, 0.0], 10.0).map(|h| h.normal)
    }
    fn right(&mut self, _ent: u64) -> V3 {
        arr(rotate(self.rotation(), rsf_physics::v3(1.0, 0.0, 0.0)))
    }
    fn up(&mut self, _ent: u64) -> V3 {
        arr(rotate(self.rotation(), rsf_physics::v3(0.0, 1.0, 0.0)))
    }
    fn angular_velocity(&mut self, _ent: u64) -> V3 {
        self.state().w
    }
    fn inverse_transform_direction(&mut self, _ent: u64, v: V3) -> V3 {
        arr(rotate_inv(self.rotation(), vec(v)))
    }
}

/// A bike's tuning.
pub fn tune(world: &World, e: Entity) -> Option<BikeTune> {
    super::car_px::fields(world, e)?.bike
}
