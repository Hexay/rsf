//! `SmokeGrenade` (a `TimedExplosive`): its fuse lights the smoke (On, Open) for `smokeDuration`,
//! then `FinishUp` kills it. Water (`WaterFactor`, the `CheckForWater` repeat) is not modelled.

use bevy_ecs::prelude::*;

use super::Timer;
use crate::base::flags::{ON, OPEN};
use crate::entity::invoke::{self, Invoke};
use crate::math::Vec3;

/// `smokeDuration` when the spawner set one (`BradleyAPC.DropSmokeGrenade`); else the prefab's.
#[derive(Component, Debug, Clone, Copy)]
pub struct SmokeDuration(pub f32);

pub fn is_smoke_grenade(world: &World, e: Entity) -> bool {
    super::is(world, e, "SmokeGrenade")
}

/// `CreateEntity(path, position)`, `smokeDuration = duration`, `Spawn`.
pub fn spawn(world: &mut World, path: &str, pos: Vec3, duration: f32) -> Option<Entity> {
    super::spawn_with(world, path, pos, |world, e| {
        world.entity_mut(e).insert(SmokeDuration(duration));
    })
}

/// port: SmokeGrenade.Explode — not yet lit: `Invoke(FinishUp, smokeDuration)`, On and Open.
#[crate::probe::hit]
pub fn explode(world: &mut World, e: Entity) {
    if crate::base::flags::has(world, e, ON) {
        return;
    }
    let duration = world.get::<SmokeDuration>(e).map(|d| d.0).or_else(|| super::raw_field(world, e, "smokeDuration").and_then(|v| v.as_f64()).map(|v| v as f32));
    invoke::schedule(world, e, Invoke::Event(Timer::FinishUp), duration.unwrap_or(45.0));
    crate::weapons::explosive::set_flag(world, e, ON, true);
    crate::weapons::explosive::set_flag(world, e, OPEN, true);
    crate::entity::network::send_network_update_immediate(world, e);
}
