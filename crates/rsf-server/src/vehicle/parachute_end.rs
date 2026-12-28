//! A parachute's end: its rider gets off, the canopy drops as a `ParachuteUnpacked`, the vehicle is killed.

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;
use rsf_physics::{Vec3, v3};

use rsf_unity::mathf::clamp01;
use rsf_unity::unity::magnitude;

use super::parachute::{Parachute, is, mount_time, prefab_f32};
use super::parachute_flight::remap_val_clamped;
use crate::combat::{damage, health_port, hurt_call, max_health::max_health};
use crate::deployable::ctx;
use crate::entity::bounds::{self, StoredRotation};
use crate::entity::kill::kill_mode;
use crate::entity::{hierarchy_port, spawn};
use crate::math::unity::transform::{Local, world_position, world_rotation};
use crate::truth::Prefabs;

/// `DetachedSpawnPoint`'s local position (local rotation identity; rsf-assets-scan --prefab).
const DETACHED_SPAWN_POINT: Vec3 = v3(0.0, 8.59, 0.0);

pub const DELAYED_DISMOUNT: &str = "Parachute.DelayedDismount";

/// port: Parachute.DelayedDismount
/// TODO(exact): without a PhysX scene `collisionWorldNormal` is unknown, so a chute with no free dismount point isn't
/// moved off what it hit.
#[crate::probe::hit]
pub fn delayed_dismount(world: &mut World, v: Entity) {
    let Some(p) = world.get::<Parachute>(v) else { return };
    let (hit, travelled) = (p.collision, p.distance_travelled);
    let seat = super::seats_of(world, v).first().copied();
    if let Some(hit) = hit
        && travelled > 0.0
        && !has_dismount(world, seat)
        && let Some(n) = hit.normal
    {
        let (at, q) = bounds::world_frame(world, v);
        crate::item_physics::pose_write::write(world, v, at + n * 0.35, q);
    }
    if let Some(seat) = seat {
        super::dismount::dismount_all_players(world, seat);
    }
}

fn has_dismount(world: &mut World, seat: Option<Entity>) -> bool {
    let Some(seat) = seat else { return false };
    let Some(rider) = super::mount::mounted_on(world, seat) else { return false };
    super::dismount_pos::get_dismount_position(world, seat, rider).is_some()
}

/// The landing's fall damage; `None`: none.
/// TODO(exact): without a PhysX scene `collision.impulse` is unknown, so a landing later than `HurtDeployTime` hurts
/// nobody.
fn landing_damage(world: &World, v: Entity) -> Option<f32> {
    let hit = world.get::<Parachute>(v)?.collision?;
    let (since, deploy) = (mount_time(world, v), prefab_f32(world, v, "HurtDeployTime")?);
    if since < deploy {
        let left = (1.0 - f64::from(clamp01(since / deploy))) as f32;
        return Some(prefab_f32(world, v, "HurtAmount")? * left);
    }
    let force = magnitude(hit.impulse?);
    (force > 50.0).then(|| remap_val_clamped(force, 50.0, 400.0, 5.0, 50.0))
}

/// port: Parachute.PlayerDismounted — after `BaseVehicle.PlayerDismounted`.
/// TODO(exact): `BypassRepack`'s packed item; with `parachute.landinganimations` (off by default) `ParachuteLandScreenBounce`
/// and the heavy landing gesture.
#[crate::probe::hit]
pub fn player_dismounted(world: &mut World, v: Entity, player: Entity) {
    if !is(world, v) {
        return;
    }
    if let Some(amount) = landing_damage(world, v) {
        hurt_call::hurt_amount(world, player, amount, damage::FALL, None, true);
    }
    process_death(world, v);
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

/// The canopy's own fall from the chute's `linearVelocity`: a PhysX body, else a sphere as a dropped bag's.
fn launch_canopy(world: &mut World, e: Entity, v: Vec3) {
    #[cfg(feature = "physx")]
    if crate::item_physics::physx::boat::launch_canopy(world, e, v) {
        return;
    }
    let Some(prefab) = ctx::prefab(world, e) else { return };
    let (id, drag) = (prefab.id, prefab.components.root_body().and_then(|b| b.drag));
    let sphere = world.get_resource::<crate::physics::Physics>().and_then(|p| crate::item_physics::world_model::sphere_of(&p.library, id));
    let (Some((radius, offset)), Some(drag)) = (sphere, drag) else { return };
    let shape = crate::item_physics::Shape { radius, offset, drag };
    crate::item_physics::settle(world, e, (v, Vec3::ZERO), shape, crate::item_physics::net_position::RATE);
}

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
    if world.get_entity(e).is_ok() {
        launch_canopy(world, e, super::parachute_step::linear_velocity(world, v));
    }
}
