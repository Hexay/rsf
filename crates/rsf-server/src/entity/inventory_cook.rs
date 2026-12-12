//! `PlayerInventory.UpdateContainer`'s first half: each container takes the player's
//! `currentTemperature`, then `OnCycle(delta)` cooks the cookables in it
//! (`ItemModCookable.CycleCooking` at the container's temperature, `item::cooking`).

use bevy_ecs::prelude::*;

use super::inventory::PlayerInventory;
use crate::item::cooking;
use crate::item::moves::{MoveOpts, Moving};
use crate::truth::ItemDefinitions;
use crate::truth::base_items::Cookable;

/// port: PlayerInventory.UpdateContainer (temperature, `OnCycle`) for the container of `type` (0 main, 1 belt, 2 wear).
#[crate::probe::hit]
pub fn update(world: &mut World, player: Entity, r#type: i32, delta: f32, temperature: f32) {
    let Some(ty) = usize::try_from(r#type).ok().filter(|&t| t < 3) else {
        return;
    };
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    inv.containers.0[ty].temperature = temperature;
    if delta > 0.0 {
        on_cycle(world, player, ty, delta);
    }
}

fn cookable(world: &World, itemid: i32) -> Option<Cookable> {
    world.resource::<ItemDefinitions>().get(itemid)?.base.as_ref()?.cookable.clone()
}

/// port: ItemContainer.OnCycle — every cookable item, in list order.
#[crate::probe::hit]
fn on_cycle(world: &mut World, player: Entity, ty: usize, delta: f32) {
    let Some(items) = world
        .get::<PlayerInventory>(player)
        .map(|i| i.containers.0[ty].items.iter().map(|i| (i.uid, i.itemid)).collect::<Vec<_>>())
    else {
        return;
    };
    for (uid, itemid) in items {
        if let Some(c) = cookable(world, itemid) {
            cycle(world, player, ty, uid, &c, delta);
        }
    }
}

/// port: ItemModCookable.CycleCooking in a player container: the product stacks onto a stack
/// with room (`amount + n < stackable`), else moves into the same container (twice), else drops.
#[crate::probe::hit]
fn cycle(world: &mut World, player: Entity, ty: usize, uid: u64, c: &Cookable, delta: f32) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let container = &mut inv.containers.0[ty];
    let Some(i) = container.find(uid) else {
        return;
    };
    let temperature = container.temperature;
    let s = cooking::step(c, &container.items[i], temperature, delta);
    let (dirty, cooked) = cooking::apply(&mut container.items[i], s);
    if container.items[i].amount <= 0 {
        container.items.remove(i);
    }
    container.dirty |= dirty;
    let Some(count) = cooked else {
        return;
    };
    let Some((become_id, stackable)) = c
        .become_on_cooked
        .as_deref()
        .and_then(|n| world.resource::<ItemDefinitions>().by_name(n).map(|d| (d.itemid, d.stackable)))
    else {
        return;
    };
    let n = cooking::become_amount(c, count, || crate::rand::value(world, "ItemModCookable.CycleCooking"));
    if n == 0 {
        return;
    }
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let container = &mut inv.containers.0[ty];
    if let Some(s) = container.items.iter_mut().find(|s| s.itemid == become_id && s.amount + n < stackable) {
        s.amount += n;
        container.dirty = true;
        return;
    }
    let Some(product) = crate::item_create::create(world, become_id, n) else {
        return;
    };
    let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        let mv = |c: &mut crate::item::moves::Containers, item| {
            c.move_to_container(&defs, Moving::Loose(item), ty, -1, MoveOpts::default())
        };
        match mv(&mut inv.containers, product) {
            Ok(_) => None,
            Err(item) => mv(&mut inv.containers, item).err(),
        }
    });
    if let Some(item) = rest {
        let at = super::bounds::eyes_position(world, player).into();
        let v = crate::item_physics::velocity::player_drop(world, player);
        super::world_item::drop_moving(world, item, at, v);
    }
}
