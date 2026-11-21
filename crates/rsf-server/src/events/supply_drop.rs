//! `SupplyDrop` (a `LootContainer`): broadcast globally, it falls under its parachute
//! (Reserved3; `fall`), unlocks when it lands or after 300 s, and lights at night (Reserved1).

use bevy_ecs::prelude::*;

use super::Timer;
use crate::base::flags::{RESERVED1, RESERVED3};
use crate::deployable::ctx as flags;
use crate::entity::groups::set_global_broadcast;
use crate::entity::invoke::{self, Invoke};
use crate::entity::invoke_lockstep;
use crate::entity::Networkable;
use crate::item_physics::net_position;

const NIGHT_LIGHT: i32 = RESERVED1;
const SHOW_PARACHUTE: i32 = RESERVED3;
/// `Invoke(MakeLootable, 300f)`.
const UNLOCK_AFTER: f32 = 300.0;
/// `InvokeRepeating(CheckNightLight, 0f, 30f)`.
pub(super) const NIGHT_LIGHT_PERIOD: f32 = 30.0;
/// `OnCollisionEnter`'s layer mask (Default, Water, Deployed, World, Construction, Terrain,
/// Vehicle Large).
const LAND_MASK: i32 = 0x40A1_0111;

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SupplyDrop {
    /// `isLootable`
    pub lootable: bool,
}

/// `isLootable` of a supply drop; `None` for anything else.
pub fn is_lootable(world: &World, e: Entity) -> Option<bool> {
    world.get::<SupplyDrop>(e).map(|d| d.lootable)
}

/// `baseEntity.globalBroadcast = true` before `Spawn` (CargoPlane.Update).
pub fn global_broadcast(world: &mut World, e: Entity) {
    set_global_broadcast(world, e);
}

/// port: SupplyDrop.ServerInit — the parachute (unless a save loads), locked for 300 s, the
/// night light every 30 s; the Rigidbody starts falling.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::is(world, e, "SupplyDrop") {
        return;
    }
    if !world.contains_resource::<crate::stability::LoadingSave>() {
        flags::set(world, e, SHOW_PARACHUTE, true);
    }
    world.entity_mut(e).insert(SupplyDrop { lootable: false });
    invoke_lockstep::invoke(world, e, Invoke::Event(Timer::MakeLootable), UNLOCK_AFTER);
    invoke_lockstep::invoke(world, e, Invoke::Event(Timer::CheckNightLight), 0.0);
    let path = world.get::<Networkable>(e).and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id)).map(|p| p.path.to_lowercase());
    if let Some(def) = path.and_then(|p| world.get_resource::<super::data::EventData>()?.bodies.get(&p).copied()) {
        super::fall::start(world, e, &def, LAND_MASK, on_collision_enter);
    }
    net_position::start_with(world, e, net_position::RATE, false);
}

/// port: SupplyDrop.MakeLootable
#[crate::probe::hit]
pub fn make_lootable(world: &mut World, e: Entity) {
    if let Some(mut d) = world.get_mut::<SupplyDrop>(e) {
        d.lootable = true;
    }
}

/// port: SupplyDrop.CheckNightLight — lit while `env.time` is past 20 or before 7.
#[crate::probe::hit]
pub fn check_night_light(world: &mut World, e: Entity) {
    let hour = crate::metabolism::tod::hour(world).unwrap_or(12.0);
    flags::set(world, e, NIGHT_LIGHT, hour > 20.0 || hour < 7.0);
    // the handler repeats it; ours' clock re-arms
    if !world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        invoke::schedule(world, e, Invoke::Event(Timer::CheckNightLight), NIGHT_LIGHT_PERIOD);
    }
}

/// port: SupplyDrop.OnCollisionEnter (a `LAND_MASK` layer) → RemoveParachute + MakeLootable.
#[crate::probe::hit]
fn on_collision_enter(world: &mut World, e: Entity) {
    remove_parachute(world, e);
    make_lootable(world, e);
    crate::plugins::world_hooks::single(world, rsf_plugins::Hook::OnSupplyDropLanded, e);
}

/// port: SupplyDrop.RemoveParachute
#[crate::probe::hit]
fn remove_parachute(world: &mut World, e: Entity) {
    flags::set(world, e, SHOW_PARACHUTE, false);
}
