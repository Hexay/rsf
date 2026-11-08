//! `ItemModFoodSpoiling`'s spoil queue on vanilla's recorded jobs, wherever the food is: storage
//! and shop containers, mailboxes, horses, player inventories and corpses, world items, and the
//! contents of items in any of them.

use std::collections::HashMap;

use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;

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
fn arctic(world: &World, e: Entity) -> bool {
    let (Some(s), Some(t)) = (world.get_resource::<Spawner>(), world.get::<Transform>(e)) else {
        return false;
    };
    let l = s.layers();
    l.biome.biome(l.normalize(t.position.x), l.normalize(t.position.z), ARCTIC) > 0.0
}

/// port: FoodSpoilingWorkQueue.RefreshRefrigeration — a storage container is no
/// `IFoodSpoilModifier`, so the multiplier is 0 in the arctic, else 1, and the flag follows it.
/// True when the flag changed (vanilla's `MarkDirty`).
fn refresh_refrigeration(item: &mut Item, arctic: bool) -> bool {
    let changed = item.has_flag(REFRIGERATED) != arctic;
    if changed {
        item.flags ^= REFRIGERATED;
    }
    changed
}

/// port: ItemModFoodSpoiling.OnParentChanged — the food among `c`'s items, `e`'s storage.
pub fn refrigerate_food(world: &World, e: Entity, c: &mut ItemContainer) {
    let cold = arctic(world, e);
    let defs = world.resource::<ItemDefinitions>();
    for item in c.items.iter_mut().filter(|i| defs.get(i.itemid).is_some_and(|d| d.spoil_hours.is_some())) {
        c.dirty |= refresh_refrigeration(item, cold);
    }
}

/// port: FoodSpoilingWorkQueue.DeductTimeFromFoodItem (`setDirty` false) — true when the
/// refrigeration flag changed.
fn deduct(item: &mut Item, cold: bool, dt: f32) -> bool {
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

fn uids(c: &ItemContainer, out: &mut Vec<u64>) {
    for i in &c.items {
        out.push(i.uid);
        if let Some(c) = &i.contents {
            uids(c, out);
        }
    }
}

#[derive(Clone, Copy)]
enum Holder {
    Loot,
    Customer,
    Mailbox,
    Horse,
    Player,
    Corpse,
    World,
}

type Holders = HashMap<u64, (Entity, Holder)>;

fn scan<C: Component>(world: &mut World, at: &mut Holders, h: Holder, cs: fn(&C) -> Vec<&ItemContainer>) {
    with_query::<(Entity, &C), (), _>(world, |q, w| {
        for (e, c) in q.iter(w) {
            let mut v = Vec::new();
            cs(c).into_iter().for_each(|c| uids(c, &mut v));
            at.extend(v.into_iter().map(|u| (u, (e, h))));
        }
    });
}

fn holders(world: &mut World) -> Holders {
    let mut at = HashMap::new();
    scan::<LootInventory>(world, &mut at, Holder::Loot, |c| vec![&c.0]);
    scan::<CustomerInventory>(world, &mut at, Holder::Customer, |c| vec![&c.0]);
    scan::<MailboxInput>(world, &mut at, Holder::Mailbox, |c| vec![&c.0]);
    scan::<HorseInventories>(world, &mut at, Holder::Horse, |c| vec![&c.0, &c.1]);
    scan::<PlayerInventory>(world, &mut at, Holder::Player, |c| c.containers.0.iter().collect());
    scan::<PlayerCorpse>(world, &mut at, Holder::Corpse, |c| c.containers.iter().collect());
    scan::<WorldItem>(world, &mut at, Holder::World, |c| c.0.contents.as_deref().into_iter().collect());
    with_query::<(Entity, &WorldItem), (), _>(world, |q, w| at.extend(q.iter(w).map(|(e, wi)| (wi.0.uid, (e, Holder::World)))));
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

/// Recorded jobs on items ours has not created yet (a pinned spawn, e.g. an egg, lands on the
/// wire clock, the jobs on `Time.time`), applied in order once the item exists.
#[derive(Resource, Default)]
struct Pending(HashMap<u64, Vec<f32>>);

/// About 4 s of frames: an item still missing by then is held where ours does not look.
const MAX_PENDING: usize = 256;

/// port: ItemModFoodSpoiling.FoodSpoilingWorkQueue.RunJob → DeductTimeFromFoodItem, for the
/// frame's `(uid, dt)` jobs; the arctic check is at the holding entity. Not ported:
/// refrigerators (`IFoodSpoilModifier`) and the spoiled swap at 0.
pub fn spoil(world: &mut World, jobs: &[(u64, f32)]) {
    let mut pending = world.remove_resource::<Pending>().unwrap_or_default();
    if jobs.is_empty() && pending.0.is_empty() {
        world.insert_resource(pending);
        return;
    }
    let at = holders(world);
    let mut run: Vec<(u64, f32)> = Vec::new();
    pending.0.retain(|uid, dts| {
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
        let q = pending.0.entry(uid).or_default();
        if q.len() >= MAX_PENDING {
            tracing::debug!("spoil: item {uid} not found in {MAX_PENDING} jobs");
            q.clear();
        }
        q.push(dt);
    }
    world.insert_resource(pending);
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
        let a = world.spawn(WorldItem(food(1))).id();
        spoil(&mut world, &[(1, 0.0), (1, 0.5), (2, 0.25)]);
        assert_eq!(left(&world, a), 172799.5);
        let b = world.spawn(WorldItem(food(2))).id();
        spoil(&mut world, &[(2, 0.125)]);
        assert_eq!(left(&world, b), 172800.0 - 0.25 - 0.125);
    }
}
