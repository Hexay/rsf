//! `DeductTimeFromFoodItem`'s swap at 0: the food leaves its container, its `SpoilItem` (same
//! amount) goes to that container, else is dropped by the container's `entityOwner` (none for a
//! player's or a nested container: `Remove`); a world item's own food drops where it lies.

use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;

use super::refrigeration::{Cold, deduct};
use super::spoil::Holder;
use crate::base::mailbox::MailboxInput;
use crate::console::Arg;
use crate::entity::groups::SubscriberIndex;
use crate::item::moves::{BELT, MAIN};
use crate::building::pay::remove_item;
use crate::combat::corpse::PlayerCorpse;
use crate::entity::bounds::world_frame;
use crate::entity::inventory::PlayerInventory;
use crate::entity::world_item::{self, WorldItem};
use crate::entity::{Networkable, kill::kill};
use crate::item::{Item, ItemContainer};
use crate::loot::{CustomerInventory, LootInventory, move_to_with};
use crate::truth::{ItemDefinitions, Prefabs};
use crate::vehicle::horse_inventory::HorseInventories;

/// The item uids from `c` down to the container holding `uid` directly.
fn path_to(c: &ItemContainer, uid: u64, path: &mut Vec<u64>) -> bool {
    for i in &c.items {
        if i.uid == uid {
            return true;
        }
        if let Some(n) = i.contents.as_deref() {
            path.push(i.uid);
            if path_to(n, uid, path) {
                return true;
            }
            path.pop();
        }
    }
    false
}

fn at_path<'a>(c: &'a mut ItemContainer, path: &[u64]) -> Option<&'a mut ItemContainer> {
    let Some((first, rest)) = path.split_first() else { return Some(c) };
    let i = c.items.iter_mut().find(|i| i.uid == *first)?;
    at_path(i.contents.as_deref_mut()?, rest)
}

/// port: Item.Drop at `entityOwner.transform.position + up * bounds.size.y`, zero velocity.
#[crate::probe::hit]
fn drop_by_owner(world: &mut World, e: Entity, item: Item) {
    let size_y = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.bounds).map_or(0.0, |b| b.extents.y * 2.0);
    let (pos, _) = world_frame(world, e);
    world_item::drop(world, item, rsf_physics::v3(pos.x, pos.y + size_y, pos.z).into());
}

fn swap_in<C: Component<Mutability = Mutable>>(world: &mut World, e: Entity, uid: u64, spoil: i32, owner: bool, cs: fn(&mut C) -> Vec<&mut ItemContainer>) {
    let mut path = Vec::new();
    let Some((k, food)) = (|| {
        let mut comp = world.get_mut::<C>(e)?;
        let mut v = cs(&mut comp);
        let k = v.iter().position(|c| {
            path.clear();
            path_to(c, uid, &mut path)
        })?;
        Some((k, at_path(&mut *v[k], &path)?.remove(uid)?))
    })() else {
        return;
    };
    if let Some(new) = crate::item_create::create(world, spoil, food.amount) {
        let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let Some(mut comp) = world.get_mut::<C>(e) else { return Some(new) };
            let mut v = cs(&mut comp);
            match v.get_mut(k).and_then(|c| at_path(c, &path)) {
                Some(c) => move_to_with(&defs, c, new),
                None => Some(new),
            }
        });
        match rest {
            Some(rest) if owner && path.is_empty() => drop_by_owner(world, e, rest),
            Some(rest) => remove_item(world, &rest),
            None => {}
        }
    }
    remove_item(world, &food);
}

/// A world item's own food: the spoiled item drops at its position and rotation, and
/// `foodItem.Remove` takes the world entity.
fn swap_world(world: &mut World, e: Entity, uid: u64, spoil: i32) {
    let Some(food) = world.get::<WorldItem>(e).map(|w| w.0.clone()) else { return };
    if food.uid != uid {
        return swap_in::<WorldItem>(world, e, uid, spoil, false, |w| w.0.contents.as_deref_mut().into_iter().collect());
    }
    if let Some(new) = crate::item_create::create(world, spoil, food.amount) {
        let (pos, rot) = world_frame(world, e);
        world_item::drop_turned(world, new, pos.into(), rsf_physics::Vec3::ZERO, Some(rot));
    }
    remove_item(world, &food);
    kill(world, e);
}

