//! `ItemModFoodSpoiling`'s spoil queue on vanilla's recorded jobs, wherever the food is: storage
//! and shop containers, mailboxes, horses, player inventories and corpses, world items, and the
//! contents of items in any of them.

use std::collections::HashMap;

use bevy_ecs::change_detection::Tick;
use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::base::mailbox::MailboxInput;
use crate::combat::corpse::PlayerCorpse;
use crate::entity::Transform;
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::net_cached::with_query;
use crate::entity::world_item::WorldItem;
use crate::item::{Item, ItemContainer};
use crate::loot::{CustomerInventory, LootInventory};
use crate::populate::Spawner;
use crate::truth::ItemDefinitions;
use crate::vehicle::horse_inventory::HorseInventories;

/// `TerrainBiome.ARCTIC`.
const ARCTIC: i32 = 8;
/// `Item.Flag.Refrigerated`.
const REFRIGERATED: i32 = 0x40;

/// `TerrainMeta.BiomeMap.GetBiome(pos, Arctic) > 0`: food there does not spoil.
pub(super) fn arctic(world: &World, e: Entity) -> bool {
    let (Some(s), Some(t)) = (world.get_resource::<Spawner>(), world.get::<Transform>(e)) else {
        return false;
    };
    let l = s.layers();
    l.biome.biome(l.normalize(t.position.x), l.normalize(t.position.z), ARCTIC) > 0.0
}

/// port: FoodSpoilingWorkQueue.RefreshRefrigeration — a storage container is no
/// `IFoodSpoilModifier`, so the multiplier is 0 in the arctic, else 1, and the flag follows it.
/// True when the flag changed (vanilla's `MarkDirty`).
#[crate::probe::hit]
fn refresh_refrigeration(item: &mut Item, arctic: bool) -> bool {
    let changed = item.has_flag(REFRIGERATED) != arctic;
    if changed {
        item.flags ^= REFRIGERATED;
    }
    changed
}

/// port: ItemModFoodSpoiling.OnParentChanged — the food among `c`'s items, `e`'s storage.
#[crate::probe::hit]
pub fn refrigerate_food(world: &World, e: Entity, c: &mut ItemContainer) {
    let cold = arctic(world, e);
    let defs = world.resource::<ItemDefinitions>();
    for item in c.items.iter_mut().filter(|i| defs.get(i.itemid).is_some_and(|d| d.spoil_hours.is_some())) {
        c.dirty |= refresh_refrigeration(item, cold);
    }
}

/// port: FoodSpoilingWorkQueue.DeductTimeFromFoodItem (`setDirty` false) — true when the
/// refrigeration flag changed.
#[crate::probe::hit]
pub(super) fn deduct(item: &mut Item, cold: bool, dt: f32) -> bool {
    if item.instance_data.is_none() {
        return false;
    }
    let changed = refresh_refrigeration(item, cold);
    if let Some(d) = item.instance_data.as_mut().filter(|_| !cold) {
        d.data_float -= dt;
    }
    changed
}

fn holds(c: &ItemContainer, uid: u64) -> bool {
    c.items.iter().any(|i| i.uid == uid || i.contents.as_ref().is_some_and(|c| holds(c, uid)))
}

fn find_deep(c: &mut ItemContainer, uid: u64) -> Option<&mut Item> {
    let i = c.items.iter().position(|i| i.uid == uid || i.contents.as_ref().is_some_and(|c| holds(c, uid)))?;
    let item = &mut c.items[i];
    if item.uid == uid { Some(item) } else { find_deep(item.contents.as_mut()?, uid) }
}

/// An `ItemModFoodSpoiling` item: a recorded uid on another item is a fresh uid ours gave out in
/// another order, not vanilla's food.
fn food(defs: Option<&ItemDefinitions>, i: &Item) -> bool {
    defs.is_none_or(|d| d.get(i.itemid).is_some_and(|d| d.spoil_hours.is_some()))
}

/// The uids of the food among `c`'s items, deep, in scan order.
fn food_uids(defs: Option<&ItemDefinitions>, c: &ItemContainer, out: &mut Vec<u64>) {
    for i in &c.items {
        if food(defs, i) {
            out.push(i.uid);
        }
        if let Some(c) = &i.contents {
            food_uids(defs, c, out);
        }
    }
}

/// Per scan, by holder entity index: the entity, its component's change tick and its
/// `food_uids` then. A tick equal to the world's when cached is not kept: a later change in that
/// tick would not move it.
#[derive(Debug, Clone, Default)]
pub struct Index([Vec<Option<Slot>>; 7]);

