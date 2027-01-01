//! `ItemManager.DoRemoves`: `Item.Remove` only marks an item (amount 0, no slot) and queues it. It
//! stays in `itemList`, so it still counts for `IsFull`, until `Item.DoRemove` takes it out and
//! marks the container dirty — on `ServerMgr.DoHeartbeat` (1 s) or where vanilla calls
//! `DoRemoves` itself (`MoveItem`, `ItemCmd`, `Take`, a reload).

use bevy_ecs::prelude::*;

use crate::entity::inventory::PlayerInventory;
use crate::entity::player_inv_events::on_clothing_changed;
use crate::entity::world_item::WorldItem;
use crate::item::Item;
use crate::item::moves::WEAR;
use crate::loot::nested;

/// `ItemManager.ItemRemoves`: the container each queued item still sits in.
#[derive(Resource, Debug, Default)]
pub struct ItemRemoves(pub Vec<Removal>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    /// Item `.2` in a player's container `.1` or inside one of its items.
    Player(Entity, usize, u64),
    /// Item `.1` that went into a player's corpse ([`follow_to_corpse`]).
    Corpse(Entity, u64),
    /// Item `.1` inside the item that world item `.0` holds ([`follow_to_world`]).
    World(Entity, u64),
    /// An oven, whose removed items wait in its `Oven` state (`base::cook::purge`).
    Oven(Entity),
    /// A vehicle's callback for its used-up fuel item `.1` (`vehicle::engine::fuel_removed`), after its `Loot` entry.
    Fuel(Entity, u64),
    /// A used-up item (`uid`) left listed at 0 in a storage until now (a submarine's torpedo).
    Loot(Entity, u64),
    /// Item `.1` a command used up in the open loot (`loot::reach`).
    Looted(crate::loot::player_loot::LootRef, u64),
    /// A restrictor's used-up passthrough item (`io::fuse::item_removed`).
    Restrictor(Entity),
}

/// port: Item.Remove of a storage's item, once: at 0 and out of its slot now (no save lists it), out of
/// `itemList` at DoRemoves. It marks nothing dirty.
#[crate::probe::hit]
pub fn queue_loot(world: &mut World, storage: Entity, uid: u64) {
    if let Some(mut c) = world.get_mut::<crate::loot::LootInventory>(storage)
        && let Some(item) = c.0.items.iter_mut().find(|i| i.uid == uid)
    {
        if !item.is_valid() {
            return;
        }
        item.set_removed();
    }
    world.get_resource_or_init::<ItemRemoves>().0.push(Removal::Loot(storage, uid));
}

/// port: ItemManager.RemoveItem of a vehicle's used-up fuel item.
#[crate::probe::hit]
pub fn queue_fuel(world: &mut World, vehicle: Entity, uid: u64) {
    world.get_resource_or_init::<ItemRemoves>().0.push(Removal::Fuel(vehicle, uid));
}

fn dropped_contents(world: &World, e: Entity) -> Option<&crate::item::ItemContainer> {
    world.get::<WorldItem>(e)?.0.contents.as_deref()
}

/// The queued items inside a dropped item now sit in its world item `e`.
/// TODO(exact): one picked up again before the next heartbeat keeps them listed.
pub fn follow_to_world(world: &mut World, e: Entity) {
    if dropped_contents(world, e).is_none() {
        return;
    }
    let mut queue = std::mem::take(&mut world.get_resource_or_init::<ItemRemoves>().0);
    for r in &mut queue {
        if let Removal::Player(_, _, uid) = *r
            && dropped_contents(world, e).is_some_and(|c| nested::lists_removed(c, uid))
        {
            *r = Removal::World(e, uid);
        }
    }
    world.resource_mut::<ItemRemoves>().0 = queue;
}

/// The queued items of `player` now sit in `corpse`.
pub fn follow_to_corpse(world: &mut World, player: Entity, corpse: Entity) {
    for r in &mut world.get_resource_or_init::<ItemRemoves>().0 {
        if let Removal::Player(p, _, uid) = *r
            && p == player
        {
            *r = Removal::Corpse(corpse, uid);
        }
    }
}

