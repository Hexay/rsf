//! `savedContent`: what was in the machine when a shop closed, kept for its owner until they fetch it or it gets too old.

use bevy_ecs::prelude::*;
use rsf_nav::dict::Dict;
use rsf_proto::generated::protobuf::RentableShop as ProtoShop;

use super::{RentableShop, vars};
use crate::building::pay;
use crate::combat::drop_container::{DroppedItemContainer, ITEM_DROP_BACKPACK, drop_as};
use crate::conn::convars;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::NetIds;
use crate::entity::rpc_server::RpcError;
use crate::item::container::Accept;
use crate::item::moves::{MAIN, MoveOpts, Moving};
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::truth::ItemDefinitions;

/// `DateTime.UnixEpoch.Ticks`.
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
const TICKS_PER_SECOND: i64 = 10_000_000;
const TICKS_PER_HOUR: i64 = 3600 * TICKS_PER_SECOND;
const TICKS_PER_MINUTE: f64 = 600_000_000.0;
/// `DateTimeKind.Utc` in `DateTime.ToBinary()`.
const KIND_UTC: i64 = 1 << 62;
const TICKS_MASK: i64 = KIND_UTC - 1;
const CAPACITY: i32 = 64;

/// `RentableShop.PlayerStoreContents`; its `ownerID` is the key it is kept under.
#[derive(Debug)]
pub struct Stored {
    pub items: ItemContainer,
    /// `contentsTimeStamp.ToBinary()`
    pub timestamp: i64,
}

/// `DateTime.UtcNow.ToBinary()`
// TODO(exact): whole seconds.
fn now_binary(world: &World) -> i64 {
    (UNIX_EPOCH_TICKS + i64::from(crate::persist::epoch_now(world)) * TICKS_PER_SECOND) | KIND_UTC
}

/// port: RentableShop.PlayerStoreContents.CreateContainer
#[crate::probe::hit]
fn create_container(world: &mut World) -> ItemContainer {
    let uid = world.resource_mut::<NetIds>().take().0;
    ItemContainer::server_initialize(uid, CAPACITY, 0, 0, Accept::Any)
}

/// `item.MoveToContainer(items)`, the container's `entityOwner` being the shop.
fn keep(world: &mut World, shop: Entity, items: &mut ItemContainer, mut item: Item) {
    // used up and queued in `ItemRemoves` under the machine: vanilla's DoRemoves takes it out of here
    if item.amount == 0 {
        return;
    }
    crate::entity::held_parent::on_entered_loot(world, &mut item, Some(shop));
    crate::loot::move_or_remove(world, None, items, item);
    crate::clocks::spoil::refrigerate_food(world, shop, items);
}

fn take_stock(world: &mut World, vm: Entity) -> Vec<Item> {
    world.get_mut::<LootInventory>(vm).map(|mut inv| std::mem::take(&mut inv.0.items)).unwrap_or_default()
}

/// port: RentableShop.PlayerStoreContents.Setup
#[crate::probe::hit]
fn setup(world: &mut World, shop: Entity, vm: Entity) -> Stored {
    let mut items = create_container(world);
    for item in take_stock(world, vm).into_iter().rev() {
        keep(world, shop, &mut items, item);
    }
    Stored { items, timestamp: now_binary(world) }
}

/// port: RentableShop.SaveContentsOfVendingMachineToReclaim — goods already kept for the owner are lost, and then
/// neither the time stamp nor a network update follows.
#[crate::probe::hit]
pub fn save_contents_of_vending_machine_to_reclaim(world: &mut World, shop: Entity, vm: Entity) {
    if world.get::<LootInventory>(vm).is_none_or(|inv| inv.0.items.is_empty()) {
        return;
    }
    let owner = vars::owner(world, shop);
    let kept = world.get_mut::<RentableShop>(shop).and_then(|mut s| {
        let items = &mut s.saved.get_mut(&owner)?.items;
        Some((std::mem::take(&mut items.items), items.clone()))
    });
    let Some((old, mut items)) = kept else {
        let stored = setup(world, shop, vm);
        if let Some(mut s) = world.get_mut::<RentableShop>(shop) {
            s.saved.try_add(owner, stored);
        }
        ctx::update(world, shop);
        return;
    };
    for item in old {
        pay::remove_item(world, &item);
    }
    let mut stock = take_stock(world, vm);
    stock.sort_by_key(|i| i.position);
    for item in stock {
        keep(world, shop, &mut items, item);
    }
    if let Some(mut s) = world.get_mut::<RentableShop>(shop)
        && let Some(stored) = s.saved.get_mut(&owner)
    {
        stored.items = items;
    }
}