type Slot = (Entity, Option<Tick>, Vec<u64>);

#[derive(Clone, Copy)]
pub(super) enum Holder {
    Loot,
    Customer,
    Mailbox,
    Horse,
    Player,
    Corpse,
    World,
}

/// Lookups only (never iterated), so the hasher's order does not matter.
type Holders = FxHashMap<u64, (Entity, Holder)>;

type Each<'a> = &'a mut dyn FnMut(&ItemContainer);

/// Per holder entity: its food uids (cached; a world item's own item not among them).
pub(super) type Visit<'a> = &'a mut dyn FnMut(Entity, Holder, &[u64]);

fn scan<C: Component>(world: &mut World, ix: &mut Index, h: Holder, cs: fn(&C, Each), each: Visit) {
    let now = world.read_change_tick();
    with_query::<(Entity, Ref<C>), (), _>(world, |q, w| {
        let defs = w.get_resource::<ItemDefinitions>();
        let slots = &mut ix.0[h as usize];
        for (e, c) in q.iter(w) {
            let tick = Some(c.last_changed()).filter(|&t| t != now);
            let i = e.index_u32() as usize;
            if slots.len() <= i {
                slots.resize_with(i + 1, || None);
            }
            let slot = &mut slots[i];
            if !matches!(slot, Some((se, Some(t), _)) if *se == e && Some(*t) == tick) {
                let mut uids = slot.take().map(|s| s.2).unwrap_or_default();
                uids.clear();
                cs(&c, &mut |c| food_uids(defs, c, &mut uids));
                *slot = Some((e, tick, uids));
            }
            each(e, h, slot.as_ref().map_or(&[][..], |s| &s.2[..]));
        }
    });
}

/// Every holder of every kind, with the food uids in its containers.
pub(super) fn each_holder(world: &mut World, ix: &mut Index, each: Visit) {
    scan::<LootInventory>(world, ix, Holder::Loot, |c, f| f(&c.0), each);
    scan::<CustomerInventory>(world, ix, Holder::Customer, |c, f| f(&c.0), each);
    scan::<MailboxInput>(world, ix, Holder::Mailbox, |c, f| f(&c.0), each);
    scan::<HorseInventories>(world, ix, Holder::Horse, |c, f| [&c.0, &c.1].into_iter().for_each(f), each);
    scan::<PlayerInventory>(world, ix, Holder::Player, |c, f| c.containers.0.iter().for_each(f), each);
    scan::<PlayerCorpse>(world, ix, Holder::Corpse, |c, f| c.containers.iter().for_each(f), each);
    scan::<WorldItem>(world, ix, Holder::World, |c, f| c.0.contents.as_deref().into_iter().for_each(f), each);
}

/// The world items whose own item is food, with its uid.
pub(super) fn food_world_items(world: &mut World) -> Vec<(Entity, u64)> {
    with_query::<(Entity, &WorldItem), (), _>(world, |q, w| {
        let defs = w.get_resource::<ItemDefinitions>();
        q.iter(w).filter(|(_, wi)| food(defs, &wi.0)).map(|(e, wi)| (e, wi.0.uid)).collect()
    })
}

/// Where each food item of `want` is; a uid held twice keeps the last holder scanned.
fn holders(world: &mut World, ix: &mut Index, want: &FxHashSet<u64>) -> Holders {
    let mut at = Holders::default();
    each_holder(world, ix, &mut |e, h, uids| at.extend(uids.iter().filter(|u| want.contains(u)).map(|&u| (u, (e, h)))));
    at.extend(food_world_items(world).into_iter().filter(|(_, u)| want.contains(u)).map(|(e, u)| (u, (e, Holder::World))));
    at
}

/// The job on `uid` in one of `e`'s containers; the container is dirtied when the flag changed.
fn deduct_in<C: Component<Mutability = Mutable>>(world: &mut World, e: Entity, uid: u64, cold: bool, dt: f32, cs: fn(&mut C) -> Vec<&mut ItemContainer>) {
    let Some(mut comp) = world.get_mut::<C>(e) else { return };
    let Some(c) = cs(&mut comp).into_iter().find(|c| holds(c, uid)) else { return };
    if let Some(item) = find_deep(c, uid) {
        c.dirty |= deduct(item, cold, dt);
    }
}

