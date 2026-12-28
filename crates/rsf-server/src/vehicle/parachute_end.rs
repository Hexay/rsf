//! A parachute's end: its rider gets off, the canopy drops as a `ParachuteUnpacked`, the vehicle is killed.

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;
use rsf_physics::{Vec3, v3};

use super::parachute::{is, prefab_f32};
use crate::combat::{damage, health_port, hurt_call, max_health::max_health};
use crate::deployable::ctx;
use crate::entity::bounds::{self, StoredRotation};
use crate::entity::kill::kill_mode;
use crate::entity::{hierarchy_port, spawn};
use crate::math::unity::transform::{Local, world_position, world_rotation};
use crate::truth::Prefabs;

/// `DetachedSpawnPoint`'s local position (local rotation identity; rsf-assets-scan --prefab).
const DETACHED_SPAWN_POINT: Vec3 = v3(0.0, 8.59, 0.0);

/// port: Parachute.PlayerDismounted — after `BaseVehicle.PlayerDismounted`.
/// TODO(exact): nothing sets `collisionDeath` (no flight), so the landing's `Hurt`, `ParachuteLandScreenBounce` and
/// the heavy landing gesture are missing; `BypassRepack`'s packed item.
#[crate::probe::hit]
pub fn player_dismounted(world: &mut World, v: Entity) {
    if is(world, v) {
        process_death(world, v);
    }
}

/// port: Parachute.ProcessDeath
#[crate::probe::hit]
fn process_death(world: &mut World, v: Entity) {
    let left = health_port::health_fraction(world, v) - prefab_f32(world, v, "ConditionLossPerUse").unwrap_or(0.0);
    let usable = left > 0.0;
    if usable && !crate::conn::convars::flag(world, "parachute.bypassrepack", false) {
        spawn_unpacked(world, v, left);
    }
    kill_mode(world, v, if usable { DestroyMode::NONE } else { DestroyMode::GIB });
}

/// TODO(exact): its Rigidbody (the parachute's `linearVelocity`, the fall) is not simulated.
fn spawn_unpacked(world: &mut World, v: Entity, left: f32) {
    let path = ctx::prefab(world, v).and_then(|p| p.io.as_ref()?.get("DetachedParachute")?.as_str().map(str::to_owned));
    let Some(prefab) = path.and_then(|p| world.resource::<Prefabs>().id_of(&p)) else { return };
    let (position, rotation) = bounds::world_frame(world, v);
    let chain = [
        Local { position, rotation, scale: Vec3::ONE },
        Local { position: DETACHED_SPAWN_POINT, rotation: rsf_physics::Quat::IDENTITY, scale: Vec3::ONE },
    ];
    let (at, facing) = (world_position(&chain), StoredRotation::new(world_rotation(&chain)));
    let scale = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(e) = spawn::create_prefab_with(world, None, prefab, at.into(), facing.euler, scale, facing) else { return };
    let skin = hierarchy_port::skin_id(world, v);
    hierarchy_port::on_skin_changed(world, e, 0, skin);
    spawn::finish_entity(world, e);
    let amount = max_health(world, e) * (1.0 - left);
    hurt_call::hurt_amount(world, e, amount, damage::GENERIC, None, false);
}
