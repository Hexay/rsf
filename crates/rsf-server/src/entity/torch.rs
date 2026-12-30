//! `ToggleableLightWeapon` (torches): the On flag, `TorchWeapon`'s OnFire flag and fuel.

use bevy_ecs::prelude::*;

use super::held::{Held, entity_flags, owner_item_lose_condition};
use super::invoke::{Invoke, cancel, schedule_repeating};
use super::{NetworkDirty, Networkable};
use crate::truth::Prefabs;

/// `TorchWeapon.FuelTickAmount`.
const FUEL_TICK: f32 = 1.0 / 12.0;

fn is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

pub fn is_toggleable(world: &World, e: Entity) -> bool {
    is(world, e, "ToggleableLightWeapon")
}

/// A lit `TorchWeapon` (`HasFlag(On)`): its hits add Heat and cost more condition.
pub fn is_lit_torch(world: &World, e: Entity) -> bool {
    is(world, e, "TorchWeapon")
        && world
            .get::<Held>(e)
            .is_some_and(|h| h.flags & entity_flags::ON != 0)
}

/// The virtual `SetIsOn`: [`torch_set_is_on`] for a `TorchWeapon`, else [`light_set_is_on`].
pub fn set_is_on(world: &mut World, e: Entity, on: bool) {
    if is(world, e, "TorchWeapon") {
        torch_set_is_on(world, e, on);
    } else {
        light_set_is_on(world, e, on);
    }
}

/// port: TorchWeapon.SetIsOn — On and OnFire together, fuel every second while lit. `SendNetworkUpdate`.
#[crate::probe::hit]
fn torch_set_is_on(world: &mut World, e: Entity, on: bool) {
    if !set_flags(world, e, entity_flags::ON | entity_flags::ON_FIRE, on) {
        return;
    }
    if on {
        schedule_repeating(world, e, Invoke::UseFuel, 1.0);
    } else {
        cancel(world, e, Invoke::UseFuel);
    }
}

/// port: ToggleableLightWeapon.SetIsOn — On only. `SendNetworkUpdate`.
#[crate::probe::hit]
fn light_set_is_on(world: &mut World, e: Entity, is_on: bool) {
    set_flags(world, e, entity_flags::ON, is_on);
}

/// False when `e` has no [`Held`].
fn set_flags(world: &mut World, e: Entity, bits: i32, on: bool) -> bool {
    let Some(mut h) = world.get_mut::<Held>(e) else {
        return false;
    };
    let flags = if on { h.flags | bits } else { h.flags & !bits };
    if flags != h.flags {
        h.flags = flags;
        world.entity_mut(e).insert(NetworkDirty);
    }
    true
}

/// port: TorchWeapon.UseFuel — the owner item loses 1/12 condition, then NpcFireManager.Move.
#[crate::probe::hit]
pub fn use_fuel(world: &mut World, e: Entity) {
    let owned = super::held::owner_player(world, e).is_some() && world.get::<Held>(e).is_some();
    if owned {
        owner_item_lose_condition(world, e, FUEL_TICK);
        crate::animal::brain::fire::move_entity(world, e);
    }
}

/// port: ToggleableLightWeapon.OnHeldChanged — a holstered (Disabled) light goes out. It does
/// not call AttackEntity.OnHeldChanged: no deploy cooldown.
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, e: Entity) {
    if world
        .get::<Held>(e)
        .is_some_and(|h| h.flags & entity_flags::DISABLED != 0)
    {
        set_is_on(world, e, false);
    }
}