/// port: RentableShop.PlayerStoreContents.GiveToPlayer
#[crate::probe::hit]
fn give_to_player(world: &mut World, mut items: ItemContainer, player: Entity) {
    let mut left = Vec::new();
    for mut item in std::mem::take(&mut items.items).into_iter().rev() {
        let (itemid, amount) = (item.itemid, item.amount);
        item.position = -1;
        let into_main = crate::gather::give::place(world, player, item, |c, defs, item| {
            c.move_to_container(defs, Moving::Loose(item), MAIN, -1, MoveOpts::default()).map(|_| ())
        });
        match into_main {
            Ok(()) => crate::entity::rpc::command(world, player, "note.inv", &[itemid.to_string(), amount.to_string()]),
            Err(rest) => left.push(rest),
        }
    }
    if left.is_empty() {
        return;
    }
    left.reverse();
    items.items = left;
    let at = crate::entity::bounds::eyes_position(world, player).into();
    drop_as(world, ITEM_DROP_BACKPACK, vec![items], (at, Vec3::ZERO), DroppedItemContainer::default());
}

/// port: RentableShop.Server_RetrieveAllStoredItems
#[crate::probe::hit]
pub fn retrieve(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    retrieve_all_stored_items(world, rpc.target, rpc.player);
    Ok(())
}

/// port: RentableShop.RetrieveAllStoredItems
#[crate::probe::hit]
pub fn retrieve_all_stored_items(world: &mut World, shop: Entity, player: Entity) {
    let user = ctx::userid(world, player);
    if let Some(stored) = world.get_mut::<RentableShop>(shop).and_then(|mut s| s.saved.remove(&user)) {
        give_to_player(world, stored.items, player);
    }
    ctx::update(world, shop);
}

/// port: RentableShop.ClearOutOldItems
#[crate::probe::hit]
pub fn clear_out_old_items(world: &mut World, shop: Entity) {
    let hours = i64::from(convars::int(world, "rentableshop.additionalchecktimehoursdebug", 0));
    let longest = f64::from(convars::int(world, "rentableshop.maxstoreditemsdurationminutes", 1440));
    let now = (now_binary(world) & TICKS_MASK) + hours * TICKS_PER_HOUR;
    let Some(mut s) = world.get_mut::<RentableShop>(shop) else { return };
    let age = |stored: &Stored| (now - (stored.timestamp & TICKS_MASK)) as f64 / TICKS_PER_MINUTE;
    let old: Vec<u64> = s.saved.iter().filter(|(_, stored)| age(stored) > longest).map(|(&id, _)| id).collect();
    let gone: Vec<Stored> = old.iter().filter_map(|id| s.saved.remove(id)).collect();
    if gone.is_empty() {
        return;
    }
    destroy(world, gone);
    ctx::update(world, shop);
}

/// `Pool.Free` of kept goods: their items are removed.
pub fn destroy(world: &mut World, stored: Vec<Stored>) {
    for item in stored.into_iter().flat_map(|s| s.items.items) {
        pay::remove_item(world, &item);
    }
}

/// port: RentableShop.PlayerStoreContents.Load — of every one in the record; its container's own uid is spent too.
#[crate::probe::hit]
pub fn load(world: &mut World, r: &ProtoShop) -> Dict<u64, Stored> {
    let mut saved = Dict::default();
    if r.stored_item_ids.len() != r.stored_items.len() {
        return saved;
    }
    for (i, (&owner, items)) in r.stored_item_ids.iter().zip(&r.stored_items).enumerate() {
        let timestamp = r.stored_item_timestamp.get(i).copied().unwrap_or_else(|| now_binary(world));
        create_container(world);
        let items = crate::item::save::load_container(items, world.resource::<ItemDefinitions>(), Accept::Any);
        saved.try_add(owner, Stored { items, timestamp });
    }
    saved
}

/// `RentableShop.Save`'s `forDisk` part.
pub fn save(s: &RentableShop, m: &mut ProtoShop) {
    m.stored_item_ids = s.saved.iter().map(|(&id, _)| id).collect();
    m.stored_items = s.saved.iter().map(|(_, stored)| crate::item::save::save_container(&stored.items)).collect();
    m.stored_item_timestamp = s.saved.iter().map(|(_, stored)| stored.timestamp).collect();
}
