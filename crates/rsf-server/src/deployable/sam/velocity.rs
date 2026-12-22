//! BaseEntity's velocity family (server side) as SamSite reads it: its targets' `GetWorldVelocity`,
//! its own `GetInheritedProjectileVelocity`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use crate::deployable::ctx;

/// `GetLocalVelocityServer`: a vehicle's pinned track (`BaseVehicle`'s), an MLRS rocket's
/// `serverProjectile.CurrentVelocity`, a cargo ship's `currentVelocity`, a CH47's rigidbody's; zero for the rest (BaseEntity's).
fn local_velocity_server(world: &World, e: Entity) -> Vec3 {
    if let Some(s) = world.get::<crate::events::cargo::CargoShip>(e) {
        return s.velocity;
    }
    if let Some(h) = world.get::<crate::events::ch47::Ch47>(e) {
        return h.vel;
    }
    if ctx::is(world, e, "MLRSRocket") {
        return world.get::<crate::weapons::flight::Body>(e).map_or(Vec3::ZERO, |b| b.velocity);
    }
    if world.get::<crate::vehicle::track::Track>(e).is_some() {
        return crate::vehicle::base_vehicle::local_velocity_server(world, e);
    }
    Vec3::ZERO
}

/// port: BaseEntity.GetLocalVelocity
#[crate::probe::hit]
pub fn local_velocity(world: &World, e: Entity) -> Vec3 {
    local_velocity_server(world, e)
}

/// port: BaseEntity.GetAngularVelocity — `GetAngularVelocityServer`: a cargo ship's
/// `Quaternion.Euler(0, currentTurnSpeed, 0)`, else BaseEntity's identity.
/// TODO(exact): the BaseVehicle/HotAirBalloon overrides read rigidbody state ours lacks (gap (a)).
#[crate::probe::hit]
pub fn angular_velocity(world: &World, e: Entity) -> rsf_physics::Quat {
    match world.get::<crate::events::cargo::CargoShip>(e) {
        Some(s) => crate::math::unity::euler(rsf_physics::v3(0.0, s.turn_speed, 0.0)),
        None => rsf_physics::Quat::IDENTITY,
    }
}

/// `baseEntity.GetAngularVelocity() * transform.localPosition - transform.localPosition` of `e` under `p`.
fn spin_offset(world: &World, p: Entity, e: Entity) -> Vec3 {
    let (local, _, _) = crate::entity::bounds::local_frame(world, e);
    crate::math::unity::rotate(angular_velocity(world, p), local) - local
}

/// port: BaseEntity.GetWorldVelocity
#[crate::probe::hit]
pub fn world_velocity(world: &World, e: Entity) -> Vec3 {
    world_velocity_at(world, e, 8)
}

fn world_velocity_at(world: &World, e: Entity, depth: u8) -> Vec3 {
    let Some(p) = crate::children::parent_of(world, e).filter(|_| depth > 0) else { return local_velocity(world, e) };
    let (_, rot) = crate::entity::bounds::world_frame(world, p);
    world_velocity_at(world, p, depth - 1) + spin_offset(world, p, e) + crate::math::unity::rotate(rot, local_velocity(world, e))
}

/// port: BaseEntity.GetParentVelocity
#[crate::probe::hit]
pub fn parent_velocity(world: &World, e: Entity) -> Vec3 {
    let Some(p) = crate::children::parent_of(world, e) else { return Vec3::ZERO };
    world_velocity(world, p) + spin_offset(world, p, e)
}

/// `InheritedVelocityScale` / `InheritedVelocityDirection` of a parent: CargoShip 1, TrainCar 0.5,
/// PlayerHelicopter 1 along the shot only; BaseEntity's 0 / true otherwise.
fn inherited(world: &World, p: Entity) -> (f32, bool) {
    if ctx::is(world, p, "CargoShip") {
        (1.0, true)
    } else if ctx::is(world, p, "TrainCar") {
        (0.5, true)
    } else if ctx::is(world, p, "PlayerHelicopter") {
        (1.0, false)
    } else {
        (0.0, true)
    }
}

/// port: BaseEntity.GetInheritedProjectileVelocity
#[crate::probe::hit]
pub fn inherited_projectile_velocity(world: &World, e: Entity, direction: Vec3) -> Vec3 {
    let Some(p) = crate::children::parent_of(world, e) else { return Vec3::ZERO };
    let (scale, along_parent) = inherited(world, p);
    let v = parent_velocity(world, e) * scale;
    if along_parent {
        return v;
    }
    direction * crate::math::unity::dot_v(v, direction).max(0.0)
}
