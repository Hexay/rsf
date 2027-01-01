//! `SmokeGrenade` (a `TimedExplosive`): its fuse lights the smoke (On, Open) for `smokeDuration`,
//! then `FinishUp` kills it; half under water (`WaterFactor`), it goes out at once.

use bevy_ecs::prelude::*;

use super::Timer;
use crate::base::flags::{ON, OPEN};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep;
use crate::math::Vec3;

/// `smokeDuration` when the spawner set one (`BradleyAPC.DropSmokeGrenade`); else the prefab's.
#[derive(Component, Debug, Clone, Copy)]
pub struct SmokeDuration(pub f32);

pub fn is_smoke_grenade(world: &World, e: Entity) -> bool {
    super::is(world, e, "SmokeGrenade")
}

/// `smokeDuration`: the spawner's, else the prefab's (45).
pub fn duration(world: &World, e: Entity) -> f32 {
    let prefab = || super::raw_field(world, e, "smokeDuration").and_then(|v| v.as_f64()).map(|v| v as f32);
    world.get::<SmokeDuration>(e).map(|d| d.0).or_else(prefab).unwrap_or(45.0)
}

/// `CreateEntity(path, position)`, `smokeDuration = duration`, `Spawn`.
pub fn spawn(world: &mut World, path: &str, pos: Vec3, duration: f32) -> Option<Entity> {
    super::spawn_with(world, path, pos, |world, e| {
        world.entity_mut(e).insert(SmokeDuration(duration));
    })
}

/// `SmokeGrenade.CheckForWater`'s period (`InvokeRepeating(CheckForWater, 1, 1)`).
pub(super) const WATER_CHECK_PERIOD: f32 = 1.0;

/// port: SmokeGrenade.ServerInit — `InvokeRepeating(CheckForWater, 1, 1)` (the fuse is
/// `TimedExplosive.ServerInit`'s, `weapons::explosive`).
#[crate::probe::port(this = e, vector = server_init_vector)]
pub fn server_init(world: &mut World, e: Entity) {
    if is_smoke_grenade(world, e) {
        invoke_lockstep::invoke(world, e, Invoke::Event(Timer::CheckForWater), WATER_CHECK_PERIOD);
    }
}

/// Over the bench's built grenade: the base chain's `lastBounceTime = Time.time` first.
fn server_init_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::FromProbe;
    let e = Entity::from_probe(&mut crate::vector::Cx::new(world, v), "this")?;
    let now = world.resource::<crate::sim::SimTime>().seconds();
    if let Some(mut b) = world.get_mut::<crate::weapons::flight::Body>(e) {
        b.last_bounce = now;
    }
    server_init(world, e);
    Ok(None)
}

fn wet(world: &World, e: Entity) -> bool {
    crate::vehicle::shore_drift::water_factor(world, e) >= 0.5
}

/// port: SmokeGrenade.CheckForWater; ours' clock re-arms it (the handler repeats it).
#[crate::probe::port(this = e)]
pub fn check_for_water(world: &mut World, e: Entity) {
    if wet(world, e) {
        finish_up(world, e);
    }
    if world.get_entity(e).is_ok() && !world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        crate::entity::invoke::schedule(world, e, Invoke::Event(Timer::CheckForWater), WATER_CHECK_PERIOD);
    }
}

/// port: SmokeGrenade.FinishUp — `Kill` once (`killing`: a killed entity is gone in ours).
#[crate::probe::port(this = e)]
pub fn finish_up(world: &mut World, e: Entity) {
    crate::entity::kill::kill(world, e);
}

/// port: SmokeGrenade.Explode — under water: FinishUp; not yet lit: `Invoke(FinishUp,
/// smokeDuration)`, On and Open.
#[crate::probe::port(this = e)]
pub fn explode(world: &mut World, e: Entity) {
    if wet(world, e) {
        return finish_up(world, e);
    }
    if crate::weapons::explosive::has_flag(world, e, ON) {
        return;
    }
    invoke_lockstep::invoke(world, e, Invoke::Event(Timer::SmokeFinishUp), duration(world, e));
    crate::weapons::explosive::set_flag(world, e, ON, true);
    crate::weapons::explosive::set_flag(world, e, OPEN, true);
    crate::entity::network::send_network_update_immediate(world, e);
}

// set only by FinishUp, which kills it: a live grenade's is false
crate::probe::inventory::submit! {
    crate::watch::Field { path: "killing", read: |w, e| is_smoke_grenade(w, e).then_some(crate::probe::V::Bool(false)), set: None }
}