/// A world item's own item (no parent: `GetWorldPositionForItem` fails, multiplier 1) or one in
/// its contents; a changed flag is `MarkDirty` → `WorldItem.OnItemDirty` → `DoItemNetworking`.
fn deduct_world(world: &mut World, e: Entity, uid: u64, cold: bool, dt: f32) {
    let Some(mut wi) = world.get_mut::<WorldItem>(e) else { return };
    let changed = if wi.0.uid == uid {
        deduct(&mut wi.0, false, dt)
    } else {
        let Some(item) = wi.0.contents.as_deref_mut().and_then(|c| find_deep(c, uid)) else { return };
        deduct(item, cold, dt)
    };
    if changed {
        schedule(world, e, Invoke::SendItemUpdate, 0.1);
    }
}

/// About 4 s of frames: an item still missing by then is held where ours does not look.
const MAX_PENDING: usize = 256;

/// port: ItemModFoodSpoiling.FoodSpoilingWorkQueue.RunJob → DeductTimeFromFoodItem, for the
/// frame's `(uid, dt)` jobs; the arctic check is at the holding entity. `pending`: jobs on items
/// ours has not created yet (a pinned spawn, e.g. an egg, lands on the wire clock, the jobs on
/// `Time.time`), applied in order once the item exists. Not ported: refrigerators
/// (`IFoodSpoilModifier`) and the spoiled swap at 0.
#[crate::probe::hit]
pub fn spoil(world: &mut World, pending: &mut HashMap<u64, Vec<f32>>, ix: &mut Index, jobs: &[(u64, f32)]) {
    if jobs.is_empty() && pending.is_empty() {
        return;
    }
    let want: FxHashSet<u64> = pending.keys().copied().chain(jobs.iter().map(|j| j.0)).collect();
    let at = holders(world, ix, &want);
    let mut run: Vec<(u64, f32)> = Vec::new();
    pending.retain(|uid, dts| {
        let found = at.contains_key(uid);
        if found {
            run.extend(dts.iter().map(|&dt| (*uid, dt)));
        }
        !found
    });
    for &(uid, dt) in jobs {
        if at.contains_key(&uid) {
            run.push((uid, dt));
            continue;
        }
        let q = pending.entry(uid).or_default();
        // Not logged: replay reports read debug lines as an action's rejection reason.
        if q.len() >= MAX_PENDING {
            q.clear();
        }
        q.push(dt);
    }
    for (uid, dt) in run {
        let Some(&(e, h)) = at.get(&uid) else { continue };
        let cold = arctic(world, e);
        match h {
            Holder::Loot => deduct_in::<LootInventory>(world, e, uid, cold, dt, |c| vec![&mut c.0]),
            Holder::Customer => deduct_in::<CustomerInventory>(world, e, uid, cold, dt, |c| vec![&mut c.0]),
            Holder::Mailbox => deduct_in::<MailboxInput>(world, e, uid, cold, dt, |c| vec![&mut c.0]),
            Holder::Horse => deduct_in::<HorseInventories>(world, e, uid, cold, dt, |c| vec![&mut c.0, &mut c.1]),
            Holder::Player => deduct_in::<PlayerInventory>(world, e, uid, cold, dt, |c| c.containers.0.iter_mut().collect()),
            Holder::Corpse => deduct_in::<PlayerCorpse>(world, e, uid, cold, dt, |c| c.containers.iter_mut().collect()),
            Holder::World => deduct_world(world, e, uid, cold, dt),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::truth::ItemDefinition;

    fn food(uid: u64) -> Item {
        Item::new(uid, &ItemDefinition { spoil_hours: Some(48.0), ..Default::default() }, 1, 0)
    }

    fn left(world: &World, e: Entity) -> f32 {
        world.get::<WorldItem>(e).unwrap().0.instance_data.as_ref().unwrap().data_float
    }

    #[test]
    fn a_world_item_spoils_and_jobs_before_it_exists_wait_for_it() {
        let mut world = World::new();
        let mut pending = HashMap::new();
        let a = world.spawn(WorldItem(food(1))).id();
        let mut ix = Index::default();
        spoil(&mut world, &mut pending, &mut ix, &[(1, 0.0), (1, 0.5), (2, 0.25)]);
        assert_eq!(left(&world, a), 172799.5);
        let b = world.spawn(WorldItem(food(2))).id();
        spoil(&mut world, &mut pending, &mut ix, &[(2, 0.125)]);
        assert_eq!(left(&world, b), 172800.0 - 0.25 - 0.125);
    }
}
