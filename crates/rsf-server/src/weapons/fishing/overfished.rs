//! `OverfishedArea`: the 30 minutes of junk a spot gives after enough catches.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_physics::{Vec3, v3};

use super::fishing_mut;
use crate::conn::convars::{flag, float, int};
use crate::deployable::ctx::{now, toast};
use crate::entity::bounds::position;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::invoke;
use crate::entity::invoke_lockstep::kill::DEPLETED_AREA;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetIndex, Networkable};
use crate::math::mathf::floor_to_int;
use crate::math::unity::distance_v;
use crate::sim::SimTime;
use crate::truth::Prefabs;

const PREFAB: &str = "assets/prefabs/tools/fishing rod/overfishedarea.prefab";
const RED_NORMAL: i32 = 1;

fn radius(world: &World) -> f32 {
    float(world, "fishing.overfishedarearadius", 16.0)
}

/// `overfishedAreaDurationMinutes * 60f`
fn duration(world: &World) -> f32 {
    float(world, "fishing.overfishedareadurationminutes", 30.0) * 60.0
}

pub fn disabled(world: &World) -> bool {
    flag(world, "fishing.disableoverfishing", false)
}

pub fn warn(world: &mut World, player: Entity) {
    toast(world, player, RED_NORMAL, "overfished_warning", "This area is overfished, only junk remains.");
}

fn areas(world: &World) -> impl Iterator<Item = Entity> + '_ {
    let prefab = world.resource::<Prefabs>().id_of(PREFAB);
    let of = move |e: Entity| world.get::<Networkable>(e).is_some_and(|n| Some(n.prefab_id) == prefab);
    world.resource::<NetIndex>().0.values().copied().filter(move |&e| of(e))
}

/// port: OverfishedArea.GetOverfishedAreaAtPosition — whether there is one.
#[crate::probe::hit]
pub fn is_overfished(world: &World, at: Vec3) -> bool {
    let radius = radius(world);
    areas(world).any(|e| position(world, e).is_some_and(|p| distance_v(p, at) < radius))
}

/// port: BaseFishingRod.Server_OverfishingCheck
#[crate::probe::hit]
pub fn overfishing_check(world: &mut World, player: Entity, _: Entity, args: &[u8]) -> Result<(), RpcError> {
    let p = NetReader::new(args).vector3().map_err(|_| RpcError::InHandler("Server_OverfishingCheck"))?;
    if !disabled(world) && is_overfished(world, v3(p.x, p.y, p.z)) {
        warn(world, player);
    }
    Ok(())
}

/// port: BaseFishingRod.FishArea — one more catch in its cell, forgotten with time.
#[crate::probe::hit]
pub fn fish_area(world: &mut World, at: Vec3) {
    if disabled(world) || is_overfished(world, at) {
        return;
    }
    let (t, radius, forget) = (now(world), radius(world), duration(world));
    let cell = (floor_to_int(at.x / radius), floor_to_int(at.z / radius));
    let spots = &mut fishing_mut(world).spots;
    let count = match spots.get(&cell) {
        Some(&(_, last)) if t - last >= forget => 1,
        Some(&(n, last)) if t - last >= forget / 2.0 => floor_to_int(n as f32 / 2.0) + 1,
        Some(&(n, _)) => n + 1,
        None => 1,
    };
    spots.insert(cell, (count, t));
    if count >= int(world, "fishing.successesuntiloverfished", 25) {
        spawn(world, at);
        fishing_mut(world).spots.remove(&cell);
    }
}

/// `CreateEntity`, `Spawn` and `DepletedArea.ServerInit`'s `Invoke(KillMe, 60 · DurationMinutes)`.
fn spawn(world: &mut World, at: Vec3) {
    let Some(prefab) = world.resource::<Prefabs>().id_of(PREFAB) else {
        tracing::error!("fishing: no prefab {PREFAB}");
        return;
    };
    let zero = crate::math::Vec3::ZERO;
    let Some(e) = crate::entity::spawn::create_entity(world, prefab, crate::math::Vec3::new(at.x, at.y, at.z), zero) else { return };
    let after = duration(world);
    invoke(world, e, Invoke::Kill(DEPLETED_AREA), after);
}

/// `DepletedArea.KillMe` of the areas a save loaded, as `livestock::overgrazed::expire_loaded`.
pub fn expire_loaded(world: &mut World, loaded: f32) {
    if world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        return;
    }
    let t = *world.resource::<SimTime>();
    let at = loaded + duration(world);
    if !(t.seconds() - t.delta < at && at <= t.seconds()) {
        return;
    }
    let old = |e: &Entity| world.get::<Networkable>(*e).is_some_and(|n| n.creation_frame == 0);
    let mut due: Vec<(u64, Entity)> =
        areas(world).filter(old).map(|e| (crate::deployable::ctx::net_id(world, e), e)).collect();
    due.sort_unstable();
    for (_, e) in due {
        crate::entity::kill::kill(world, e);
    }
}
