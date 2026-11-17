//! `ItemManager.DoRemoves`: `Item.Remove` only queues an item, and its container is marked dirty
//! again when `Item.DoRemove` → `RemoveFromContainer` runs — on `ServerMgr.DoHeartbeat` (1 s),
//! or at once after `ItemCmd`/`MoveItem`, which call `DoRemoves` themselves (one send then). Ours
//! drops the item at once; the queue keeps the heartbeat's second send.

use bevy_ecs::prelude::*;

use crate::entity::inventory::PlayerInventory;

/// `ItemManager.ItemRemoves`: the container each queued item still sits in.
#[derive(Resource, Debug, Default)]
pub struct ItemRemoves(pub Vec<Removal>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    /// A player container (removed at once; only the dirty mark waits).
    Player(Entity, usize),
    /// An oven, whose removed items wait in its `Oven` state (`base::cook::purge`).
    Oven(Entity),
    /// A vehicle's used-up fuel item (`vehicle::engine::fuel_removed`).
    Fuel(Entity),
    /// A used-up item (`uid`) left listed at 0 in a storage until now (a submarine's torpedo).
    Loot(Entity, u64),
    /// A restrictor's used-up passthrough item (removed at once; the callback waits).
    Restrictor(Entity),
}

/// port: ItemManager.RemoveItem of a storage's used-up item, which stays listed until DoRemoves.
#[crate::probe::hit]
pub fn queue_loot(world: &mut World, storage: Entity, uid: u64) {
    world.get_resource_or_init::<ItemRemoves>().0.push(Removal::Loot(storage, uid));
}

/// port: ItemManager.RemoveItem of a vehicle's used-up fuel item.
#[crate::probe::hit]
pub fn queue_fuel(world: &mut World, vehicle: Entity) {
    world.get_resource_or_init::<ItemRemoves>().0.push(Removal::Fuel(vehicle));
}

/// port: ItemManager.RemoveItem — an item of `player`'s container `container`, removed now.
#[crate::probe::hit]
pub fn queue(world: &mut World, player: Entity, container: usize) {
    world.get_resource_or_init::<ItemRemoves>().0.push(Removal::Player(player, container));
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

/// The 1 s `ServerMgr.DoHeartbeat` is due this step (`Sim::step`, on the Housekeeping clock).
#[derive(Resource, Debug, Default)]
pub struct HeartbeatDue(pub bool);

/// `ServerMgr.DoHeartbeat` in its slot under lockstep: a Unity `InvokeRepeating`, it runs after the
/// frame's FixedUpdate and before `ServerMgr.Update` (vanilla's vehicles det run: a used-up fuel
/// item's `OnFuelAddedRemoved` lands between the two). Gotcha: elsewhere the heartbeat's phase is
/// not vanilla's, and Housekeeping's (after Network) matches window replays better
/// (combat3-metabolism-s2: an oven's `UpdatedItemContainer` one action early in the slot).
pub fn heartbeat_slot(world: &mut World) {
    if world.remove_resource::<HeartbeatDue>().is_some_and(|d| d.0) {
        heartbeat(world);
    }
}

/// port: ItemManager.DoRemoves — each queued item's container `MarkDirty`.
#[crate::probe::hit]
pub fn do_removes(world: &mut World) {
    let due = std::mem::take(&mut world.get_resource_or_init::<ItemRemoves>().0);
    for r in due {
        match r {
            Removal::Player(player, c) => {
                if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
                    && let Some(cont) = inv.containers.0.get_mut(c)
                {
                    cont.dirty = true;
                }
            }
            Removal::Oven(e) => crate::base::cook::purge(world, e),
            Removal::Fuel(e) => crate::vehicle::engine::fuel_removed(world, e),
            Removal::Restrictor(e) => crate::io::fuse::item_removed(world, e),
            Removal::Loot(e, uid) => {
                if let Some(mut c) = world.get_mut::<crate::loot::LootInventory>(e) {
                    c.0.remove(uid);
                    c.0.dirty = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::NetIds;

    #[test]
    fn the_heartbeat_marks_a_removed_items_container_dirty_once() {
        let mut world = World::new();
        let mut ids = NetIds::default();
        let mut inv = PlayerInventory::server_init(&mut ids);
        for c in &mut inv.containers.0 {
            c.dirty = false;
        }
        let p = world.spawn(inv).id();
        queue(&mut world, p, 1);
        let dirty = |w: &World| w.get::<PlayerInventory>(p).unwrap().containers.0.each_ref().map(|c| c.dirty);
        assert_eq!(dirty(&world), [false; 3], "not before the heartbeat");
        heartbeat(&mut world);
        assert_eq!(dirty(&world), [false, true, false]);
        world.get_mut::<PlayerInventory>(p).unwrap().containers.0[1].dirty = false;
        heartbeat(&mut world);
        assert_eq!(dirty(&world), [false; 3], "the queue drained");
    }
}