/// port: ItemModFoodSpoiling.FoodSpoilingWorkQueue.DeductTimeFromFoodItem — the swap of food
/// `uid` (an `itemid`) held by `e` once it reached 0.
#[crate::probe::hit]
pub(super) fn swap(world: &mut World, e: Entity, h: Holder, uid: u64, itemid: i32) {
    let defs = world.resource::<ItemDefinitions>();
    let Some(spoil) = defs.get(itemid).and_then(|d| defs.by_name(d.spoil_item.as_deref()?)).map(|d| d.itemid) else {
        return;
    };
    match h {
        Holder::Loot => swap_in::<LootInventory>(world, e, uid, spoil, true, |c| vec![&mut c.0]),
        Holder::Customer => swap_in::<CustomerInventory>(world, e, uid, spoil, true, |c| vec![&mut c.0]),
        Holder::Mailbox => swap_in::<MailboxInput>(world, e, uid, spoil, true, |c| vec![&mut c.0]),
        Holder::Horse => swap_in::<HorseInventories>(world, e, uid, spoil, true, |c| vec![&mut c.0, &mut c.1]),
        Holder::Player => swap_in::<PlayerInventory>(world, e, uid, spoil, false, |c| c.containers.0.iter_mut().collect()),
        Holder::Corpse => swap_in::<PlayerCorpse>(world, e, uid, spoil, true, |c| c.containers.iter_mut().collect()),
        Holder::World => swap_world(world, e, uid, spoil),
    }
}

/// port: ConVar.Debugging.FoodSpoilingInventoryHours — `DeductTimeFromFoodItem(setDirty)` of
/// `hours` on the food in the caller's main, then belt (not nested).
#[crate::probe::hit]
pub fn inventory_hours_command(world: &mut World, arg: &Arg) -> String {
    let Some(player) = arg.source.connection().and_then(|c| world.resource::<SubscriberIndex>().0.get(&c).copied()) else {
        return String::new();
    };
    let dt = arg.args.int(0, 0) as f32 * 60.0 * 60.0;
    let food: Vec<(usize, u64)> = {
        let defs = world.resource::<ItemDefinitions>();
        let Some(inv) = world.get::<PlayerInventory>(player) else { return String::new() };
        [MAIN, BELT]
            .into_iter()
            .flat_map(|c| inv.containers.0[c].items.iter().filter(|i| defs.get(i.itemid).is_some_and(|d| d.spoil_hours.is_some())).map(move |i| (c, i.uid)))
            .collect()
    };
    let cold = Cold::at(world, player);
    for (c, uid) in food {
        let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { break };
        let cont = &mut inv.containers.0[c];
        let Some(i) = cont.find(uid) else { continue };
        let item = &mut cont.items[i];
        let (d, itemid) = (deduct(item, cold, dt, true), item.itemid);
        cont.dirty |= d.dirty;
        if d.spoiled {
            swap(world, player, Holder::Player, uid, itemid);
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::container::Accept;
    use crate::truth::ItemDefinition;

    #[test]
    fn spoiled_food_becomes_its_spoil_item_with_the_same_amount() {
        let mut world = World::new();
        let def = |itemid, name: &str, spoil: Option<&str>| ItemDefinition {
            itemid,
            shortname: name.into(),
            stackable: 10,
            spoil_hours: spoil.map(|_| 1.0),
            spoil_item: spoil.map(Into::into),
            ..Default::default()
        };
        let apple = def(1, "apple", Some("apple.spoiled"));
        let mut c = ItemContainer::server_initialize(100, 6, 0, 0, Accept::Any);
        c.insert(Item::new(5, &apple, 3, 0)).unwrap();
        world.insert_resource(ItemDefinitions::new([apple, def(2, "apple.spoiled", None)]));
        world.insert_resource(crate::entity::NetIds::default());
        world.insert_resource(crate::entity::NetIndex::default());
        let e = world.spawn(LootInventory(c)).id();
        swap(&mut world, e, Holder::Loot, 5, 1);
        let c = &world.get::<LootInventory>(e).unwrap().0;
        assert_eq!(c.items.iter().map(|i| (i.itemid, i.amount, i.position)).collect::<Vec<_>>(), vec![(2, 3, 0)]);
    }
}
