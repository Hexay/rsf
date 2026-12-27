//! What a recycler hands back of its inputs: `Item.CollectedForCrafting` as it is switched on (Recycler.SVSwitch) and
//! for what goes in while it runs (`OnItemAddedRemoved`).

use bevy_ecs::prelude::*;

use crate::base::flags::ON;
use crate::blueprints::last_looter;
use crate::deployable::ctx;
use crate::deployable::farm::bench::loot_dirty;
use crate::deployable::racks::env::WorldEnv;
use crate::entity::{NetId, NetIndex};
use crate::item::Item;
use crate::item::moves::MAIN;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::truth::ItemDefinitions;
use crate::weapons::{chainsaw, flamethrower};

fn uids(world: &World, e: Entity) -> Vec<u64> {
    world.get::<LootInventory>(e).map_or_else(Vec::new, |i| i.0.items.iter().map(|i| i.uid).collect())
}

/// port: Item.CollectedForCrafting — of every item in `e`, in `itemList`'s order.
#[crate::probe::hit]
pub fn collect_all(world: &mut World, e: Entity, crafter: Entity) {
    for uid in uids(world, e) {
        collect(world, e, uid, crafter);
    }
}

fn edit(world: &mut World, e: Entity, uid: u64, f: impl FnOnce(&mut Item)) {
    if let Some(mut inv) = world.get_mut::<LootInventory>(e)
        && let Some(i) = inv.0.find(uid)
    {
        f(&mut inv.0.items[i]);
        inv.0.dirty = true;
    }
    loot_dirty(world, e);
}

/// The mods in their order: the weapon's ammo and the item's contents go to `crafter`.
fn collect(world: &mut World, e: Entity, uid: u64, crafter: Entity) {
    let Some(item) = world.get::<LootInventory>(e).and_then(|i| Some(i.0.items[i.0.find(uid)?].clone())) else { return };
    let first = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.container.as_deref()).is_some_and(|c| c.before_entity);
    if first {
        contents(world, e, uid, crafter);
    }
    let weapon = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)).copied();
    let unload = [crate::guns::load::collected_for_crafting, flamethrower::collected_for_crafting, chainsaw::collected_for_crafting];
    if weapon.is_some_and(|w| unload.iter().any(|f| f(world, crafter, w))) {
        edit(world, e, uid, |i| i.ammo_count = 1);
    }
    if !first {
        contents(world, e, uid, crafter);
    }
}

/// port: ItemModContainer.CollectedForCrafting — the last first, into the main container, else dropped at the eyes.
#[crate::probe::hit]
fn contents(world: &mut World, e: Entity, uid: u64, crafter: Entity) {
    let mut out = Vec::new();
    let filled = |i: &LootInventory| i.0.find(uid).is_some_and(|at| i.0.items[at].contents.as_ref().is_some_and(|c| !c.items.is_empty()));
    if !world.get::<LootInventory>(e).is_some_and(filled) {
        return;
    }
    edit(world, e, uid, |i| {
        if let Some(c) = i.contents.as_mut() {
            while let Some(last) = c.items.last().map(|i| i.uid) {
                out.extend(c.remove(last));
            }
        }
    });
    for part in out {
        if let Err(part) = WorldEnv::new(world).give(part, crafter, MAIN, -1) {
            let at = crate::entity::bounds::eyes_position(world, crafter).into();
            let v = crate::item_physics::velocity::player_drop(world, crafter);
            crate::entity::world_item::drop_moving(world, part, at, v);
        }
    }
}

/// The running recycler `player` has open, and what is in it.
pub struct Watch(Entity, Vec<u64>);

/// Before a `MoveItem`: see `moved`.
pub fn watch(world: &World, player: Entity) -> Option<Watch> {
    let e = world.get::<Looting>(player)?.source.filter(|&e| ctx::is(world, e, "Recycler") && ctx::has(world, e, ON))?;
    Some(Watch(e, uids(world, e)))
}

/// port: Recycler.OnItemAddedRemoved — after a `MoveItem`, for what it added.
#[crate::probe::hit]
pub fn moved(world: &mut World, before: Option<Watch>) {
    let Some(Watch(e, before)) = before else { return };
    let Some(crafter) = last_looter(world, e) else { return };
    for uid in uids(world, e).into_iter().filter(|u| !before.contains(u)) {
        collect(world, e, uid, crafter);
    }
}
