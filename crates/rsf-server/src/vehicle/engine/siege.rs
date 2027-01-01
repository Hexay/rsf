//! Catapult, ballista and siege tower with `rsf.physx 1`: `BaseSiegeWeapon`'s Rigidbody and CarPhysics. Their engine
//! controller never starts (`MeetsEngineRequirements` is false); without PhysX they have no [`Engine`].
//! TODO(exact): the forces on the body from DoPullAction, FireRecoil and SiegeTower.UprightIfRaise, and OnTowAttach's
//! EnablePhysics with `carSettings.canSleep = false`.

use bevy_ecs::prelude::*;
use rsf_vehicle::{Kind, Vehicle};

use super::Engine;
use super::env::WorldEnv;
use crate::truth::PrefabInfo;
use crate::vehicle::car_px::{Inputs, RamForce};

/// `Invoke(base.EnablePhysics, 1f)`
const ENABLE_PHYSICS_DELAY: f32 = 1.0;

pub(super) fn kind(info: &PrefabInfo) -> Option<Kind> {
    [("Catapult", Kind::Catapult), ("Ballista", Kind::Ballista), ("SiegeTower", Kind::SiegeTower)].into_iter().find(|(class, _)| info.is(class)).map(|(_, k)| k)
}

/// port: Ballista.ServerInit's and SiegeTower.ServerInit's `DisablePhysics()`, `Invoke(EnablePhysics, 1f)`, after
/// BaseSiegeWeapon.ServerInit's Rigidbody and `CarPhysics`.
#[crate::probe::hit]
pub(super) fn server_init(world: &mut World, e: Entity, id: u64, kind: Kind) {
    if !world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.physx) {
        return;
    }
    let terrain = rsf_vehicle::terrain::Terrain::new(super::vanilla_time_zero(world), 0.0);
    world.entity_mut(e).insert(Engine(Vehicle { id, kind, terrain, ..Default::default() }));
    crate::vehicle::car_body_live::create(world, e);
    #[cfg(feature = "physx")]
    if kind == Kind::Catapult {
        crate::vehicle::catapult::on_body::arm_moved(world, e);
    }
    if kind != Kind::Catapult {
        crate::vehicle::modular_car::lift_hold::disable_physics(world, e);
        crate::vehicle::car_body_live::stand_at_transform(world, e);
        crate::entity::invoke_lockstep::invoke(world, e, crate::entity::invoke::Invoke::EnableSiegePhysics, ENABLE_PHYSICS_DELAY);
    }
}

/// port: BaseSiegeWeapon.VehicleFixedUpdate
#[crate::probe::hit]
pub(super) fn fixed_update(env: &mut WorldEnv, v: &mut Vehicle) {
    rsf_vehicle::base::stationary_scope(env, v, false);
    crate::vehicle::car_px::fixed_update(env, v);
    rsf_vehicle::terrain::fixed_update(env, v);
}

/// BaseSiegeWeapon's ICar: no throttle or steer, `GetMaxDriveForce` = 100.
pub(in crate::vehicle) fn inputs(env: &mut WorldEnv, v: &Vehicle) -> Inputs {
    const MAX_DRIVE_FORCE: f32 = 100.0;
    let b = &v.car.body;
    Inputs {
        has_driver: rsf_vehicle::env::has_driver(env, v.id),
        brake: brake_input(v),
        max_drive_force: MAX_DRIVE_FORCE,
        max_forward_speed: MAX_DRIVE_FORCE / b.mass * 2.0,
        surface: rsf_vehicle::ground_parts::on_surface(Some(&v.terrain)),
        since_last_push: crate::vehicle::push::since_last_push(env.world, env.e),
        mass: b.mass,
        center_of_mass: [b.cmass.p.x, b.cmass.p.y, b.cmass.p.z],
        ram: Some(RamForce { max: MAX_DRIVE_FORCE, health_fraction: crate::combat::health_port::health_fraction(env.world, env.e) }),
        ..Inputs::default()
    }
}

/// BaseSiegeWeapon.GetBrakeInput: `IsTowing` is Reserved14.
pub(super) fn brake_input(v: &Vehicle) -> f32 {
    if v.flags & rsf_vehicle::flags::RESERVED14 == 0 { 1.0 } else { 0.0 }
}

/// `carSettings.canSleep`: off while towed.
#[cfg(feature = "physx")]
pub(in crate::vehicle) fn towed(v: &Vehicle) -> bool {
    v.kind.is_siege() && v.flags & rsf_vehicle::flags::RESERVED14 != 0
}

/// `carSettings.disableHandbrakes`: set while pulled (Reserved12) or towed (Reserved14).
pub(in crate::vehicle) fn handbrakes_disabled(v: &Vehicle) -> bool {
    v.kind.is_siege() && v.flags & (rsf_vehicle::flags::RESERVED12 | rsf_vehicle::flags::RESERVED14) != 0
}
