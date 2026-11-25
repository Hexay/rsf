//! `ToggleableLightWeapon` (torches): the On flag, `TorchWeapon`'s OnFire flag and fuel.

use bevy_ecs::prelude::*;

use super::held::{Held, entity_flags, owner_item_lose_condition};
use super::invoke::{Invoke, cancel, schedule};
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

/// port: TorchWeapon.SetIsOn — On and OnFire together, fuel every second while lit; other
/// `ToggleableLightWeapon`s only On (ToggleableLightWeapon.SetIsOn). `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn set_is_on(world: &mut World, e: Entity, on: bool) {
    let torch = is(world, e, "TorchWeapon");
    let bits = if torch {
        entity_flags::ON | entity_flags::ON_FIRE
    } else {
        entity_flags::ON
    };
    let Some(mut h) = world.get_mut::<Held>(e) else {
        return;
    };
    let flags = if on { h.flags | bits } else { h.flags & !bits };
    if flags != h.flags {
        h.flags = flags;
        world.entity_mut(e).insert(NetworkDirty);
    }
    if torch {
        if on {
            schedule(world, e, Invoke::UseFuel, 1.0);
        } else {
            cancel(world, e, Invoke::UseFuel);
        }
    }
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