/// port: Item.Remove of `player`'s item `uid`, nested ones included, once. Only a held entity's
/// `SetHeldEntity(null)` marks the container dirty now.
#[crate::probe::hit]
pub fn remove_player_item(world: &mut World, player: Entity, uid: u64) {
    let Some((container, item)) = mark(world, player, uid) else { return };
    world.get_resource_or_init::<ItemRemoves>().0.push(Removal::Player(player, container, uid));
    crate::building::pay::remove_item(world, &item);
}

fn mark(world: &mut World, player: Entity, uid: u64) -> Option<(usize, Item)> {
    let mut inv = world.get_mut::<PlayerInventory>(player)?;
    let root = inv.containers.0.iter().position(|c| nested::holds(c, uid))?;
    let top = &mut inv.containers.0[root];
    let holder = nested::holder_mut(top, uid)?;
    let i = holder.find(uid)?;
    let item = holder.items[i].clone();
    holder.items[i].set_removed();
    holder.items[i].held_entity = 0;
    if item.held_entity != 0 {
        holder.dirty = true;
        top.dirty = true;
    }
    Some((root, item))
}

/// port: ItemManager.RemoveItem of an oven's item (once per oven until the purge).
#[crate::probe::hit]
pub fn queue_oven(world: &mut World, oven: Entity) {
    let q = &mut world.get_resource_or_init::<ItemRemoves>().0;
    if !q.contains(&Removal::Oven(oven)) {
        q.push(Removal::Oven(oven));
    }
}

/// port: ItemManager.Heartbeat
#[crate::probe::hit]
pub fn heartbeat(world: &mut World) {
    do_removes(world);
}

/// When the 1 s `ServerMgr.DoHeartbeat` this step runs fell due, sim seconds (`Sim::step`, `sim::heartbeat`).
#[derive(Resource, Debug, Default)]
pub struct HeartbeatDue(pub Option<f32>);

/// `ServerMgr.DoHeartbeat` in its slot: `InvokeRepeating` by name is Unity's own timer, which runs after
/// the frame's FixedUpdate and before `ServerMgr.Update` reads its packets (docs/net/replay/SESSIONS.md
/// § Order within a frame). Recorded inventory runs of earlier frames go first.
pub fn heartbeat_slot(world: &mut World) {
    use crate::entity::inventory_tick::run_overdue;
    if let Some(at) = world.remove_resource::<HeartbeatDue>().and_then(|d| d.0) {
        run_overdue(world, at);
        heartbeat(world);
    }
    run_overdue(world, f32::INFINITY);
}

/// port: ItemManager.DoRemoves — each queued item leaves its container (`MarkDirty`).
#[crate::probe::hit]
pub fn do_removes(world: &mut World) {
    let due = std::mem::take(&mut world.get_resource_or_init::<ItemRemoves>().0);
    for r in due {
        match r {
            Removal::Player(player, c, uid) => {
                if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
                    && inv.containers.0.get(c).is_some_and(|c| nested::lists_removed(c, uid))
                {
                    let top = &mut inv.containers.0[c];
                    let worn = c == WEAR && top.items.iter().any(|i| i.uid == uid);
                    nested::drop_removed(top, uid);
                    top.dirty = true;
                    if worn {
                        on_clothing_changed(world, player);
                    }
                }
            }
            Removal::Oven(e) => crate::base::cook::purge(world, e),
            Removal::Corpse(e, uid) => {
                if let Some(mut corpse) = world.get_mut::<crate::combat::corpse::PlayerCorpse>(e)
                    && let Some(c) = corpse.containers.iter_mut().find(|c| nested::lists_removed(c, uid))
                {
                    nested::drop_removed(c, uid);
                    c.dirty = true;
                }
            }
            Removal::World(e, uid) => {
                if let Some(mut w) = world.get_mut::<WorldItem>(e)
                    && let Some(c) = w.0.contents.as_deref_mut()
                {
                    nested::drop_removed(c, uid);
                    crate::entity::world_item::on_item_dirty(world, e);
                }
            }
            Removal::Fuel(e, uid) => crate::vehicle::engine::fuel_removed(world, e, uid),
            Removal::Looted(c, uid) => crate::loot::reach::do_remove(world, c, uid),
            Removal::Restrictor(e) => crate::io::fuse::item_removed(world, e),
            Removal::Loot(e, uid) => {
                if let Some(mut c) = world.get_mut::<crate::loot::LootInventory>(e) {
                    c.0.remove(uid);
                    c.0.dirty = true;
                }
                crate::deployable::on_inventory_dirty(world, e);
            }
        }
    }
}
