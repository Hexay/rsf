//! `Snowmobile.VehicleFixedUpdate` on a snowmobile the PhysX scene simulates (item_physics/physx/cars, `rsf.physx.rides`).

use bevy_ecs::prelude::*;
use rsf_physics::v3;
use rsf_unity::arr;
use rsf_vehicle::Vehicle;
use rsf_vehicle::engine::{EngineState, state};
use rsf_vehicle::flags::RESERVED8;
use rsf_vehicle::snowmobile::{self, Airborne, SnowTune};
use rsf_vehicle::terrain::Terrain;

use super::car_px::Inputs;
use super::engine::env::WorldEnv;
use crate::item_physics::physx::cars;

const GROUND_MASK: i32 = 1_218_511_105;
/// PxForceMode eFORCE
const FORCE: u32 = 0;

/// What `carPhysics.FixedUpdate` asks a snowmobile alone.
#[derive(Debug, Clone)]
pub struct SnowIcar {
    pub max_drive_force: f32,
    pub health_fraction: f32,
    pub terrain: Terrain,
    /// The `InSlowMode` its `GetModifiedDrag` left, once asked.
    pub slow: Option<bool>,
}

pub fn fixed_update(env: &mut WorldEnv, v: &mut Vehicle) {
    rsf_vehicle::ride::fixed_update_head(env, v);
    super::car_px::fixed_update(env, v);
    rsf_vehicle::ride::fixed_update_tail(env, v);
    let grounded = v.car.physics.as_ref().is_some_and(rsf_vehicle::car_physics_update::is_grounded);
    if !grounded && let Some(tune) = super::car_px::fields(env.world, env.e).and_then(|f| f.snow) {
        level_out(env.world, env.e, &tune);
    }
}

fn level_out(world: &mut World, e: Entity, tune: &SnowTune) {
    let (pos, q) = crate::entity::bounds::world_frame(world, e);
    let Some(hit) = crate::physics::game_port::trace_realm(world, pos, v3(0.0, -1.0, 0.0), 0.0, 10.0, GROUND_MASK, None) else { return };
    let Some(st) = cars::state(world, e) else { return };
    let body = Airborne {
        ground_normal: arr::arr(hit.normal),
        right: arr::arr(q.rotate(v3(1.0, 0.0, 0.0))),
        up: arr::arr(q.rotate(v3(0.0, 1.0, 0.0))),
        angular_velocity: st.w,
    };
    if let Some(torque) = snowmobile::air_torque(tune, &body) {
        cars::with_car(world, e, |px, c| px.add_force_torque(c.id, [0.0; 3], torque, FORCE));
    }
}

/// Snowmobile's ICar; `GetSteerSpeedMod` false, `GetSteerMaxMult` 1.
pub(super) fn inputs(env: &mut WorldEnv, v: &Vehicle, tune: &SnowTune) -> Inputs {
    let health_fraction = crate::combat::health_port::health_fraction(env.world, env.e);
    let (b, max_drive_force) = (&v.car.body, snowmobile::max_drive_force(tune, health_fraction));
    Inputs {
        has_driver: rsf_vehicle::env::has_driver(env, v.id),
        is_on: state(v) == EngineState::On,
        throttle: rsf_vehicle::ride::throttle_input(v),
        brake: v.ride.brake,
        steer: v.ride.steer,
        max_drive_force,
        max_forward_speed: snowmobile::max_forward_speed(tune, health_fraction, b.mass),
        surface: rsf_vehicle::ground_parts::on_surface(Some(&v.terrain)),
        since_last_push: super::push::since_last_push(env.world, env.e),
        mass: b.mass,
        center_of_mass: [b.cmass.p.x, b.cmass.p.y, b.cmass.p.z],
        snow: Some(SnowIcar { max_drive_force, health_fraction, terrain: v.terrain.clone(), slow: None }),
        ..Inputs::default()
    }
}

/// What `GetModifiedDrag` left, into the model; `InSlowMode`'s flag on a change.
pub(super) fn store_drag(env: &mut WorldEnv, v: &mut Vehicle, snow: SnowIcar) {
    let Some(slow) = snow.slow else { return };
    v.terrain = snow.terrain;
    if (v.flags & RESERVED8 != 0) != slow {
        let (set, clear) = if slow { (RESERVED8, 0) } else { (0, RESERVED8) };
        rsf_vehicle::env::Env::set_flags(env, v, set, clear);
    }
}
