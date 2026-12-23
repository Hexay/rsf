//! `ConfettiCannon`: `Blast` (an RPC, heat or an igniter) lights the fuse, `TriggerBlast` fires and
//! hurts the cannon, `ClearBusy` ends the cooldown.

use bevy_ecs::prelude::*;

use super::{Timer, timer};
use crate::base::flags::{self, BUSY, ON_FIRE};
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::flags_port::{FlagsUpdateMode, start_set_flags};
use crate::entity::rpc_server::RpcError;
use crate::math::unity::transform::{local, world_position, world_rotation};
use crate::truth::firework::ConfettiFields;

fn fields(world: &World, e: Entity) -> Option<ConfettiFields> {
    ctx::prefab(world, e)?.fields.base.confetti.clone()
}

/// The guarded RPC (IsVisible(3)).
pub fn rpc_blast(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    blast(world, rpc.target);
    Ok(())
}

/// port: ConfettiCannon.Blast
#[crate::probe::hit]
fn blast(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e).filter(|_| !flags::has(world, e, BUSY)) else { return };
    let scope = start_set_flags(world, e, FlagsUpdateMode::SendNetworkUpdate);
    scope.set(world, BUSY, true, false);
    scope.set(world, ON_FIRE, true, false);
    scope.dispose(world);
    ctx::invoke(world, e, timer(Timer::TriggerBlast), f.initial_blast_delay);
    ctx::invoke(world, e, timer(Timer::ClearBusy), f.initial_blast_delay + f.blast_cooldown);
}

/// port: ConfettiCannon.TriggerBlast
#[crate::probe::hit]
pub fn trigger_blast(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    if let (Some(fx), Some((at, forward))) = (&f.confetti_prefab, spawn_point(world, e)) {
        crate::combat::effects::run_at(world, fx, at, forward, 0);
    }
    flags::set(world, e, ON_FIRE, false);
    crate::combat::hurt_call::hurt_amount(world, e, f.damage_per_blast, damage::GENERIC, None, false);
}

/// `ConfettiPrefabSpawnPoint`'s world position and forward.
fn spawn_point(world: &World, e: Entity) -> Option<(rsf_physics::Vec3, rsf_physics::Vec3)> {
    let id = world.get::<crate::entity::Networkable>(e)?.prefab_id;
    let point = world.resource::<crate::truth::Prefabs>().field_poses.get(id, "ConfettiPrefabSpawnPoint")?;
    let mut chain = crate::vehicle::ballista::pose::entity_chain(world, e).to_vec();
    chain.push(local(point.position, point.rotation));
    Some((world_position(&chain), world_rotation(&chain).rotate(rsf_physics::v3(0.0, 0.0, 1.0))))
}

/// port: ConfettiCannon.ClearBusy
#[crate::probe::hit]
pub fn clear_busy(world: &mut World, e: Entity) {
    flags::set(world, e, BUSY, false);
}

/// port: ConfettiCannon.PostServerLoad
#[crate::probe::hit]
fn cannon_post_server_load(world: &mut World, e: Entity) {
    clear_busy(world, e);
}

pub fn post_server_load(world: &mut World, e: Entity) {
    if ctx::is(world, e, "ConfettiCannon") {
        cannon_post_server_load(world, e);
    }
}

/// port: ConfettiCannon.Ignite — `CanIgnite` (not busy) is `Blast`'s own check.
#[crate::probe::hit]
pub fn ignite(world: &mut World, e: Entity) {
    blast(world, e);
}

/// port: ConfettiCannon.OnAttacked — after the damage, heat lights it.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &HitInfo) {
    if world.get_entity(e).is_ok() && fields(world, e).is_some() && info.damage_types.has(damage::HEAT) {
        blast(world, e);
    }
}
